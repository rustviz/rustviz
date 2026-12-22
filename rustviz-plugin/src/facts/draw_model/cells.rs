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

use crate::facts::availability::Init;
use super::exits::{ExitId, ExitPoint};
use super::{arm_drawn_at, arm_lane, BranchId, ExitKind, Leg, Permission, PlaceBranch};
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
    /// The place's state entering the row's first observation on the path
    /// that has a state-table cell of the place, and leaving its last
    /// (`None`: no state-table cell there).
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
            // (geo7c: the state entering the row is the first sample's that
            // has one: a row's first observation can be a point the state
            // table has no cell of the place at, a temporary's `StorageLive`
            // before the write through `r` on `r[0] = …`'s row.)
            if cell.before.is_none() { cell.before = input.before; }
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

/// geo7core: what an exit mark's wording and event read off the cell table
/// (`exit_wording`), never off whether its drawn lane goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExitWording {
    /// The place goes on holding a value in use past the mark's row on a
    /// path in the mark's division group (its own path included): an end
    /// stated there is one path's, `exit_path_drop` / `exit_path_scope_end`.
    pub continues: bool,
    /// The mark is on an exit's path that ends the place there while
    /// another path of its group goes on (past the row, or round its loop):
    /// its clauses are qualified by the exit's condition (D10).
    pub leaves_undivided: bool,
}

/// The mark the exit wording is asked about: its path (the model's leg) and
/// row, and what the model says of them.
pub(crate) struct ExitMark<'a> {
    pub leg: &'a Leg,
    pub row: usize,
    /// The group an end after a join is stated in (`ModelBoundary::after_join`).
    pub after_join: Option<&'a Leg>,
    /// A path end (`fn_exit`) is on the mark's leg and row.
    pub path_ends: bool,
    /// That end is a written exit's (`Route::kind`).
    pub written_exit: bool,
    /// The mark's own path holds a value past the row (its intervals).
    pub own_continues: bool,
    /// The exit whose path the mark is on (`PlaceCells::exit_written`).
    pub exit: Option<ExitId>,
}

