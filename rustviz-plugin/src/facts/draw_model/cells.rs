//! geo7core: the per-path cell table.
//!
//! For each place, the `(row, path)` cells it has a state in on each path,
//! read from MIR: one cell per drawn row and path, holding the place's
//! state entering the row's first observation on that path and leaving
//! its last (the state table's cells at those MIR points).
//!
//! A path is the arms a sample runs in and, on an exit's tail, that exit
//! (`ExitId`): every exit point (`return`, `break`, `continue`, `?`, a call
//! that never returns) is a path of its own (D47). The arms are the
//! sample's routed ones (`exits::route_samples`: its MIR leg, less the arms
//! it has left by dominance), less those the model's own leg rules say the
//! path has left (`canonical_sample_leg`'s `continuations`, `resumes` and
//! `Routes::in_arm`). The attribution is the sample's, for every place
//! alike: a sample inside an arm is on that arm's path whether the place is
//! a named binding or a compiler temporary (the model's per-place legs
//! instead fold some of a temporary's arm samples into the leg the branch
//! leaves, geo7a's cause C). Rows are the drawing model's (`BodyModel::
//! place`'s `drawn_row`), the row space the lanes use. A cell only the
//! borrow checker's imaginary edges reach is kept, marked `runs: false`.
//!
//! Nothing here reads a drawn lane except `consistency`, which compares
//! today's lanes (`PlacePlan::lanes`) against the cells. The renderer's exit
//! wording reads the cells (`exit_wording`), grouping paths by the place's
//! state divisions (`division_of`), where a fork drawn only for an exit's
//! departure (`EXIT_FORK`, none yet: geo7a's D48 forks will be) is no
//! division.

use super::exits::{ExitId, ExitPoint};
use super::{BranchId, ExitKind, Leg, Permission};
use std::collections::{BTreeMap, BTreeSet};

/// A path as the cell table keys it: the arms it runs (outer first, as
/// `leg_label` gives them) and the exit whose tail it is on, if any.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PathKey {
    pub route: Leg,
    pub exit: Option<ExitId>,
}

impl PathKey {
    /// The route's arms in a canonical order (the model and `route_samples`
    /// order a leg's arms differently).
    pub(crate) fn arms(&self) -> BTreeSet<(BranchId, usize)> { self.route.0.iter().cloned().collect() }
}

impl std::fmt::Display for PathKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.exit {
            Some(e) => write!(f, "[{}]x{}", self.route, e.0),
            None => write!(f, "[{}]", self.route),
        }
    }
}

/// One `(row, path)` cell of a place.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cell {
    /// The place's state entering the row's first observation on the path,
    /// and leaving its last (`None`: no state-table cell there).
    pub before: Option<Permission>,
    pub after: Option<Permission>,
    /// The samples observed in the cell, in MIR order.
    pub samples: Vec<usize>,
    /// Code that runs is observed in it; else only the borrow checker's
    /// imaginary edges reach it (checked-only code, D15).
    pub runs: bool,
}

impl Cell {
    /// The place's value ends in the cell: it holds one in use entering it
    /// and none leaving it (a drop, a move, a scope end).
    pub(crate) fn ends(&self) -> bool {
        self.before.as_ref().is_some_and(super::live_value) && !self.after.as_ref().is_some_and(Permission::has_value)
    }

    /// The place holds a value in use somewhere in the cell (`live_value`:
    /// a reference past its last use holds nothing in use).
    pub(crate) fn live(&self) -> bool {
        self.before.as_ref().is_some_and(super::live_value) || self.after.as_ref().is_some_and(super::live_value)
    }
}

/// An exit point as the cell table names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExitInfo {
    pub kind: ExitKind,
    /// Where it is written (line, column).
    pub written: (usize, usize),
    /// The row its departure is drawn on.
    pub row: usize,
}

impl ExitInfo {
    pub(crate) fn of(e: &ExitPoint) -> Self {
        Self { kind: e.kind, written: e.written, row: e.row }
    }
}

