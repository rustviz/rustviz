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
        Self { cells, exits: exits.iter().map(|e| (e.id, ExitInfo::of(e))).collect(), }
    }

    /// The paths the place has a cell on.
    pub(crate) fn paths(&self) -> BTreeSet<&PathKey> { self.cells.keys().map(|(p, _)| p).collect() }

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
}