/// geo7core: an exit mark's wording, from the cells (`ExitWording`). The
/// paths that share the mark's cell are those its state divisions don't
/// separate from the mark's path at its row (`division_of`): a fork drawn
/// only for an exit's departure (`EXIT_FORK`) doesn't change the wording.
pub(crate) fn exit_wording(cells: &PlaceCells, branches: &BTreeMap<BranchId, PlaceBranch>, mark: &ExitMark<'_>) -> ExitWording {
    let own: BTreeSet<(BranchId, usize)> = mark.leg.0.iter().cloned().collect();
    let group = mark.after_join.cloned().unwrap_or_else(|| division_of(branches, &own, mark.row));
    let in_group = |path: &PathKey, row: usize| division_of(branches, &path.arms(), row) == group;
    let continues = mark.own_continues || cells.live_past(mark.row, |path, row| in_group(path, row));
    // (Another path than the mark's own, an exit's tail on a later row
    // included, holds a value past the row; or a path that doesn't take the
    // exit goes round its loop holding it.)
    // (The mark's own exit path counts where its own end of the place is on
    // a later row: it ends the place there, or a drop flag decides there
    // whether it does, `return if c { s } else { t };`'s cleanup at the
    // closing brace.)
    let other = |path: &PathKey| !(path.exit.is_none() && path.arms() == own) && in_group(path, mark.row);
    let own_exit = |path: &PathKey, row: usize| path.exit.is_some() && path.exit == mark.exit
        && !cells.cells.get(&(path.clone(), row)).is_some_and(|c| c.ends() || c.before.as_ref().is_some_and(|p| p.init == Init::Maybe));
    let elsewhere = cells.live_past(mark.row, |path, row| other(path) && !own_exit(path, row))
        || cells.cells.keys().any(|(path, row)| *row == mark.row && other(path) && cells.goes_round(path, mark.row));
    // (A mark on its own division group's lane, the group being its leg, is
    // no undivided arm's, unless a written exit ends its path there.)
    let undivided = group.0.iter().cloned().collect::<BTreeSet<_>>() != own || mark.written_exit;
    ExitWording { continues, leaves_undivided: undivided && mark.path_ends && !mark.own_continues && elsewhere }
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

/// `PlaceBranch::why` of a fork drawn only because an exit departs with the
/// place in another state than the path that goes on (D48, geo7a): no
/// state division, so the exit wording reads through it.
pub(crate) const EXIT_FORK: &str = "an exit departs";

/// geo7a3: `PlaceBranch::why` of a fork drawn only because one arm's path
/// ends the place on its way into the arm while a sibling arm's path goes
/// on holding it (`entry_departures`: a let-chain binding dropped where a
/// later part of the condition fails). Like `EXIT_FORK`, no state
/// division: only the ending arm's stub is drawn, from the branch's own
/// fork to its end's mark.
pub(crate) const EDGE_FORK: &str = "a path ends it entering its arm";

/// geo9: `PlaceBranch::why` of an exit's own arm (`exit_arm_key`) that
/// divides nothing: its exit doesn't depart with the place ended while
/// another path goes on, or there is no line for its stub to leave. Its
/// leg is drawn on the lane it leaves.
pub(crate) const EXIT_ARM: &str = "an exit's own arm, dividing nothing";

/// A fork drawn only as one arm's stub off the line that goes on
/// (`EXIT_FORK`, `EDGE_FORK`): no state division.
pub(crate) fn stub_fork(why: &str) -> bool { why == EXIT_FORK || why == EDGE_FORK }

/// geo7a3: the arms whose path ends the place on its way into the arm,
/// while a sibling path goes on holding it. Read off the cells alone: a
/// path that takes no exit, whose cell on a row holds a value in use
/// leaving it, and whose next cell has none leaving it with none observed
/// in between (`before` none or in use: the end is on the edge between the
/// two rows' code, a let-chain's failing part, where the binding is
/// dropped); and a cell of another path, one that doesn't run that arm and
/// runs the same enclosing arms, that holds a value in use on a row after
/// the first, though none reaches the second holding one (its line ends
/// before the end's mark). The arm is the path's innermost. Each with the
/// rows it holds the value on, one per part of the condition that can fail
/// there, and the one its end is drawn on.
pub(crate) fn entry_departures(cells: &PlaceCells, acts: &dyn Fn(&(BranchId, usize), usize, usize) -> bool) -> BTreeMap<(BranchId, usize), (Vec<usize>, usize)> {
    let mut out = BTreeMap::new();
    for path in cells.paths().into_iter().filter(|p| p.exit.is_none()) {
        let Some((arm, enclosing)) = path.route.0.split_last() else { continue };
        let own: Vec<(usize, &Cell)> = cells.cells.range((path.clone(), 0)..=(path.clone(), usize::MAX)).map(|((_, r), c)| (*r, c)).collect();
        let compatible = |q: &PathKey| enclosing.iter().all(|(b, i)| !q.route.0.iter().any(|(qb, qi)| qb == b && qi != i));
        // (geo7d, tag K: or a path whose first cell ends the value it enters
        // with, `if let Some(a) = x && c`'s `else` when `c` doesn't touch a:
        // the binding is made on the edge into the test of `c`, which the
        // cells route on the arm that goes on, so the row it is held from is
        // that sibling's first row holding it before the end: its later rows
        // are the body's, which this path never runs.)
        let sibling_held = || {
            let &(r1, c1) = own.first()?;
            if !(c1.runs && c1.ends()) { return None; }
            let sibling = |q: &PathKey| q.exit.is_none() && compatible(q)
                && q.route.0.iter().any(|(qb, qi)| *qb == arm.0 && *qi != arm.1);
            // (Or on the leg around both, `while let Some(s) = v.pop() && c`:
            // every path that makes s goes on to the test of c. Made on the
            // end's own row, `Phase::Finish(s) => break s`, it was held on
            // no row above, whatever another arm's s was.)
            let made = cells.cells.iter().filter(|((q, r), c)| *r <= r1 && q.exit.is_none() && q.route.0 == enclosing && c.runs
                && !c.before.as_ref().is_some_and(super::live_value) && c.after.as_ref().is_some_and(super::live_value)).map(|((_, r), _)| *r).max();
            // (`plan_branches` takes it only where that row is one of the
            // branch's condition, `edge_arm`.)
            let r0 = made.or_else(|| cells.cells.iter().filter(|((q, r), c)| *r < r1 && sibling(q) && c.runs && c.after.as_ref().is_some_and(super::live_value))
                .map(|((_, r), _)| *r).min()).filter(|r| *r < r1)?;
            Some((vec![r0], r1, c1.before.as_ref()))
        };
        let Some((held, end, state)) = own.windows(2).enumerate().find_map(|(n, w)| {
            let ((r0, c0), (r1, c1)) = (w[0], w[1]);
            let earlier = own[..n].iter().rev().take_while(|(_, c)| c.runs && c.after.as_ref().is_some_and(super::live_value)).map(|(r, _)| *r);
            (c0.runs && c1.runs && c0.after.as_ref().is_some_and(super::live_value)
                && c1.before.as_ref().is_none_or(super::live_value) && !c1.after.as_ref().is_some_and(Permission::has_value))
                .then(|| (earlier.chain([r0]).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>(), r1, c1.before.as_ref().or(c0.after.as_ref())))
        }).or_else(sibling_held) else { continue };
        let other = |q: &PathKey| q.exit.is_none() && !q.route.0.contains(arm) && compatible(q);
        // (With no more than is left of it once that path has moved a part
        // out on the way, a `res()` whose Ok went into the pattern, no value
        // goes on.)
        let left_over = |c: &Cell| state.is_some_and(|own| own.init == Init::Own) && c.before.as_ref().is_some_and(|p| p.init == Init::Partly);
        // (Nor where the next one held is made there: another variable of the
        // name, after the loop whose body ends this one.)
        let next = cells.cells.iter().filter(|((q, r), c)| held.last().is_some_and(|last| r > last) && c.runs && c.live() && !left_over(c) && other(q))
            .min_by_key(|((_, r), c)| (*r, !c.before.as_ref().is_some_and(super::live_value)));
        let goes_on = next.is_some_and(|(_, c)| c.before.as_ref().is_some_and(super::live_value));
        // (Not where a sibling path reaches the end's row holding the value:
        // its line goes there, and the end's mark is on it, the paths'
        // ends stated together. Not if that path may have moved it: the
        // drop there isn't the one this path runs.)
        let reaches = cells.cells.iter().any(|((q, r), c)| *r == end && other(q)
            && c.before.as_ref().is_some_and(|p| super::live_value(p) && state.is_none_or(|own| own.init == p.init)))
            // (Nor where that path did something with it on the way, which
            // this one skips.)
            && !held.last().is_some_and(|last| acts(arm, *last, end));
        if goes_on && !reaches { out.entry(arm.clone()).or_insert((held, end)); }
    }
    out
}

/// geo7a2 (D48): the arms an exit departs from with the place's value ended
/// on its path, while another path goes on holding one. Read off the cells
/// alone: an exit's path (`PathKey::exit`) whose cell ends the place
/// (`Cell::ends`: its drop, its move or its scope end on the way out), at
/// the row the exit departs on, and a cell of another path, one that doesn't
/// take that exit nor run that arm and runs the same enclosing arms, that
/// holds a value in use on a later row. The arm is the one the exit is
/// written in directly (the innermost of its path's arms): the branch it
/// leaves first divides the place there, as a `?`'s does. Each with the
/// row the exit's path ends the place on.
/// (Not an exit that never runs, `never`: one written in code the borrow
/// checker checks but no path reaches, an irrefutable pattern's `else`.)
pub(crate) fn exit_departures(cells: &PlaceCells, never: &BTreeSet<ExitId>, held_to_exit: bool) -> BTreeMap<(BranchId, usize), BTreeSet<usize>> {
    let mut out: BTreeMap<(BranchId, usize), BTreeSet<usize>> = BTreeMap::new();
    // geo12: an exit that leaves with the place's value ends it on its own
    // row before its path starts: `return s;` moves s into the return place
    // (`_0 = move s`) on the arm's path, then takes the exit's edge, so the
    // exit's path starts with s already moved. Its end is the arm's own
    // path's cell on the exit's first row, where that path ends the place
    // and runs no later row (every path through the arm leaves there; not a
    // move the arm goes on past, `f(s)?` with code after it).
    let arm_ends = |path: &PathKey, row: usize| {
        let arm = PathKey { route: path.route.clone(), exit: None };
        cells.cells.get(&(arm.clone(), row)).is_some_and(|c| c.runs && c.ends())
            && !cells.cells.range((arm.clone(), row + 1)..=(arm, usize::MAX)).any(|(_, c)| c.runs)
    };
    let first_row = |path: &PathKey, row: usize| !cells.cells.range((path.clone(), 0)..(path.clone(), row)).any(|(_, c)| c.runs);
    // (`held_to_exit`: a place whose scope end drops nothing, a `Copy`
    // value or a reference, has no end in the cells where its exit's path
    // leaves the body: it is held on the exit's first row and on none of
    // the path's later rows. The caller keeps only the rows the place
    // leaves with the exit's value, moved or copied.)
    let held_only_there = |path: &PathKey, row: usize, c: &Cell| held_to_exit
        && path.exit.and_then(|e| cells.exits.get(&e)).is_some_and(|e| e.kind == ExitKind::Return) && first_row(path, row)
        && c.after.as_ref().is_some_and(super::live_value)
        && !cells.cells.range((path.clone(), row + 1)..=(path.clone(), usize::MAX)).any(|(_, c)| c.runs && c.live());
    let ends_leaving = |path: &PathKey, row: usize, c: &Cell| c.ends()
        || first_row(path, row) && !c.before.as_ref().is_some_and(super::live_value) && arm_ends(path, row)
        || held_only_there(path, row, c);
    for ((path, row), _) in cells.cells.iter().filter(|((p, r), c)| p.exit.is_some_and(|e| !never.contains(&e)) && c.runs && ends_leaving(p, *r, c)) {
        let Some((arm, enclosing)) = path.route.0.split_last() else { continue };
        // (A path that runs the exit's enclosing arms, or has left them: no
        // sibling arm of one of them.)
        let compatible = |q: &PathKey| enclosing.iter().all(|(b, i)| !q.route.0.iter().any(|(qb, qi)| qb == b && qi != i));
        let goes_on = cells.cells.iter().any(|((q, r), c)| *r > *row && c.runs && c.live() && q.exit != path.exit
            && !q.route.0.contains(arm) && compatible(q));
        if goes_on { out.entry(arm.clone()).or_default().insert(*row); }
    }
    out
}

/// geo9: the key of an exit's own arm (`branchless_departures`), a branch
/// of no source code: the stub of an exit written in no arm that divides
/// its path from the one that goes on (a `return` straight in a `loop`
/// body) leaves the line as an exit fork's stub does, with this one arm.
/// (Above any HIR local id a body has.)
const EXIT_ARM_KEY: u32 = 1 << 30;

pub(crate) fn exit_arm_key(exit: ExitId) -> BranchId { BranchId(EXIT_ARM_KEY | u32::from(exit.0)) }

/// The exit whose own arm a branch key is (`exit_arm_key`).
pub(crate) fn exit_of_arm_key(key: &BranchId) -> Option<ExitId> {
    (key.0 & EXIT_ARM_KEY != 0).then(|| ExitId((key.0 & !EXIT_ARM_KEY) as u16))
}

/// geo9: the exits that depart with the place ended on their path while
/// another path goes on holding it, where no arm divides the two
/// (`exit_departures` finds none): the exit is written in no arm the
/// going path doesn't run too (a `return` straight in a `loop` body, after
/// an `if c { break; }` whose path goes on past the loop; one in a `for`
/// body whose `continue` makes the body the line that goes on). Each with
/// its first such row and the route its path is drawn on there, the lane
/// its stub leaves. Read off the cells as `exit_departures` is: the other
/// path runs every arm of the exit's path (or has left them), and holds a
/// value in use on a later row.
pub(crate) fn branchless_departures(cells: &PlaceCells, never: &BTreeSet<ExitId>) -> BTreeMap<ExitId, (usize, Leg)> {
    let by_arm = exit_departures(cells, never, false);
    let mut out: BTreeMap<ExitId, (usize, Leg)> = BTreeMap::new();
    for ((path, row), _) in cells.cells.iter().filter(|((p, _), c)| p.exit.is_some_and(|e| !never.contains(&e)) && c.runs && c.ends()) {
        let Some(exit) = path.exit else { continue };
        if out.get(&exit).is_some_and(|(r, _)| r <= row) { continue; }
        let inner = path.route.0.last();
        if inner.is_some_and(|arm| by_arm.get(arm).is_some_and(|rows| rows.contains(row))) { continue; }
        let compatible = |q: &PathKey| path.route.0.iter().all(|(b, i)| !q.route.0.iter().any(|(qb, qi)| qb == b && qi != i));
        let goes_on = cells.cells.iter().any(|((q, r), c)| *r > *row && c.runs && c.live() && q.exit != path.exit
            && compatible(q) && inner.is_none_or(|arm| q.route.0.contains(arm)));
        if goes_on { out.insert(exit, (*row, path.route.clone())); }
    }
    out
}

/// The place's division group a path (by its arms) is in at `row`: the
/// arms of the branches that divide the place's state (`PlaceBranch::forks`,
/// not `EXIT_FORK`) while those arms run there (`arm_drawn_at`), nested
/// under the group their branch leaves. Two paths in one group at a row
/// share their cell there; the paths a state division separates don't.
pub(crate) fn division_of(branches: &BTreeMap<BranchId, PlaceBranch>, arms: &BTreeSet<(BranchId, usize)>, row: usize) -> Leg {
    group_at(branches, arms, row, false)
}

/// The lane a path (by its arms) is drawn on at `row` (`lane_of`, with the
/// arms in any order): `division_of` with every fork, exit forks included.
pub(crate) fn drawn_lane_of(branches: &BTreeMap<BranchId, PlaceBranch>, arms: &BTreeSet<(BranchId, usize)>, row: usize) -> Leg {
    group_at(branches, arms, row, true)
}

fn group_at(branches: &BTreeMap<BranchId, PlaceBranch>, arms: &BTreeSet<(BranchId, usize)>, row: usize, exit_forks: bool) -> Leg {
    let mut group = Leg::default();
    let mut left: Vec<&(BranchId, usize)> = arms.iter().collect();
    loop {
        let Some(at) = left.iter().position(|(b, i)| branches.get(b).is_some_and(|pb| pb.forks && (exit_forks || !stub_fork(pb.why))
            && pb.lane.as_ref() == Some(&group) && arm_drawn_at(pb, *i, row, true))) else { return group };
        let (b, i) = left.remove(at);
        group = arm_lane(&group, b, *i);
    }
}

/// geo7core: one place where the drawn strokes and the cell table
/// disagree. These are geo7's drawing work.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(crate) struct Disagreement {
    /// What disagrees:
    /// - `exit-end-on-going-lane`: an exit's path ends the place on a row
    ///   whose lane (the one the path is drawn on) is stroked on past it
    ///   (the geo7a counter's shape, D48); `exit-drop-on-going-lane` where
    ///   that end drops a resource.
    /// - `exit-end-off-lane`: an exit's path ends the place on a row its
    ///   lane has no stroke at (the end floats).
    /// - `cell-without-stroke`: a path holds a value in use on a row whose
    ///   lane has no stroke there (a gap), and no accepted drawing
    ///   convention (`ACCEPTED`) explains it.
    /// - `stroke-without-cell`: a lane is stroked over a row outside the
    ///   rows its paths hold a value in use on (and, for an arm's lane, its
    ///   branch's fork to join): a phantom stroke.
    pub kind: &'static str,
    /// The walkthrough's cause (`cause_of`): `A` an exit's path, `B` a
    /// loop's latch or exit row, `C` a compiler temporary, `L` a loop
    /// branch whose join is drawn past the loop (#2021), `K` a value
    /// carried from a fork along an edge into an arm (a let-chain's failing
    /// part) with no stroke, `G` a value a failing guard makes before its
    /// arm's first row, `M` a value that may be held entering the closing
    /// row's drop with no stroke to it, `U` a run of the
    /// lane plan the renderer leaves undrawn (before its lane's first mark,
    /// after its last, or past a scope-end dot), `-` other.
    pub cause: &'static str,
    pub row: usize,
    pub path: String,
    pub lane: String,
}