/// One place's cell table.
#[derive(Clone, Debug, Default)]
pub(crate) struct PlaceCells {
    pub cells: BTreeMap<(PathKey, usize), Cell>,
    /// The body's exit points, by id.
    pub exits: BTreeMap<ExitId, ExitInfo>,
    /// The body's loops: their head and closing-brace rows.
    pub loops: Vec<(usize, usize)>,
}

/// One observation the builder consumes: a routed sample's path, drawn
/// row, MIR order key, and the place's state-table cells at its input and
/// output (`None`: no cell).
pub(crate) struct CellInput {
    pub sample: usize,
    pub path: PathKey,
    pub row: usize,
    pub order: (usize, usize, usize),
    pub before: Option<Permission>,
    pub after: Option<Permission>,
    pub runs: bool,
}

impl PlaceCells {
    /// Builds the table from the routed observations of one place (any
    /// order: they are sorted by row, then MIR order).
    pub(crate) fn build(mut inputs: Vec<CellInput>, exits: &[ExitPoint], loops: Vec<(usize, usize)>) -> Self {
        inputs.sort_by_key(|i| (i.row, i.order, i.sample));
        let mut cells: BTreeMap<(PathKey, usize), Cell> = BTreeMap::new();
        for input in inputs {
            let cell = cells.entry((input.path, input.row)).or_default();
            if cell.samples.is_empty() { cell.before = input.before; }
            if input.after.is_some() || cell.after.is_none() { cell.after = input.after; }
            cell.runs |= input.runs;
            cell.samples.push(input.sample);
        }
        Self { cells, exits: exits.iter().map(|e| (e.id, ExitInfo::of(e))).collect(), loops }
    }

    /// The paths the place has a cell on.
    pub(crate) fn paths(&self) -> BTreeSet<&PathKey> { self.cells.keys().map(|(p, _)| p).collect() }

    /// The exit whose path a written exit's boundary is on (by where the
    /// exit is written, `Route::written`).
    pub(crate) fn exit_written(&self, written: (usize, usize)) -> Option<ExitId> {
        self.exits.iter().find(|(_, e)| e.written == written).map(|(id, _)| *id)
    }

    /// geo7core (exit wording): the paths that share a mark's cell at
    /// `row`: those the place's state divisions (`division_of`) put in the
    /// same group there as the mark's own path. A fork drawn only because
    /// an exit departs (D48) is no state division (`EXIT_FORK`).
    pub(crate) fn live_past(&self, row: usize, mut keep: impl FnMut(&PathKey, usize) -> bool) -> bool {
        self.cells.iter().any(|((path, r), cell)| *r > row && cell.live() && keep(path, *r))
    }

    /// Whether `path` goes round a loop holding the place past `row`: it
    /// holds a value in use leaving the row, inside a loop whose earlier
    /// rows it held one on (the next pass runs them again).
    pub(crate) fn goes_round(&self, path: &PathKey, row: usize) -> bool {
        path.exit.is_none() && self.cells.get(&(path.clone(), row)).is_some_and(|c| c.after.as_ref().is_some_and(super::live_value))
            && self.loops.iter().any(|&(head, end)| head <= row && row <= end
                && self.cells.range((path.clone(), head)..(path.clone(), row)).any(|(_, c)| c.live()))
    }
}

/// `RV3_CELLS_DUMP=<place or *>`: the place's cells, one line each.
pub(crate) fn dump(name: &str, cells: &PlaceCells) {
    let Ok(want) = std::env::var("RV3_CELLS_DUMP") else { return };
    if want != "*" && want != name { return; }
    let st = |p: &Option<Permission>| p.as_ref().map_or("-".to_owned(), |p| format!("{}{}{}{}", p.init,
        if p.partial { "+part" } else { "" }, if p.mutable { "+mut" } else if p.shared { "+shr" } else { "" },
        if p.reference_live == Some(false) { "+dead" } else { "" }));
    for ((path, row), cell) in &cells.cells {
        eprintln!("RV3_CELL\t{name}\t{row}\t{path}\t{}\t{}\t{:?}", st(&cell.before), st(&cell.after), cell.samples);
    }
    for (id, e) in &cells.exits {
        eprintln!("RV3_CELL_EXIT\t{name}\t{}\t{:?}\tL{}:{}\trow {}", id.0, e.kind, e.written.0, e.written.1, e.row);
    }
}
