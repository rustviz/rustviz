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
        && !cells.cells.get(&(path.clone(), row)).is_some_and(|c| c.ends() || c.before.as_ref().is_some_and(|p| p.init == "maybe"));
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
/// before the end's mark). The arm is the path's innermost. Each with the two rows: the
/// one it last holds the value on and the one its end is drawn on.
pub(crate) fn entry_departures(cells: &PlaceCells) -> BTreeMap<(BranchId, usize), (usize, usize)> {
    let mut out = BTreeMap::new();
    for path in cells.paths().into_iter().filter(|p| p.exit.is_none()) {
        let Some((arm, enclosing)) = path.route.0.split_last() else { continue };
        let own: Vec<(usize, &Cell)> = cells.cells.range((path.clone(), 0)..=(path.clone(), usize::MAX)).map(|((_, r), c)| (*r, c)).collect();
        let Some((held, end)) = own.windows(2).find_map(|w| {
            let ((r0, c0), (r1, c1)) = (w[0], w[1]);
            (c0.runs && c1.runs && c0.after.as_ref().is_some_and(super::live_value)
                && c1.before.as_ref().is_none_or(super::live_value) && !c1.after.as_ref().is_some_and(Permission::has_value)).then_some((r0, r1))
        }) else { continue };
        let compatible = |q: &PathKey| enclosing.iter().all(|(b, i)| !q.route.0.iter().any(|(qb, qi)| qb == b && qi != i));
        let other = |q: &PathKey| q.exit.is_none() && !q.route.0.contains(arm) && compatible(q);
        let goes_on = cells.cells.iter().any(|((q, r), c)| *r > held && c.runs && c.live() && other(q));
        // (Not where a sibling path reaches the end's row holding the value:
        // its line goes there, and the end's mark is on it, the paths'
        // ends stated together.)
        let reaches = cells.cells.iter().any(|((q, r), c)| *r == end && other(q) && c.before.as_ref().is_some_and(super::live_value));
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
pub(crate) fn exit_departures(cells: &PlaceCells, never: &BTreeSet<ExitId>) -> BTreeMap<(BranchId, usize), BTreeSet<usize>> {
    let mut out: BTreeMap<(BranchId, usize), BTreeSet<usize>> = BTreeMap::new();
    for ((path, row), _) in cells.cells.iter().filter(|((p, _), c)| p.exit.is_some_and(|e| !never.contains(&e)) && c.runs && c.ends()) {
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

/// geo7core: one place where today's lanes (`PlacePlan::lanes`) and the
/// cell table disagree. These are geo7's drawing work.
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
    ///   lane has no stroke there (a gap; not for a place whose values in
    ///   use are all on one row, drawn as marks only).
    /// - `stroke-without-cell`: a lane is stroked over a row outside the
    ///   rows its paths hold a value in use on (and, for an arm's lane, its
    ///   branch's fork to join): a phantom stroke.
    pub kind: &'static str,
    /// The walkthrough's cause (`cause_of`): `A` an exit's path, `B` a
    /// loop's latch or exit row, `C` a compiler temporary, `-` other.
    pub cause: &'static str,
    pub row: usize,
    pub path: String,
    pub lane: String,
}

/// What the consistency check needs to know of the body besides the place.
pub(crate) struct CheckContext<'a> {
    /// The place is a compiler temporary's column.
    pub temporary: bool,
    /// The rows of the body's loops' heads and closing braces.
    pub loop_rows: &'a BTreeSet<usize>,
    /// Rows where a boundary of the place drops it (a `Drop` effect that
    /// drops something), for `exit-drop-on-going-lane`.
    pub drop_rows: &'a BTreeSet<usize>,
}

/// geo7core: today's lanes against the cell table, one place. Each cell
/// is read on the lane its path is drawn on there (`lane_of` over the
/// path's arms); jump strokes (D15) are skipped, as no cell is on the rows
/// they pass beside.
pub(crate) fn consistency(cells: &PlaceCells, plan: &super::PlacePlan, cx: &CheckContext<'_>) -> Vec<Disagreement> {
    let lane_at = |path: &PathKey, row: usize| drawn_lane_of(&plan.branches, &path.arms(), row);
    let strokes = |lane: &Leg| plan.lanes.get(lane).into_iter().flat_map(|l| l.spans.iter())
        .filter(|sp| !sp.jump && sp.state.has_value());
    let covered = |lane: &Leg, row: usize| strokes(lane).any(|sp| sp.from <= row && row <= sp.to);
    let goes_on = |lane: &Leg, row: usize| strokes(lane).any(|sp| sp.from <= row && row < sp.to);
    let cause = |path: &PathKey, row: usize| if cx.temporary { "C" } else if cx.loop_rows.contains(&row) { "B" }
        else if path.exit.is_some() || cells.exits.values().any(|e| e.row == row) { "A" } else { "-" };
    let mut out: BTreeSet<Disagreement> = BTreeSet::new();
    let mut push = |kind: &'static str, cause: &'static str, row: usize, path: &PathKey, lane: &Leg| {
        out.insert(Disagreement { kind, cause, row, path: path.to_string(), lane: lane.to_string() });
    };
    // (A place whose values in use are all on one row is drawn as that
    // row's marks, with no stroke: no gap.)
    let transient = cells.cells.iter().filter(|((_, _), c)| c.runs && c.live()).map(|((_, r), _)| *r)
        .collect::<BTreeSet<_>>().len() <= 1;
    // (Executed paths only: a checked-only cell, `Cell::runs`, is on no
    // path that runs.)
    for ((path, row), cell) in cells.cells.iter().filter(|(_, c)| c.runs) {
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
        if cell.live() && !transient && !covered(&lane, *row) {
            push("cell-without-stroke", cause(path, *row), *row, path, &lane);
        }
    }
    // (Rows some cell of the place is on: the rows code runs on. Rows with
    // no code are stroked through, never judged.) Per row, the lanes a
    // path holding a value in use there is drawn on.
    let mut held: BTreeMap<usize, BTreeSet<Leg>> = BTreeMap::new();
    for ((path, row), cell) in cells.cells.iter().filter(|(_, c)| c.runs) {
        let lanes = held.entry(*row).or_default();
        if cell.live() { lanes.insert(lane_at(path, *row)); }
    }
    // (Only past the rows the lane's paths hold a value on: an arm's lane is
    // drawn from its branch's fork to its join beside the other arms' rows,
    // which are its path's edges, not phantom strokes.)
    let extent = |lane: &Leg| {
        let rows: Vec<usize> = held.iter().filter(|(_, lanes)| lanes.contains(lane)).map(|(r, _)| *r).collect();
        let (mut from, mut to) = (rows.first().copied(), rows.last().copied());
        if let Some((b, _)) = lane.0.last() {
            if let Some(pb) = plan.branches.get(b) {
                let min = |a: Option<usize>, b: Option<usize>| match (a, b) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
                from = min(from, pb.fork);
                to = to.max(pb.join.or(pb.compiler_join));
            }
        }
        (from, to)
    };
    for (lane, l) in &plan.lanes {
        let (from, to) = extent(lane);
        for sp in l.spans.iter().filter(|sp| !sp.jump && sp.state.has_value()) {
            for (row, lanes) in held.range(sp.from..=sp.to) {
                let inside = from.is_some_and(|f| f <= *row) && to.is_some_and(|t| *row <= t);
                if !inside && !lanes.contains(lane) {
                    let path = PathKey { route: sp.leg.clone(), exit: None };
                    push("stroke-without-cell", cause(&path, *row), *row, &path, lane);
                }
            }
        }
    }
    out.into_iter().collect()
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
}

impl CellReport {
    pub(crate) fn new(function: String, place: String, cells: &PlaceCells, disagreements: Vec<Disagreement>) -> Self {
        let paths = cells.paths();
        Self { function, place, paths: paths.len(), exit_paths: paths.iter().filter(|p| p.exit.is_some()).count(),
            cells: cells.cells.values().filter(|c| c.runs).count(), live_cells: cells.cells.values().filter(|c| c.runs && c.live()).count(), disagreements }
    }
}