/// geo7c: one stroke the renderer drew for a place: a `k=stroke` handle of
/// the final SVG (`contract::marks::drawn_strokes`), on the lane its handle
/// names, over model rows `from..=to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DrawnStroke {
    pub lane: Leg,
    pub from: usize,
    pub to: usize,
    /// A jump past rows that never run (D15): drawn beside those rows,
    /// so it is on its two end rows only.
    pub jump: bool,
    /// Its state holds a value (`Permission::has_value`; a stroke with no
    /// state of its own, its cell's).
    pub holds: bool,
}

/// What the consistency check needs to know of the body besides the place.
#[derive(Clone, Debug, Default)]
pub(crate) struct CheckContext {
    /// The place is a compiler temporary's column.
    pub temporary: bool,
    /// The rows of the body's loops' heads and closing braces.
    pub loop_rows: BTreeSet<usize>,
    /// Rows where a boundary of the place drops it (a `Drop` effect that
    /// drops something), for `exit-drop-on-going-lane`.
    pub drop_rows: BTreeSet<usize>,
    /// The body's closing row.
    pub end_row: usize,
    /// The runs of the place's lane plan the drawing leaves out, each with
    /// the renderer's reason (`single.rs`): `fields_all_moved` (bk1 W6),
    /// `ref_trimmed_to_last_use` (D30.2), `outside_marks` (a run before its
    /// lane's first mark or after its last) and `after_scope_end_dot`.
    pub undrawn: Vec<(Leg, usize, usize, &'static str)>,
}

/// geo7c: the drawing conventions the check accepts, each with why the
/// drawing is right where a cell has no stroke of its own (or a stroke no
/// cell of its own). A disagreement one of them explains is counted under
/// its name (`CellReport::accepted`), not listed.
pub(crate) const ACCEPTED: &[(&str, &str)] = &[
    ("fields_all_moved", "a struct or tuple every field of which was moved out holds nothing usable and nothing to drop: its line ends at the move (bk1 W6), though the cell table calls it partly moved"),
    ("ref_trimmed_to_last_use", "a reference's line ends at its last use where it is dead on the lane (D30.2), though its region keeps it live in the cell table"),
    ("one_row_place", "a place whose values in use are all on one row is drawn as that row's marks, with no stroke"),
    ("fork_join_row_on_parent", "a branch's fork and join rows are drawn as the dot on the lane it leaves"),
    ("undecided_path_on_arm_lanes", "a path not yet in an arm (its pattern test, guard or `else` row runs before the arm's entry edge) is drawn on the arm lanes the drawing has forked into"),
    ("written_before_let_completes", "a value stored into a binding before its `let` completes (a block's tail, a `break` value) is drawn as the dashed preparation connector to the row where its lane's stroke starts, not a stroke"),
    ("one_row_value", "a value made and gone on one row of its path is drawn as that row's marks"),
    ("ref_live_by_region", "a reference live only by its region (a caller's lifetime at the closing brace, a branch edge it dies on, its scope's end, after its last use) holds nothing in use; strokes follow uses"),
    ("shared_exit_cleanup", "the closing brace's cleanup is shared with an exit's path: the drop flag's merged state there is no value of this path"),
    ("line_ends_at_child_fork", "a line runs into the fork dot of a branch that divides it, on the row where the arms' cells already are"),
    ("join_row_starts_merged_line", "a merged line starts at its arms' join dot, on the row where the arms' cells still are"),
    ("lent_dead_reference", "a reference past its own last use that is still lent stays drawn until its borrower's last use (the lender stays borrowed)"),
];

/// geo7core / geo7c: the drawn strokes (`drawn`, the final SVG's) against
/// the cell table, one place. Each cell is read on the lane its path is
/// drawn on there (`drawn_lane_of` over the path's arms). Returns the
/// disagreements and, per `ACCEPTED` rule, how many it explained.
pub(crate) fn consistency(cells: &PlaceCells, branches: &BTreeMap<BranchId, PlaceBranch>, drawn: &[DrawnStroke], cx: &CheckContext)
    -> (Vec<Disagreement>, BTreeMap<&'static str, usize>) {
    let lane_at = |path: &PathKey, row: usize| drawn_lane_of(branches, &path.arms(), row);
    let strokes = |lane: &Leg| drawn.iter().filter(move |s| s.holds && &s.lane == lane).collect::<Vec<_>>();
    // (A jump stroke is on its end rows only: it passes beside the rows it
    // jumps over.)
    let covered = |lane: &Leg, row: usize| strokes(lane).iter().any(|s| s.from <= row && row <= s.to && (!s.jump || row == s.from || row == s.to));
    let goes_on = |lane: &Leg, row: usize| strokes(lane).iter().any(|s| !s.jump && s.from <= row && row < s.to);
    // (The dividing branches' fork, join and compiler join rows, by branch.)
    let edge_row = |b: &BranchId, row: usize| branches.get(b).is_some_and(|pb| pb.divides()
        && (pb.fork == Some(row) || pb.join == Some(row) || pb.compiler_join == Some(row)));
    // (#2021: a branch whose arms have no rows of their own, a `while`'s,
    // joined past its compiler join: its lanes run on beside the code after it.)
    let late_join = |row: usize| branches.values().any(|pb| pb.divides() && pb.arms.iter().all(|a| a.rows.is_none())
        && matches!((pb.compiler_join, pb.join), (Some(c), Some(j)) if c <= row && row < j));
    // (The path's innermost arm, and its rows.)
    let arm_rows = |path: &PathKey| path.route.0.last().and_then(|(b, i)| {
        let pb = branches.get(b)?;
        Some((pb, pb.arms.iter().find(|a| a.index == *i)?.rows))
    });
    // (`K`: a value carried from its branch's fork along an edge into an
    // arm, a let-chain's failing part or a guard, to the arm's first row,
    // with no stroke on the way. `G`: a value made on a row before its
    // arm's first, in a guard that fails into it.)
    let edge_cause = |path: &PathKey, row: usize| match arm_rows(path) {
        Some((pb, Some((lo, _)))) if lo == row && pb.fork.is_some_and(|f| f < row)
            && cells.cells.get(&(path.clone(), row)).is_some_and(|c| c.before.as_ref().is_some_and(super::live_value)) => Some("K"),
        // (An arm with no rows, an implicit `else`: to the join.)
        Some((pb, None)) if pb.join == Some(row)
            && cells.cells.get(&(path.clone(), row)).is_some_and(|c| c.before.as_ref().is_some_and(super::live_value)) => Some("K"),
        Some((_, Some((lo, _)))) if row < lo => Some("G"),
        _ => None,
    };
    let base_cause = |path: &PathKey, row: usize| if cx.temporary { "C" } else if cx.loop_rows.contains(&row) { "B" }
        else if path.exit.is_some() || cells.exits.values().any(|e| e.row == row) { "A" } else if late_join(row) { "L" } else { "-" };
    // (`M`: a value that may be held, entering the closing row's drop, with
    // no stroke to it: the scope-end run `scope_end_runs` doesn't draw, a
    // `break`'s path from an arm to the loop's end.)
    let maybe_end = |path: &PathKey, row: usize| (row == cx.end_row
        && cells.cells.get(&(path.clone(), row)).is_some_and(|c| c.before.as_ref().is_some_and(|p| p.init == Init::Maybe))).then_some("M");
    let cause = |path: &PathKey, row: usize| match base_cause(path, row) { "-" => edge_cause(path, row).or_else(|| maybe_end(path, row)).unwrap_or("-"), c => c };
    let mut out: BTreeSet<Disagreement> = BTreeSet::new();
    let mut accepted: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut push = |kind: &'static str, cause: &'static str, row: usize, path: &PathKey, lane: &Leg| {
        out.insert(Disagreement { kind, cause, row, path: path.to_string(), lane: lane.to_string() });
    };
    let running = || cells.cells.iter().filter(|(_, c)| c.runs);
    // (A place whose values in use are all on one row is drawn as that
    // row's marks, with no stroke: no gap.)
    let transient = running().filter(|(_, c)| c.live()).map(|((_, r), _)| *r).collect::<BTreeSet<_>>().len() <= 1;
    let is_dead_ref = |p: &Option<Permission>| p.as_ref().is_some_and(|p| p.has_value() && p.reference_live == Some(false));
    // (Executed paths only: a checked-only cell, `Cell::runs`, is on no
    // path that runs.)
    for ((path, row), cell) in running() {
        let lane = lane_at(path, *row);
        if path.exit.is_some() && cell.ends() {
            // (An exit's path that ends the place: a lane that goes on past
            // the row draws the end on a line that keeps going; a lane with
            // no stroke there draws it on nothing.)
            if goes_on(&lane, *row) {
                let kind = if cx.drop_rows.contains(row) { "exit-drop-on-going-lane" } else { "exit-end-on-going-lane" };
                push(kind, cause(path, *row), *row, path, &lane);
            } else if !covered(&lane, *row) {
                push("exit-end-off-lane", cause(path, *row), *row, path, &lane);
            }
            continue;
        }
        if !cell.live() || covered(&lane, *row) { continue; }
        let begins = !cell.before.as_ref().is_some_and(super::live_value);
        let next = cells.cells.range((path.clone(), row + 1)..).find(|((p, _), c)| p == path && c.runs).map(|(_, c)| c);
        let reference = [&cell.before, &cell.after].iter().any(|p| p.as_ref().is_some_and(|p| p.reference_live.is_some()));
        let dead_earlier = cells.cells.range((path.clone(), 0)..(path.clone(), *row)).any(|(_, c)| is_dead_ref(&c.after));
        let undrawn = |reason: &str| cx.undrawn.iter().any(|(l, f, t, r)| *r == reason && *l == lane && *f <= *row && *row <= *t);
        if late_join(*row) {
            push("cell-without-stroke", "L", *row, path, &lane);
            continue;
        }
        let rule = if undrawn("fields_all_moved") { Some("fields_all_moved") }
            else if undrawn("ref_trimmed_to_last_use") { Some("ref_trimmed_to_last_use") }
            else if transient { Some("one_row_place") }
            else if (path.route.0.iter().chain(&lane.0).any(|(b, _)| edge_row(b, *row)))
                && (0..lane.0.len()).any(|k| covered(&Leg(lane.0[..k].to_vec()), *row)) { Some("fork_join_row_on_parent") }
            else if drawn.iter().any(|s| s.holds && s.lane.0.len() > lane.0.len() && s.lane.starts_with(&lane) && covered(&s.lane, *row)) { Some("undecided_path_on_arm_lanes") }
            else if begins && strokes(&lane).iter().map(|s| s.from).min().is_some_and(|f| f > *row) { Some("written_before_let_completes") }
            else if begins && !next.is_some_and(|c| c.before.as_ref().is_some_and(super::live_value)) { Some("one_row_value") }
            else if reference && (*row == cx.end_row || dead_earlier || cell.ends() || is_dead_ref(&cell.after)) { Some("ref_live_by_region") }
            else if *row == cx.end_row && !cell.before.as_ref().is_some_and(Permission::has_value) && cell.after.as_ref().is_some_and(|p| p.init == Init::Maybe) { Some("shared_exit_cleanup") }
            else { None };
        let renderer_left_out = undrawn("outside_marks") || undrawn("after_scope_end_dot");
        match rule {
            Some(r) => *accepted.entry(r).or_default() += 1,
            None => push("cell-without-stroke", if renderer_left_out && cause(path, *row) == "-" { "U" } else { cause(path, *row) }, *row, path, &lane),
        }
    }
    // (Rows some cell of the place is on: the rows code runs on. Rows with
    // no code are stroked through, never judged.) Per row, the lanes a
    // path holding a value in use there is drawn on, and the lanes of the
    // cells holding a reference past its last use that is still lent.
    let mut held: BTreeMap<usize, BTreeSet<Leg>> = BTreeMap::new();
    let mut lent_dead: BTreeMap<usize, BTreeSet<Leg>> = BTreeMap::new();
    for ((path, row), cell) in running() {
        let lanes = held.entry(*row).or_default();
        if cell.live() { lanes.insert(lane_at(path, *row)); }
        if [&cell.before, &cell.after].iter().any(|p| is_dead_ref(p) && p.as_ref().is_some_and(|p| p.shared || p.mutable)) {
            lent_dead.entry(*row).or_default().insert(lane_at(path, *row));
        }
    }
    // (Only past the rows the lane's paths hold a value on: an arm's lane is
    // drawn from its branch's fork to its join beside the other arms' rows,
    // which are its path's edges, not phantom strokes.)
    let extent = |lane: &Leg| {
        let rows: Vec<usize> = held.iter().filter(|(_, lanes)| lanes.contains(lane)).map(|(r, _)| *r).collect();
        let (mut from, mut to) = (rows.first().copied(), rows.last().copied());
        if let Some((b, _)) = lane.0.last() {
            if let Some(pb) = branches.get(b) {
                let min = |a: Option<usize>, b: Option<usize>| match (a, b) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
                from = min(from, pb.fork);
                // (A branch every arm of which leaves has no join: the arm's
                // lane runs to where its path leaves.)
                let arm_end = lane.0.last().and_then(|(_, i)| pb.arms.iter().find(|a| a.index == *i))
                    .and_then(|a| a.exit_row().or(a.rows.map(|r| r.1)));
                to = to.max(pb.join.or(pb.compiler_join).or(arm_end));
            }
        }
        (from, to)
    };
    let mut phantom: BTreeSet<(usize, Leg)> = BTreeSet::new();
    for s in drawn.iter().filter(|s| s.holds && !s.jump) {
        let (from, to) = extent(&s.lane);
        for (row, lanes) in held.range(s.from..=s.to) {
            let inside = from.is_some_and(|f| f <= *row) && to.is_some_and(|t| *row <= t);
            if inside || lanes.contains(&s.lane) || !phantom.insert((*row, s.lane.clone())) { continue; }
            let child = |at: &dyn Fn(&PlaceBranch) -> bool| branches.values().any(|pb| pb.divides() && pb.lane.as_ref() == Some(&s.lane) && at(pb));
            let rule = if *row == s.from && child(&|pb| pb.join == Some(*row) || pb.compiler_join == Some(*row)) { Some("join_row_starts_merged_line") }
                else if *row == s.to && child(&|pb| pb.fork == Some(*row)) { Some("line_ends_at_child_fork") }
                else if lent_dead.get(row).is_some_and(|l| l.contains(&s.lane)) { Some("lent_dead_reference") }
                else { None };
            match rule {
                Some(r) => *accepted.entry(r).or_default() += 1,
                None => {
                    let path = PathKey { route: s.lane.clone(), exit: None };
                    push("stroke-without-cell", base_cause(&path, *row), *row, &path, &s.lane);
                }
            }
        }
    }
    (out.into_iter().collect(), accepted)
}

/// geo7core: one place's inventory and disagreements, as the contract
/// records list them (`facts["contract"]["cells"]`).
#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct CellReport {
    pub function: String,
    pub place: String,
    /// The paths with a cell, those an exit's tail, the cells on code that
    /// runs and those of them holding a value in use.
    pub paths: usize,
    pub exit_paths: usize,
    pub cells: usize,
    pub live_cells: usize,
    pub disagreements: Vec<Disagreement>,
    /// geo7c: per `ACCEPTED` convention, the disagreements it explained.
    pub accepted: BTreeMap<&'static str, usize>,
}

impl CellReport {
    pub(crate) fn new(function: String, place: String, cells: &PlaceCells, disagreements: Vec<Disagreement>, accepted: BTreeMap<&'static str, usize>) -> Self {
        let paths = cells.paths();
        Self { function, place, paths: paths.len(), exit_paths: paths.iter().filter(|p| p.exit.is_some()).count(),
            cells: cells.cells.values().filter(|c| c.runs).count(), live_cells: cells.cells.values().filter(|c| c.runs && c.live()).count(), disagreements, accepted }
    }
}
