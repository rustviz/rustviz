//! The state table (RustViz 3, P1): what the renderer will read for each
//! column's state on each row, instead of replaying events.
//!
//! Built from the fact layer's [`CrateFacts`] in the plugin (no JSON round
//! trip). A RAP belongs to its compiler body. Its presentation column can
//! represent a different local at each boundary. A row with no state of its own takes the nearest
//! row above it on the same path (design Q3): the caller bounds the search
//! by the first row of the leg it draws, since rows above a leg's start
//! may belong to another arm.

use super::{SharedReferenceJoin, SourceArm, SwitchEdge};
use super::legs::{Boundary as LegBoundary, LegMap};
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{Local, Location};
use rustc_data_structures::fx::FxIndexMap;
use super::schema::{SegmentPoint, ReferenceType, ReferenceTarget, ProjectedPlace, DropRoute, LoanInfo, LoopEdgeKind, BodyFacts, CrateFacts, Extraction, Fact, HolderType, JoinChange, Lent, PartialDrop, Parts, StagedDrop, State, SyntheticCell, SyntheticCells, TransientPlace};
pub use super::schema::MixedInit;
use std::collections::{BTreeMap, BTreeSet};

/// A function declaration as drawn in the source panel. Two declarations
/// can start on the same line. Only the compiler body selects semantic facts.
#[derive(Debug, Clone, Copy)]
pub struct FunctionStart {
    pub body: DefId,
    pub line: usize,
}

/// A column's value on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Init {
    Own,
    Moved,
    /// Moved or unassigned on some paths only.
    Maybe,
    /// Some fields moved out (`parts` says which).
    Partly,
    Unassigned,
}

impl Init {
    pub(crate) fn has_value(self) -> bool {
        matches!(self, Init::Own | Init::Partly | Init::Maybe)
    }

    pub(super) fn parse(s: &str) -> Option<Init> {
        Some(match s {
            "own" => Init::Own,
            "moved" => Init::Moved,
            "maybe" => Init::Maybe,
            "partly" => Init::Partly,
            "unassigned" => Init::Unassigned,
            _ => return None,
        })
    }
}

/// Why a cell differs from the row above (the row's own events about the
/// column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Moved out, to a variable, `f()`, `<return>`.
    Moved { to: String },
    /// A field of it (any depth) moved out (`let x = p.a;` for `p`).
    FieldMoved { field: String, to: String },
    /// A loan restricting the column went out of scope on the CFG edge to
    /// `to_line` (at source column `to_col`): "no further use", "holder
    /// overwritten", "<x> out of scope", "<x> dropped".
    LoanEnded { loan: usize, cause: String, to_line: usize, to_col: usize },
    /// Borrowed here.
    Lent { loan: usize },
    /// Given a value (again: `reassign`; perhaps with none before:
    /// `maybe_had`).
    Assigned { reassign: bool, maybe_had: bool, none: bool },
    /// Its old value dropped ("drops", "drops_if_init", "drops_rest",
    /// "nothing_to_drop"), on this row's path or an early exit's.
    Dropped { local: Option<rustc_middle::mir::Local>, how: &'static str, early_exit: Option<usize>, at_reassign: bool, route: DropRoute, flag: bool, whole_flag: bool },
}

/// One column on one row (or one arm of a row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub(crate) local: Option<rustc_middle::mir::Local>,
    pub init: Init,
    /// The loans in scope that restrict it here.
    pub lent: Vec<Lent>,
    pub(crate) reference_type: Option<ReferenceType>,
    pub(crate) reference_moved_with: Option<String>,
    pub(crate) replaced_references: BTreeSet<usize>,
    pub(crate) maybe_replaced_references: BTreeSet<usize>,
    pub(crate) reference_carriers: BTreeMap<usize, BTreeSet<String>>,
    /// Which fields are moved out, for `Partly` (and an `Own` struct some
    /// of whose fields may have been moved).
    pub parts: Option<Parts>,
    /// True on some paths only: the state is `Maybe`, or a field may have
    /// been moved.
    pub may: bool,
    /// At least one path can skip or overwrite the active borrow.
    pub may_lend: bool,
    /// A part of it with no name (an enum payload) was moved out on some
    /// paths only (`State.unnamed_maybe`).
    pub unnamed_maybe: bool,
    /// Lenders tracked through this column's own value.
    pub borrowed_from: BTreeSet<usize>,
    pub(crate) occupancy: super::semantics::Occupancy,
    pub(crate) value_type: Option<super::semantics::ValueType>,
    /// Lenders tracked through each current holder, on this same boundary.
    pub holder_sources: BTreeMap<String, BTreeSet<usize>>,
    /// For `Maybe`: "moved", "unassigned" or "imaginary".
    pub cause: Option<&'static str>,
    pub mixed_init: Option<MixedInit>,
    /// The loans its value keeps borrowed here, as the borrow checker
    /// counts them (by loan id; `State.holds`): none for a reference no
    /// later row uses, a moved-out or unassigned variable, or a field
    /// column (only variable columns have them).
    pub holds: Vec<usize>,
    pub(crate) caller_reborrow: bool,
    /// The slot's reference is still in use (`liveness.rs`).
    live_reference: super::liveness::Live,
    pub holder_type: Option<HolderType>,
    pub manually_taken: Option<Extraction>,
    pub option_holds: Vec<usize>,
    pub always_assigned: bool,
    /// Moved on every path that runs, yet borrow checking sees "maybe".
    pub borrowck_maybe: bool,
    pub partial_without_drop: bool,
    pub reassigned: Option<bool>,
    pub unwind_before_write: bool,
    pub moved_in_arm: bool,
    pub why: Vec<Why>,
    /// The row this state was read on (the row asked for, or the row
    /// above it that the state carries over from).
    pub from_row: usize,
}

impl Cell {
    /// The active binding is an Option of a reference, and whether it is Copy.
    pub fn option_ref_copy(&self) -> Option<bool> {
        match self.holder_type {
            Some(HolderType::OptionRef { copy, .. }) => Some(copy),
            _ => None,
        }
    }

    pub(crate) fn is_unrestricted_owner(&self) -> bool {
        self.init == Init::Own && self.reference_type.is_none() && self.parts.is_none()
            && !self.may && !self.borrowck_maybe && !self.may_lend && self.lent.is_empty()
            && !self.unnamed_maybe && self.manually_taken.is_none()
    }

    pub(crate) fn reference_live(&self) -> Option<bool> {
        // `live_reference` is set where a boundary state is built. A cell
        // copied from another snapshot keeps the loans it carries as the
        // minimum evidence of use.
        self.reference_type.map(|_| self.live_reference.0 || !self.holds.is_empty() || self.caller_reborrow)
    }
}

pub(crate) type RowCell<'a> = Result<&'a Cell, &'a SyntheticCell>;

/// A complete observation at one drawing boundary. Related places must
/// be read from this view even if another view also contains the column.
#[derive(Clone, Copy)]
enum RowSnapshot<'a> {
    Places(Option<&'a Cells>, Option<&'a SyntheticCells>),
    Join(Option<&'a BTreeMap<String, JoinCell>>, Option<&'a SyntheticCells>),
}

impl<'a> RowSnapshot<'a> {
    fn named(self, name: &str) -> Option<&'a Cell> {
        match self {
            Self::Places(cells, _) => cells?.get(name),
            Self::Join(cells, _) => Some(&cells?.get(name)?.cell),
        }
    }

    fn select(self, column: RowPlanColumn<'_>) -> Option<ObservedCell<'a>> {
        let synthetic = match self {
            Self::Places(_, cells) | Self::Join(_, cells) => cells,
        };
        let cell = column.select(self.named(column.name), synthetic.zip(column.synthetic)
            .and_then(|(cells, place)| cells.get(place)))?;
        Some(ObservedCell { cell, snapshot: self })
    }
}

fn agree_cells<'a>(mut samples: impl Iterator<Item = Option<ObservedCell<'a>>>) -> Option<ObservedCell<'a>> {
    let mut first = samples.next()??;
    for sample in samples {
        let sample = sample?;
        if sample.cell != first.cell {
            return None;
        }
        if !matches!((first.snapshot, sample.snapshot),
            (RowSnapshot::Places(a, _), RowSnapshot::Places(b, _)) if a == b)
        {
            first.snapshot = RowSnapshot::Places(None, None);
        }
    }
    Some(first)
}

#[derive(Clone, Copy)]
pub(crate) struct ObservedCell<'a> {
    pub cell: RowCell<'a>,
    snapshot: RowSnapshot<'a>,
}

impl<'a> ObservedCell<'a> {
    /// The same observation (its related places) with `cell` in place of
    /// the column's own cell.
    pub(crate) fn with_cell<'b>(self, cell: &'b Cell) -> ObservedCell<'b> where 'a: 'b {
        ObservedCell { cell: Ok(cell), snapshot: self.snapshot }
    }

    pub(crate) fn related(self, name: &str) -> Option<&'a Cell> {
        self.snapshot.named(name)
    }

    pub(crate) fn reference_live(self) -> Option<bool> {
        match self.cell {
            Ok(cell) => cell.reference_live(),
            Err(cell) => cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()),
        }
    }
}

pub(crate) struct RowTransition<'a> {
    pub row: usize,
    pub point: SegmentPoint,
    pub boundary: LegBoundary,
    pub on_leg: bool,
    /// This release follows a reference installation in the same
    /// instruction. Its input is the installed value.
    pub after_receipt: bool,
    pub input: Option<ObservedCell<'a>>,
    pub output: Option<ObservedCell<'a>>,
    pub changed: bool,
}

pub(crate) struct CleanupBoundary<'a> {
    pub exit_input: Option<ObservedCell<'a>>,
    pub normal_input: Option<ObservedCell<'a>>,
    pub continuation: Option<(usize, ObservedCell<'a>)>,
    pub release: Option<(usize, SegmentPoint)>,
}

#[derive(Clone, Copy)]
pub(crate) struct RowPlanColumn<'a> {
    pub name: &'a str,
    pub local: Option<Local>,
    pub locals: Option<&'a BTreeSet<Local>>,
    pub synthetic: Option<&'a TransientPlace>,
}

impl RowPlanColumn<'_> {
    pub(crate) fn accepts(self, local: Local) -> bool {
        self.locals.map_or_else(|| self.local.is_none_or(|only| only == local), |locals| locals.contains(&local))
    }

    fn select<'a>(self, named: Option<&'a Cell>, synthetic: Option<&'a SyntheticCell>) -> Option<RowCell<'a>> {
        if self.synthetic.is_some() {
            synthetic.map(Err)
        } else {
            named.filter(|cell| cell.local.is_some_and(|local| self.accepts(local))).map(Ok)
        }
    }
}

#[derive(PartialEq, Eq)]
pub(crate) struct DrawKey<'a> {
    init: Init,
    parts: Option<&'a Parts>,
    absent: &'a [TransientPlace],
    maybe_absent: &'a [TransientPlace],
    lent: Vec<(usize, &'static str)>,
    reference_live: Option<bool>,
    manually_taken: Option<&'a Extraction>,
}

impl<'a> DrawKey<'a> {
    pub(crate) fn of(cell: RowCell<'a>) -> Self {
        let loans = |lent: &[Lent]| lent.iter().map(|l| (l.loan, l.kind)).collect();
        match cell {
            Ok(cell) => Self {
                init: cell.init, parts: cell.parts.as_ref(), absent: &[], maybe_absent: &[],
                lent: loans(&cell.lent), reference_live: cell.reference_live(),
                manually_taken: cell.manually_taken.as_ref(),
            },
            Err(cell) => Self {
                init: cell.init, parts: None, absent: &cell.absent, maybe_absent: &cell.maybe_absent,
                lent: loans(&cell.lent), reference_live: cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()),
                manually_taken: None,
            },
        }
    }
}

/// Ownership at a conditional's continuation, paired with what the
/// executable incoming paths did inside the conditional.
#[derive(Clone, Debug)]
pub struct JoinCell {
    pub(crate) branch: rustc_hir::HirId,
    pub cell: Cell,
    pub change: JoinChange,
    pub maybe_empty_box: bool,
    /// The same shared reference value is present at entry and at the join.
    pub shared_ref_unchanged: Option<SharedReferenceJoin>,
    pub checked_only: bool,
    pub empty_at_runtime: bool,
    pub checked_path_owns: bool,
    /// All executable predecessors have the same initialization state.
    /// A checked-only join or a missing input supplies no runtime proof.
    pub runtime_init: Option<Init>,
    /// Whether a move on an arm that cannot reach this join returns.
    pub leaving_moves: Vec<bool>,
    pub has_leaving_paths: bool,
}

type Cells = BTreeMap<String, Cell>;
type LegStates = Vec<(Vec<SourceArm>, (Cells, SyntheticCells))>;
type EdgeStates = Vec<(Vec<SourceArm>, Vec<SourceArm>, Cells, SyntheticCells)>;

/// Source bounds of a drawn leg for layout, in 1-based character positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmSpan {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

/// An arm of a one-line branch on a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmInfo {
    pub runs: bool,
    runs_at_runtime: bool,
    pub parent: Option<usize>,
    edge: SwitchEdge,
    source: Option<SourceArm>,
    branch: Option<rustc_hir::HirId>,
    has_exit: bool,
    continuing: Option<Cells>,
}

#[derive(Debug, Default)]
struct RowCells {
    /// The row has a state of its own (MIR code runs on it on a way that
    /// goes on): a column missing from it is out of scope there.
    snapshot: bool,
    continues_to: Option<usize>,
    arm_paths: Vec<Vec<SourceArm>>,
    before_arm_paths: Vec<Vec<SourceArm>>,
    leg_entries: LegStates,
    leg_exits: LegStates,
    continuations: BTreeMap<usize, EdgeStates>,
    cells: Cells,
    before: Option<Cells>,
    synthetic_before: SyntheticCells,
    before_scope_end: BTreeMap<String, Cells>,
    runtime_entry: Option<bool>,
    completed_bindings: Cells,
    block_end: bool,
    completed_let: bool,
    jumps: bool,
    /// The row's events by column, each with the arm it happens in.
    why: BTreeMap<String, Vec<(Option<usize>, Why)>>,
    arms: Vec<(ArmInfo, Cells)>,
    synthetic: SyntheticCells,
}

/// Only expose a property of a drawn arm when all its MIR exits agree.
fn agreed<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// One place with one drawn state, except for whether a reference is
/// still used later.
fn same_but_liveness(a: RowCell<'_>, b: RowCell<'_>) -> bool {
    let (mut x, mut y) = (DrawKey::of(a), DrawKey::of(b));
    x.reference_live = None;
    y.reference_live = None;
    x == y && match (a, b) { (Ok(a), Ok(b)) => a.local == b.local, (Err(_), Err(_)) => true, _ => false }
}

/// Samples that draw the same stroke: one place, one drawn state.
fn same_drawing<'a>(mut cells: impl Iterator<Item = Option<ObservedCell<'a>>>) -> Option<ObservedCell<'a>> {
    let first = cells.next()??;
    let key = DrawKey::of(first.cell);
    cells.all(|cell| cell.is_some_and(|cell| DrawKey::of(cell.cell) == key
        && match (cell.cell, first.cell) { (Ok(a), Ok(b)) => a.local == b.local, (Err(_), Err(_)) => true, _ => false }))
        .then_some(first)
}

pub(crate) fn same_arm_path(a: &[SourceArm], b: &[SourceArm]) -> bool {
    a.len() == b.len() && a.iter().all(|arm| b.contains(arm))
}

impl RowCells {
    fn sides(&self, after: bool) -> (&[Vec<SourceArm>], &LegStates) {
        if after { (&self.arm_paths, &self.leg_exits) } else { (&self.before_arm_paths, &self.leg_entries) }
    }

    fn drawing_path<'a>(&'a self, leg: &[SourceArm], after: bool) -> Option<&'a [SourceArm]> {
        let (paths, split) = self.sides(after);
        if let Some((path, _)) = split.iter().find(|(path, _)| same_arm_path(path, leg)) {
            return Some(path);
        }
        let first = paths.first()?;
        (leg.iter().all(|arm| first.contains(arm)) && paths.iter().all(|path| same_arm_path(path, first)))
            .then_some(first)
    }

    fn leg_snapshot(&self, leg: &[SourceArm], after: bool) -> Option<RowSnapshot<'_>> {
        let (paths, split, named, synthetic) = if after {
            (&self.arm_paths, &self.leg_exits, Some(&self.cells), &self.synthetic)
        } else {
            (&self.before_arm_paths, &self.leg_entries, self.before.as_ref(), &self.synthetic_before)
        };
        let (named, synthetic) = if let Some((_, (named, synthetic))) = split.iter()
            .find(|(path, _)| same_arm_path(path, leg))
        {
            (Some(named), synthetic)
        } else if !paths.is_empty() && paths.iter().all(|path| same_arm_path(path, leg)) {
            (named, synthetic)
        } else {
            return None;
        };
        Some(RowSnapshot::Places(named, Some(synthetic)))
    }

    // A column can leave a compiler branch undivided. Where no drawn
    // child leg replaces it, the combined row is its own observation.
    fn combined_snapshot(&self, after: bool) -> RowSnapshot<'_> {
        let (named, synthetic) = if after {
            (Some(&self.cells), &self.synthetic)
        } else {
            (self.before.as_ref(), &self.synthetic_before)
        };
        RowSnapshot::Places(named, Some(synthetic))
    }

    /// A column that is not divided at a conditional or loop inside this
    /// leg is drawn as one line through that region. A row there is
    /// observed on each compiler path that runs it. An arm that leaves
    /// its branch (a return, break or continue) can end a reference's
    /// liveness early: the reference is not used again on that path.
    /// When the paths differ only in that, the line shows the paths that
    /// go on to the branch's join. A row that only leaving arms run
    /// shows the branch's own state when its entry and join agree.
    fn undivided_cell<'a>(&'a self, body: &'a BodyTable, line: usize, column: RowPlanColumn<'_>, leg: &[SourceArm], after: bool) -> Option<ObservedCell<'a>> {
        let (_, split) = self.sides(after);
        let below = |path: &[SourceArm]| leg.iter().all(|arm| path.contains(arm)) && path.len() > leg.len();
        // An arm that leaves (no join input) does so only within its own
        // branch: a row below the join is reached by that path as well.
        let leaves = |arm: &SourceArm| body.arm_boundaries.get(&arm.branch).is_some_and(|arms|
            arms.values().filter(|bounds| bounds.join.is_some()).filter_map(|bounds| bounds.join_from_row)
                .max().is_some_and(|last| line <= last)
                && arms.get(&arm.index).is_none_or(|bounds| bounds.join.is_none()));
        let paths: Vec<_> = split.iter().filter(|(path, _)| below(path))
            .map(|(path, (named, synthetic))| (path, RowSnapshot::Places(Some(named), Some(synthetic)).select(column)))
            .collect();
        if paths.is_empty() { return None; }
        let leaving = |path: &[SourceArm]| path.iter().any(|arm| !leg.contains(arm) && leaves(arm));
        let going_on: Vec<_> = paths.iter().filter(|(path, _)| !leaving(path)).map(|&(_, cell)| cell).collect();
        if going_on.len() == paths.len() {
            // No path leaves here: the row's own summary is the observation.
            return None;
        }
        let chosen = if going_on.is_empty() {
            let branch = agreed(paths.iter().map(|(path, _)|
                path.iter().find(|arm| !leg.contains(arm) && leaves(arm)).map(|arm| arm.branch)))??;
            let arms = body.arm_boundaries.get(&branch)?;
            let entry = RowSnapshot::Places(body.branch_entries.get(&branch), None).select(column);
            same_drawing(std::iter::once(entry).chain(arms.values().filter(|bounds| bounds.join.is_some())
                .map(|bounds| RowSnapshot::Places(bounds.join.as_ref(), None).select(column))))?
        } else {
            same_drawing(going_on.into_iter())?
        };
        // Every path, leaving or not, holds the same value with the same
        // loans; only a reference's later use differs.
        paths.iter().all(|(_, cell)| cell.is_some_and(|cell| same_but_liveness(cell.cell, chosen.cell)))
            .then_some(chosen)
    }

    fn cell_for_drawing<'a>(&'a self, body: &'a BodyTable, line: usize, column: RowPlanColumn<'_>, leg: &[SourceArm], after: bool) -> Option<ObservedCell<'a>> {
        let observed = if let Some(snapshot) = self.leg_snapshot(leg, after) {
            snapshot.select(column)?
        } else if let Some(path) = (!leg.is_empty()).then(|| self.drawing_path(leg, after)).flatten() {
            self.leg_snapshot(path, after)?.select(column)?
        } else {
            let (paths, _) = self.sides(after);
            if paths.is_empty() || !paths.iter().all(|path| leg.iter().all(|arm| path.contains(arm))) {
                return None;
            }
            self.undivided_cell(body, line, column, leg, after)
                .or_else(|| self.combined_snapshot(after).select(column))?
        };
        // A test and the pattern's binding can share a source row. The
        // binding can prove a borrow is live only on its selected arm.
        // Use the compiler's decision input on an undivided parent when
        // the row's exits all belong to that one child.
        let fork = (|| {
            let exit = observed.cell.ok()?;
            if !after || exit.reference_type.is_none() || exit.lent.is_empty() || exit.may_lend { return None; }
            let child = agreed(self.arm_paths.iter().map(|path| {
                let mut extra = path.iter().filter(|arm| !leg.contains(arm));
                let arm = *extra.next()?;
                (extra.next().is_none() && leg.iter().all(|arm| path.contains(arm))).then_some(arm)
            }))??;
            if !self.before_arm_paths.iter().any(|path| same_arm_path(path, leg)) { return None; }
            let fork = RowSnapshot::Places(body.branch_entries.get(&child.branch), None).select(column)?;
            let parent = fork.cell.ok()?;
            (parent.may_lend && parent.local == exit.local
                && DrawKey::of(fork.cell) == DrawKey::of(observed.cell)).then_some(fork)
        })();
        Some(fork.unwrap_or(observed))
    }

    /// An instruction in a common target executes on every incoming edge
    /// to that block. Its event is stored only once on the row.
    fn same_target(&self, a: usize, b: usize) -> bool {
        self.arms.get(a).zip(self.arms.get(b)).is_some_and(|((a, _), (b, _))| a.edge.successor == b.edge.successor)
    }

    fn indices(&self, source: SourceArm) -> impl Iterator<Item = usize> + '_ {
        self.arms.iter().enumerate().filter_map(move |(i, (a, _))| (a.source == Some(source)).then_some(i))
    }

    fn siblings(&self, sources: &[Option<SourceArm>]) -> Option<Vec<Vec<usize>>> {
        let branch = sources.first().copied().flatten()?.branch;
        sources.iter().map(|&s| {
            let source = s?;
            let indices: Vec<_> = self.indices(source).collect();
            (source.branch == branch && !indices.is_empty() && !self.arms.iter().any(|(a, _)|
                a.branch != Some(branch) && a.parent.is_some_and(|p| indices.contains(&p)))).then_some(indices)
        }).collect()
    }
}

#[derive(Debug)]
struct BodyTable {
    borrowed_result: bool,
    closure_captures: BTreeMap<String, usize>,
    closure_capture_list: BTreeMap<String, Vec<(String, &'static str)>>,
    first_line: usize,
    last_line: usize,
    function_body_start: Option<(usize, usize)>,
    rows: BTreeMap<usize, RowCells>,
    successor_counts: BTreeMap<rustc_middle::mir::Location, usize>,
    segment_points: BTreeMap<SegmentPoint, Cells>,
    synthetic_points: BTreeMap<SegmentPoint, SyntheticCells>,
    row_plan_points: BTreeMap<SegmentPoint, (Cells, SyntheticCells)>,
    legs: LegMap<(Cells, SyntheticCells)>,
    cleanup_rows: BTreeMap<usize, Vec<(CleanupColumn, SegmentPoint)>>,
    #[cfg(test)]
    synthetic_cleanup: BTreeMap<(Location, TransientPlace), BTreeMap<SegmentPoint, SyntheticCleanupLeg>>,
    synthetic_joins: FxIndexMap<rustc_hir::HirId, SyntheticJoin>,
    branch_entries: FxIndexMap<rustc_hir::HirId, Cells>,
    synthetic_branch_entries: FxIndexMap<rustc_hir::HirId, SyntheticCells>,
    arm_boundaries: FxIndexMap<rustc_hir::HirId, BTreeMap<usize, ArmBoundaryCells>>,
    loops: FxIndexMap<rustc_hir::HirId, LoopCells>,
    /// Column names, in the facts' order.
    columns: Vec<String>,
    parents: BTreeMap<String, String>,
    moved_places: BTreeMap<rustc_middle::mir::Local, BTreeSet<String>>,
    array_lengths: BTreeMap<(rustc_middle::mir::Local, String), usize>,
    column_types: BTreeMap<String, BTreeMap<Local, super::semantics::ValueType>>,
    boxes: BTreeSet<String>,
    uniform_option_refs: BTreeMap<String, bool>,
    /// Each loan's borrowed place (`s`, `p.a`, `*b`, `v[_]`).
    loans: BTreeMap<usize, LoanInfo>,
    iterator_restrictions: BTreeSet<(Local, usize)>,
    collection_handoffs: BTreeMap<(Local, usize), Vec<(Location, Location)>>,
    drop_holders: BTreeMap<usize, BTreeSet<String>>,
    /// Columns with fields this body can't name (no columns of their own).
    hidden_fields: BTreeSet<String>,
    /// Rows whose code never runs (`BodyFacts::dead_lines`).
    dead_lines: BTreeSet<usize>,
    /// Rows with code that runs (`BodyFacts::run_lines`).
    run_lines: BTreeSet<usize>,
    /// Each branch's arms no MIR entry edge of which runs
    /// (`BodyFacts::dead_arms`).
    dead_arms: FxIndexMap<rustc_hir::HirId, BTreeSet<usize>>,
}

#[derive(Debug)]
enum CleanupColumn {
    Named(Local, String),
    Synthetic(TransientPlace),
}

impl CleanupColumn {
    fn selects(&self, column: RowPlanColumn<'_>) -> bool {
        match (self, column.synthetic) {
            (Self::Named(local, name), None) => column.name == name && column.accepts(*local),
            (Self::Synthetic(root), Some(place)) => root.local == place.local && place.projection.starts_with(&root.projection),
            _ => false,
        }
    }

    fn accepts(&self, cell: RowCell<'_>) -> bool {
        match (self, cell) {
            (Self::Named(local, _), Ok(cell)) => cell.local == Some(*local),
            (Self::Synthetic(_), Err(cell)) => cell.init.has_value(),
            _ => false,
        }
    }
}

impl BodyTable {
    fn point(&self, point: SegmentPoint, column: RowPlanColumn<'_>) -> Option<ObservedCell<'_>> {
        let extra = self.row_plan_points.get(&point);
        let named = self.segment_points.get(&point).or_else(|| extra.map(|(cells, _)| cells));
        let synthetic = self.synthetic_points.get(&point).or_else(|| extra.map(|(_, cells)| cells));
        RowSnapshot::Places(named, synthetic).select(column)
    }

    fn point_on_leg(&self, point: SegmentPoint, column: RowPlanColumn<'_>, leg: &[SourceArm]) -> Option<ObservedCell<'_>> {
        let cell = self.point(point, column)?;
        let selected = (|| {
            let local = match cell.cell { Ok(named) => named.local?, Err(_) => column.synthetic?.local };
            let incoming = self.legs.incoming_points(point, leg, local)?;
            let input = agree_cells(incoming.into_iter().map(|edge| self.point(edge, column)))?;
            // Initialization can be transferred through MIR place effects.
            // Permissions also depend on NLL at the destination point.
            let same_borrows = match (input.cell, cell.cell) {
                (Ok(a), Ok(b)) => a.local == b.local && a.holds == b.holds && a.lent == b.lent
                    && a.option_holds == b.option_holds && a.reference_live() == b.reference_live()
                    && a.reference_type == b.reference_type && a.reference_moved_with == b.reference_moved_with
                    && a.may_lend == b.may_lend && a.borrowed_from == b.borrowed_from
                    && a.reference_carriers == b.reference_carriers && a.holder_sources == b.holder_sources
                    && a.replaced_references == b.replaced_references
                    && a.maybe_replaced_references == b.maybe_replaced_references
                    && a.manually_taken == b.manually_taken,
                (Err(a), Err(b)) => a.holds == b.holds && a.lent == b.lent && a.may_lend == b.may_lend,
                _ => false,
            };
            same_borrows.then_some(ObservedCell { cell: input.cell, snapshot: cell.snapshot })
        })();
        selected.or(Some(cell))
    }

    fn row_cleanup(&self, line: usize, column: RowPlanColumn<'_>, leg: &[SourceArm]) -> Option<ObservedCell<'_>> {
        let inputs = self.cleanup_rows.get(&line)?.iter().filter(|(place, point)| {
            place.selects(column) && self.legs.samples.iter().any(|sample|
                sample.output == *point && leg.iter().all(|arm| sample.leg.contains(arm)))
        });
        agree_cells(inputs.map(|(place, point)| {
            let sample = self.point_on_leg(*point, column, leg)?;
            place.accepts(sample.cell).then_some(sample)
        }))
    }
}

#[derive(Debug)]
struct ArmBoundaryCells {
    entry_row: Option<usize>,
    row_entry: Option<(usize, Cells, SyntheticCells)>,
    join_from_row: Option<usize>,
    entry: Option<Cells>,
    join: Option<Cells>,
    #[cfg(test)]
    join_runs: bool,
    synthetic_entry: Option<SyntheticCells>,
    synthetic_join: Option<SyntheticCells>,
}

#[derive(Debug)]
struct LoopCells {
    breaks: Vec<LoopBreakCells>,
    exhaustion_releases: Vec<super::IteratorRelease>,
}

#[derive(Debug)]
struct LoopBreakCells {
    jump: rustc_hir::HirId,
    landing_row: Option<usize>,
    before_shared_storage_ends: Option<(BTreeSet<Local>, Cells)>,
}

#[derive(Debug)]
struct SyntheticJoin {
    entry: SyntheticCells,
    joined: SyntheticCells,
    executable: Vec<SyntheticCells>,
}

#[cfg(test)]
#[derive(Debug)]
pub(crate) struct SyntheticCleanupLeg {
    pub before: SyntheticCell,
    pub after: SyntheticCell,
    pub remainder: super::schema::TempRemainder,
}

type ScopePartials = BTreeMap<(Option<(rustc_span::BytePos, rustc_span::BytePos)>, rustc_middle::mir::Local, String), Option<PartialDrop>>;
type TryDropKey = (rustc_middle::mir::Local, rustc_span::Span, Option<String>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TryDrop {
    pub how: &'static str,
    pub only_assigned: bool,
    pub flag: bool,
}

#[derive(Debug, Default)]
struct DropWording {
    scope_partials: BTreeMap<usize, ScopePartials>,
    try_drops: BTreeMap<TryDropKey, Option<TryDrop>>,
    staged_try_drops: BTreeMap<TryDropKey, Option<StagedDrop>>,
}

impl DropWording {
    fn from_body(body: &BodyFacts) -> Self {
        fn record<K: Ord, T: PartialEq>(map: &mut BTreeMap<K, Option<T>>, key: K, value: T) {
            use std::collections::btree_map::Entry;
            match map.entry(key) {
                Entry::Vacant(entry) => { entry.insert(Some(value)); }
                Entry::Occupied(mut entry) if entry.get().as_ref() != Some(&value) => { entry.insert(None); }
                Entry::Occupied(_) => {}
            }
        }

        let mut wording = Self::default();
        for row in &body.rows {
            for (site, local, name, partial) in &row.partial_drops {
                let parts = wording.scope_partials.entry(row.line).or_default();
                record(parts, (site.map(|s| (s.lo(), s.hi())), *local, name.clone()), partial.clone());
            }
        }
        for drop in &body.residual_drops {
            let key = (drop.local, drop.site, drop.path.clone());
            if let Some((_, staged)) = &drop.staged {
                record(&mut wording.staged_try_drops, key, staged.clone());
            } else {
                record(&mut wording.try_drops, key, TryDrop { how: drop.how, only_assigned: drop.only_assigned, flag: drop.flag });
            }
        }
        wording
    }
}

#[derive(Debug)]
struct BodyJoins {
    joins: FxIndexMap<rustc_hir::HirId, BTreeMap<String, JoinCell>>,
    continuations: FxIndexMap<rustc_hir::HirId, usize>,
    /// Compiler places for projected columns whose RAP carries no local.
    unique_places: BTreeMap<String, Option<rustc_middle::mir::Local>>,
}

/// The state table of a crate: per fn body, per row (and arm), per
/// column. Rows are source lines: a renderer that hides or inserts lines
/// maps its visual rows back (`VisualizationData::row_lines`) before it
/// asks.
#[derive(Debug, Default)]
pub struct StateTable {
    /// Borrow-end event IDs are unique across the drawing. Loan indices
    /// are local to the event's body.
    pub end_loans: BTreeMap<usize, Vec<usize>>,
    bodies: FxIndexMap<DefId, BodyTable>,
    drop_wording: FxIndexMap<DefId, DropWording>,
    joins: FxIndexMap<DefId, BodyJoins>,
    imaginary_arms: BTreeMap<super::ImaginaryEdgeId, ImaginaryArm>,
}

#[derive(Debug)]
pub struct ImaginaryArm {
    pub entry: Cells,
    pub after: BTreeMap<usize, Cells>,
    pub join: Cells,
    pub changes: BTreeMap<String, super::ImaginaryChange>,
    pub scrutinee_moves: BTreeSet<String>,
    pub initializer_bindings: BTreeMap<String, String>,
}

impl StateTable {
    pub fn from_facts(facts: &CrateFacts) -> StateTable {
        let bodies = facts.bodies.iter().filter(|b| b.kind == "fn")
            .map(|b| (b.def_id, body_table(b))).collect();
        let imaginary_arms = facts.bodies.iter().flat_map(|b| &b.imaginary_edges)
            .map(|e| (e.id, ImaginaryArm {
                entry: cells_of(&e.entry),
                after: e.after.iter().map(|(&row, state)| (row, cells_of(state))).collect(),
                join: cells_of(&e.join),
                changes: e.changes.clone(),
                scrutinee_moves: e.scrutinee_moves.clone(),
                initializer_bindings: e.initializer_bindings.clone(),
            })).collect();
        let drop_wording = facts.bodies.iter().filter(|b| b.kind == "fn")
            .map(|b| (b.def_id, DropWording::from_body(b))).collect();
        let joins = facts.bodies.iter().filter(|b| !b.joins.is_empty())
            .map(|b| (b.def_id, body_joins(b))).collect();
        StateTable { bodies, drop_wording, joins, imaginary_arms, ..Default::default() }
    }

    /// The state of `column` of the MIR body `function` after `row`,
    /// carried from the nearest row at or above it that has a state of
    /// its own, but not above `floor` (the first row of the leg being
    /// drawn; `0` for no bound). None where the column is out of scope
    /// (the nearest state doesn't have it) or nothing is known.
    pub fn cell(&self, function: FunctionStart, column: &str, row: usize, floor: usize) -> Option<Cell> {
        self.cell_on(function, column, row, floor, None)
    }

    /// These loans constrain iteration even if the current reference has
    /// moved out of storage or a conversion returned an unrelated referent.
    /// The table cell must identify the same storage on all its paths.
    /// A handoff authorizes the post-move wording only on its own edge
    /// and boundaries dominated by that edge.
    pub fn collection_handoff(&self, function: FunctionStart, loan: &Lent) -> Option<(Local, bool)> {
        let local = loan.iterator?;
        let edges = self.bodies.get(&function.body)?.collection_handoffs.get(&(local, loan.loan))?;
        Some((local, loan.iterator_handoff.is_some_and(|edge| edges.contains(&edge))))
    }

    pub fn iterator_restricts(&self, function: FunctionStart, loan: &Lent) -> bool {
        loan.iterator.is_some_and(|local| self.bodies.get(&function.body)
            .is_some_and(|b| b.iterator_restrictions.contains(&(local, loan.loan))))
    }

    /// The source row reached by the snapshot's single forward MIR edge.
    pub fn continues_to_row(&self, function: FunctionStart, row: usize) -> Option<usize> {
        self.bodies.get(&function.body)?.rows.get(&row)?.continues_to
    }

    pub fn completed_let(&self, function: FunctionStart, row: usize) -> bool {
        self.bodies.get(&function.body).and_then(|b| b.rows.get(&row)).is_some_and(|r| r.completed_let)
    }

    pub fn loan_cell(&self, function: FunctionStart, column: &str, row: usize, floor: usize) -> Option<Cell> {
        let c = self.cell(function, column, row, floor)?;
        let body = self.bodies.get(&function.body)?;
        (c.from_row == row || body.rows[&c.from_row].continues_to.is_some_and(|n| row < n)).then_some(c)
    }

    /// Read the named arm's exit on a shared row. On an interior row the
    /// displayed arm supplies the bounds for carrying its last state forward.
    pub fn arm_loan_cell(&self, function: FunctionStart, column: &str, row: usize, span: ArmSpan, source: Option<SourceArm>) -> Option<(Cell, Option<SourceArm>)> {
        if row < span.start.0 || row > span.end.0 { return None; }
        let body = self.bodies.get(&function.body)?;
        if body.rows.get(&row).is_some_and(|rc| !rc.arms.is_empty()) {
            let arm = source?;
            return Some((self.source_arm_cell(function, column, row, arm)?, Some(arm)));
        }
        if span.start.0 < row && row < span.end.0 {
            return Some((self.loan_cell(function, column, row, span.start.0 + 1)?, None));
        }
        None
    }

    pub fn source_arm_cell(&self, function: FunctionStart, column: &str, row: usize, arm: SourceArm) -> Option<Cell> {
        let rc = self.bodies.get(&function.body)?.rows.get(&row)?;
        agreed(rc.indices(arm).map(|i| self.cell_in_arm(function, column, row, i)))?
    }

    /// `cell` on one arm of a row with several (`arms`): its own state and
    /// events.
    pub fn cell_in_arm(&self, function: FunctionStart, column: &str, row: usize, arm: usize) -> Option<Cell> {
        self.cell_on(function, column, row, row, Some(arm))
    }

    fn cell_on(&self, function: FunctionStart, column: &str, row: usize, floor: usize, arm: Option<usize>) -> Option<Cell> {
        let body = self.bodies.get(&function.body)?;
        if row < body.first_line || row > body.last_line || floor > row {
            return None;
        }
        let here = body.rows.get(&row);
        let why = here.map(|r| r.why.get(column).into_iter().flatten()
            .filter(|(a, _)| arm.zip(*a).is_none_or(|(i, j)| r.same_target(i, j)))
            .map(|(_, w)| w.clone()).collect()).unwrap_or_default();
        let found = if let Some(i) = arm {
            let r = here?;
            r.arms.get(i).and_then(|(_, cells)| cells.get(column)).map(|c| (row, c.clone()))
        } else {
            let mut out = None;
            for (r, cells) in body.rows.range(floor.max(body.first_line)..=row).rev() {
                if cells.snapshot {
                    out = cells.cells.get(column).map(|c| (*r, c.clone()));
                    break;
                }
            }
            out
        };
        let (from_row, mut cell) = found?;
        cell.from_row = from_row;
        cell.why = why;
        Some(cell)
    }

    pub(crate) fn segment_point_cell(&self, function: FunctionStart, column: &str, point: SegmentPoint) -> Option<&Cell> {
        self.bodies.get(&function.body)?.segment_points.get(&point)?.get(column)
    }

    pub(crate) fn row_plan_cell(
        &self, function: FunctionStart, column: RowPlanColumn<'_>, point: SegmentPoint,
    ) -> Option<ObservedCell<'_>> {
        self.bodies.get(&function.body)?.point(point, column)
    }

    /// All checked inputs on this leg must carry the cleanup place with
    /// the same state. The display row is the shared suffix's entry.
    fn cleanup_continuation<'a>(
        body: &'a BodyTable, column: RowPlanColumn<'_>, leg: &[SourceArm], at: Location,
    ) -> Option<(usize, ObservedCell<'a>)> {
        let inputs = body.legs.cleanup.get(&at)?.iter().filter(|input| {
            (leg.iter().all(|arm| input.leg.contains(arm)) || same_arm_path(leg, &input.history))
                && column.accepts(input.place.local)
                && column.synthetic.is_none_or(|place| place.local == input.place.local
                    && place.projection.starts_with(&input.place.projection))
        });
        let row = inputs.clone().next()?.row;
        let agreed = agree_cells(inputs.map(|input| {
            if input.row != row { return None; }
            let cell = RowSnapshot::Places(Some(&input.cells.0), Some(&input.cells.1)).select(column)?;
            match cell.cell {
                Ok(named) if named.local != Some(input.place.local) => None,
                _ => Some(cell),
            }
        }))?;
        Some((row, agreed))
    }

    pub(crate) fn cleanup_boundary(
        &self, function: FunctionStart, column: RowPlanColumn<'_>, leg: &[SourceArm], scope: &super::ScopeEnd,
    ) -> Option<CleanupBoundary<'_>> {
        let body = self.bodies.get(&function.body)?;
        let input = scope.input()?;
        let exit_input = matches!(scope.single_input(), Some(super::ScopeInput::Exit(_)))
            .then(|| body.point_on_leg(scope.display_input()?, column, leg)).flatten();
        let normal_input = scope.normal_effect().and_then(|_| body.point(scope.display_input()?, column));
        let continuation = scope.normal_effect().and_then(|effect| {
            let (row, incoming) = Self::cleanup_continuation(body, column, leg, effect.at)?;
            let cleanup = body.point(input, column)?;
            let same_place = match (incoming.cell, cleanup.cell) {
                (Ok(a), Ok(b)) => a.local == b.local,
                (Err(_), Err(_)) => true,
                _ => false,
            };
            (same_place && DrawKey::of(incoming.cell) == DrawKey::of(cleanup.cell)).then_some((row, incoming))
        });
        let release = (|| {
            let point = column.local.and_then(|local| body.legs.cleanup_releases.get(&(local, input))).copied().or_else(|| {
                let super::ScopeInput::Normal { incoming, .. } = scope.single_input()? else { return None };
                incoming
            })?;
            let SegmentPoint::Edge { from, .. } = point else { return None };
            let sample = body.legs.samples.iter().find(|sample| sample.output == point
                && leg.iter().all(|arm| sample.leg.contains(arm)))?;
            (body.point_on_leg(SegmentPoint::Before(from), column, leg)?.reference_live() == Some(true)
                && body.point_on_leg(point, column, leg)?.reference_live() == Some(false)).then_some((sample.row, point))
        })();
        Some(CleanupBoundary { exit_input, normal_input, continuation, release })
    }

    /// Intra-row changes in MIR evaluation order. Entry and exit cells
    /// for the row are aggregated separately over its selected leg.
    pub(crate) fn transitions(
        &self, function: FunctionStart, column: RowPlanColumn<'_>, leg: &[SourceArm],
        marked: impl Fn(SegmentPoint) -> bool, receipt: impl Fn(SegmentPoint) -> bool,
    ) -> Vec<RowTransition<'_>> {
        let Some(body) = self.bodies.get(&function.body) else { return Vec::new() };
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        for sample in &body.legs.samples {
            let (row, path, point) = (sample.row, sample.leg.as_slice(), sample.output);
            if !sample.effect { continue; }
            let Some(cells) = body.rows.get(&row) else { continue };
            let entry = cells.drawing_path(leg, false);
            let exit = cells.drawing_path(leg, true);
            let selected_entry = if let LegBoundary::ArmEntry(arm) = sample.boundary {
                // A dedicated layout can omit a compiler arm higher in
                // this path, for example an iterator's Some candidate.
                // The entry still belongs to the same pictured fork.
                if leg.last() != Some(&arm) || !leg.iter().all(|arm| path.contains(arm)) || !marked(point) {
                    continue;
                }
                true
            } else if !leg.is_empty() && !same_arm_path(path, leg) && (!same_arm_path(path, entry.or(exit).unwrap_or(leg))
                || exit.is_some_and(|other| !same_arm_path(path, other))) {
                continue;
            } else { false };
            let at = |point| body.point_on_leg(point, column, path);
            let output = at(point);
            let installed = match point {
                SegmentPoint::Edge { from, to } if to == from.successor_within_block() && marked(point)
                    && receipt(SegmentPoint::After(from)) && output.and_then(ObservedCell::reference_live) == Some(false) =>
                    at(SegmentPoint::After(from)).filter(|cell| cell.reference_live() == Some(true)),
                _ => None,
            };
            let input = installed.or_else(|| at(sample.input));
            // Installing a new reference can keep the same permissions
            // while changing which compiler loans the slot carries.
            // Split an ongoing stroke when the new generation also
            // reaches this leg's row exit. A receipt and its immediate
            // release can instead share a boundary.
            let replaces_reference = receipt(point)
                && input.zip(output).zip(cells.cell_for_drawing(body, row, column, leg, true))
                    .is_some_and(|((before, after), exit)| match (before.cell, after.cell, exit.cell) {
                        (Ok(before), Ok(after), Ok(exit)) => before.reference_live() == Some(true)
                            && after.reference_live() == Some(true) && before.holds != after.holds
                            && after.holds == exit.holds,
                        (Err(before), Err(after), Err(exit)) => before.reference_type.is_some()
                            && !before.holds.is_empty() && !after.holds.is_empty() && before.holds != after.holds
                            && after.holds == exit.holds,
                        _ => false,
                    });
            let changed = replaces_reference
                || input.map(|sample| DrawKey::of(sample.cell)) != output.map(|sample| DrawKey::of(sample.cell));
            // A reborrow's displayed lend can leave the caller's access
            // unchanged. Keep the mark so its approach and continuation
            // meet on that boundary even when the fact cell has one state.
            let caller_lend = output.is_some_and(|sample| sample.cell.is_ok_and(|cell| cell.caller_reborrow));
            if changed || selected_entry || caller_lend && marked(point) {
                let path = if selected_entry { leg } else { path };
                rows.entry(row).or_default().push((path, RowTransition {
                    row, point, boundary: sample.boundary, on_leg: same_arm_path(path, leg),
                    after_receipt: installed.is_some(), input, output, changed,
                }));
            }
        }
        rows.into_values().flat_map(|changes| {
            let path = changes.iter().find(|(path, _)| same_arm_path(path, leg)).map(|(path, _)| *path)
                .or_else(|| agreed(changes.iter().map(|(path, _)| *path)));
            changes.into_iter().filter_map(move |(other, change)|
                path.is_some_and(|path| same_arm_path(path, other)).then_some(change))
        }).collect()
    }

    pub(crate) fn arm_terminal(
        &self, function: FunctionStart, column: RowPlanColumn<'_>, leg: &[SourceArm],
    ) -> Option<(usize, Option<ObservedCell<'_>>)> {
        let body = self.bodies.get(&function.body)?;
        let mut exits = body.legs.terminals.iter()
            .filter(|(_, path, _)| same_arm_path(path, leg));
        let &(row, _, point) = exits.next()?;
        let at = |point| body.point(point, column);
        if exits.clone().any(|&(other_row, _, _)| other_row != row) { return None; }
        let input = agree_cells(std::iter::once(point).chain(exits.map(|&(_, _, other)| other)).map(at));
        Some((row, input))
    }

    pub(crate) fn row_plan_continuations<'a, 'b>(
        &'a self, function: FunctionStart, column: RowPlanColumn<'b>, leg: &'b [SourceArm],
        cleanup_only: bool,
    ) -> impl Iterator<Item = (usize, usize, ObservedCell<'a>)> + 'b
    where 'a: 'b {
        self.bodies.get(&function.body).into_iter().flat_map(move |body| {
            body.rows.iter().flat_map(move |(&from, row)| {
                row.continuations.iter().filter_map(move |(&to, edges)| {
                    let next = body.rows.get(&to)?;
                    let source = row.drawing_path(leg, true).unwrap_or(leg);
                    let target = next.drawing_path(leg, false).unwrap_or(leg);
                    let cell = agree_cells(edges.iter().filter(|(from, to, ..)| {
                        // At a seam, the edge itself can enter or leave
                        // this leg. Both sides must belong to that edge.
                        // Descendant edges can fill only a row pair on
                        // the same unambiguously selected descendant.
                        let selected = from.iter().chain(to).all(|arm| leg.contains(arm))
                            && leg.iter().all(|arm| from.contains(arm) || to.contains(arm));
                        if cleanup_only {
                            // A scope end on an undivided column may be
                            // reached by just one continuing arm.
                            same_arm_path(from, to) && leg.iter().all(|arm| from.contains(arm))
                        } else {
                            selected || !leg.is_empty() && same_arm_path(source, target)
                                && same_arm_path(from, source) && same_arm_path(to, target)
                        }
                    })
                        .map(|(_, _, named, synthetic)| RowSnapshot::Places(Some(named), Some(synthetic)).select(column)))?;
                    Some((from, to, cell))
                })
            })
        })
    }

    pub(crate) fn row_cells<'a, 'b>(
        &'a self, function: FunctionStart, column: RowPlanColumn<'b>, leg: &'b [SourceArm],
    ) -> impl Iterator<Item = (usize, Option<ObservedCell<'a>>, Option<ObservedCell<'a>>, Option<ObservedCell<'a>>, bool)> + 'b
    where 'a: 'b {
        self.bodies.get(&function.body).into_iter().flat_map(move |body| {
            let boundaries = leg.last().and_then(|arm| body.arm_boundaries.get(&arm.branch)?.get(&arm.index));
            let arm_entry = boundaries.and_then(|boundary| boundary.row_entry.as_ref());
            body.rows.iter().map(move |(&line, row)| {
                let join_exit = || {
                    let bounds = boundaries.filter(|bounds| bounds.join_from_row == Some(line))?;
                    RowSnapshot::Places(bounds.join.as_ref(), bounds.synthetic_join.as_ref()).select(column)
                };
                // The selected join can supply a missing row exit. The
                // row's own exit can still precede a separate cleanup
                // or exhaustion mark on the way to the join.
                let row_exit = row.cell_for_drawing(body, line, column, leg, true);
                let mut output = row_exit.or_else(join_exit);
                let join_only = row_exit.is_none() && output.is_some();
                let cleanup = output.is_none_or(|sample| match sample.cell {
                    Ok(cell) => !cell.init.has_value(),
                    Err(cell) => !cell.init.has_value(),
                }).then(|| body.row_cleanup(line, column, leg)).flatten();
                if cleanup.is_some_and(|cell| cell.cell.is_err()) {
                    output = None;
                }
                let entry = row.leg_snapshot(leg, false).and_then(|snapshot| snapshot.select(column))
                    .or_else(|| {
                        let (_, named, synthetic) = arm_entry.filter(|entry| entry.0 == line)?;
                        RowSnapshot::Places(Some(named), Some(synthetic)).select(column)
                    }).or_else(|| row.cell_for_drawing(body, line, column, leg, false));
                let scope_entry = (column.synthetic.is_none() &&
                    row.before_arm_paths.iter().all(|path| same_arm_path(path, leg)))
                    .then(|| RowSnapshot::Places(row.before_scope_end.get(column.name), None).select(column))
                    .flatten();
                let input = cleanup.or(scope_entry).or(entry);
                (line, entry, input, output, join_only)
            })
        })
    }

    #[cfg(test)]
    pub(crate) fn arm_row_exit(
        &self, function: FunctionStart, row: usize, column: &str, leg: &[SourceArm],
        place: Option<&TransientPlace>,
    ) -> Option<Result<&Cell, &SyntheticCell>> {
        let row = self.bodies.get(&function.body)?.rows.get(&row)?;
        let column = RowPlanColumn { name: column, local: None, locals: None, synthetic: place };
        Some(row.leg_snapshot(leg, true)?.select(column)?.cell)
    }

    pub(crate) fn synthetic_point_cell(&self, function: FunctionStart, place: &TransientPlace,
        point: SegmentPoint,
    ) -> Option<&SyntheticCell> {
        self.bodies.get(&function.body)?.synthetic_points.get(&point)?.get(place)
    }

    pub(crate) fn row_plan_fork(&self, function: FunctionStart, column: RowPlanColumn<'_>,
        arm: SourceArm,
    ) -> Option<ObservedCell<'_>> {
        let body = self.bodies.get(&function.body)?;
        RowSnapshot::Places(body.branch_entries.get(&arm.branch), body.synthetic_branch_entries.get(&arm.branch))
            .select(column)
    }

    /// Each known loan has this one direct local carrier and no other
    /// carrier through a reborrow or call. A slot's liveness alone does
    /// not decide the end of a forwarded loan.
    pub(crate) fn sole_reference_slot(&self, function: FunctionStart, cell: &Cell) -> bool {
        let Some(body) = self.bodies.get(&function.body) else { return false };
        // A returned value can carry a loan after its last local use.
        if body.borrowed_result { return false; }
        cell.local.is_some_and(|local| !cell.holds.is_empty() && cell.holds.iter().all(|&id|
            body.loans.get(&id).is_some_and(|loan|
                loan.holders.len() == 1 && loan.direct_locals.len() == 1 && loan.direct_locals.contains(&local))))
    }

    pub(crate) fn row_plan_arm(&self, function: FunctionStart, column: RowPlanColumn<'_>,
        arm: SourceArm, joining: bool,
    ) -> Option<ObservedCell<'_>> {
        let body = self.bodies.get(&function.body)?;
        let route = body.legs.arm(arm);
        let boundary = body.arm_boundaries.get(&arm.branch).and_then(|arms| arms.get(&arm.index))
            .and_then(|bounds| if joining {
                RowSnapshot::Places(bounds.join.as_ref(), bounds.synthetic_join.as_ref()).select(column)
            } else {
                RowSnapshot::Places(bounds.entry.as_ref(), bounds.synthetic_entry.as_ref()).select(column)
            });
        boundary.or_else(|| {
            let route = route?;
            let points = if joining { &route.exits } else { &route.entries };
            agree_cells(points.iter().map(|&point| body.point(point, column)))
        })
    }

    pub(crate) fn row_plan_join(&self, function: FunctionStart, column: RowPlanColumn<'_>,
        branch: rustc_hir::HirId,
    ) -> Option<ObservedCell<'_>> {
        let named = self.joins.get(&function.body).and_then(|body| body.joins.get(&branch));
        let body = self.bodies.get(&function.body)?;
        let at = body.legs.join(branch)?;
        let synthetic = body.synthetic_joins.get(&branch).map(|join| &join.joined);
        let joined = RowSnapshot::Join(named, synthetic).select(column)?;
        // The result receipt is drawn on this join. A loan reaching the
        // receipt in an unnamed operand can acquire its named carrier at
        // the store. Read that exact output for the lender only when its
        // existing restriction survives into the proven destination.
        let receipt = (|| {
            let before = joined.cell.ok()?;
            let [loan] = before.lent.as_slice() else { return None };
            if before.reference_type.is_none() || !before.reference_carriers.get(&loan.loan).is_some_and(BTreeSet::is_empty) {
                return None;
            }
            let stores = named?.iter().filter_map(|(name, j)| Some((name, j.change.result_store?)));
            let mut receipts = stores.filter_map(|(name, store)| {
                if store.block != at.block || store.statement_index < at.statement_index { return None; }
                let observed = body.point(SegmentPoint::After(store), column)?;
                let after = observed.cell.ok()?;
                (after.local == before.local && after.init == before.init && after.holds == before.holds
                    && DrawKey::of(observed.cell) == DrawKey::of(joined.cell)
                    && after.reference_carriers.get(&loan.loan).is_some_and(|names| names.len() == 1 && names.contains(name)))
                    .then_some((store, observed))
            });
            let (store, after) = receipts.next()?;
            receipts.all(|(other, _)| other == store).then_some(after)
        })();
        Some(receipt.unwrap_or(joined))
    }

    /// The checked state and runtime remainder for each executable input
    /// to the same destructor, including its normal successor.
    #[cfg(test)]
    pub(crate) fn synthetic_cleanup_inputs(&self, function: FunctionStart, place: &TransientPlace,
        drop: Location,
    ) -> Option<&BTreeMap<SegmentPoint, SyntheticCleanupLeg>> {
        self.bodies.get(&function.body)?.synthetic_cleanup.get(&(drop, place.clone()))
    }

    /// Every executable input either made this value or left its slot
    /// untouched. A checked-only path does not count as a runtime choice.
    pub(crate) fn synthetic_join_maybe_assigned(&self, body: DefId, branch: rustc_hir::HirId,
        place: &TransientPlace,
    ) -> bool {
        let Some(join) = self.bodies.get(&body).and_then(|body| body.synthetic_joins.get(&branch))
            else { return false };
        if join.entry.get(place).is_none_or(|cell| cell.init != Init::Unassigned)
            || join.joined.get(place).is_none_or(|cell| cell.init != Init::Maybe)
        {
            return false;
        }
        let mut made = false;
        let mut skipped = false;
        for edge in &join.executable {
            match edge.get(place).map(|cell| cell.init) {
                Some(Init::Own) => made = true,
                Some(Init::Unassigned) => skipped = true,
                _ => return false,
            }
        }
        made && skipped
    }

    pub(crate) fn reference_target(&self, function: FunctionStart, column: &str, cell: &Cell, loan: usize) -> Option<ReferenceTarget> {
        self.loan(function, loan)?.reference_targets.get(&(cell.local?, column.to_owned())).copied()
    }

    /// A forward entry into the next row with MIR, on the runtime CFG.
    pub fn next_row_runs(&self, function: FunctionStart, row: usize) -> Option<bool> {
        self.bodies.get(&function.body)?.rows.range(row + 1..).find_map(|(_, r)| r.runtime_entry)
    }

    /// The state between source rows. Read the incoming edges of the
    /// next MIR row, including all predecessors at a join. Empty source
    /// rows between those edges carry the same state.
    pub fn segment_cell(&self, function: FunctionStart, column: &str, row: usize) -> Option<Cell> {
        let b = self.bodies.get(&function.body)?;
        if !(b.first_line..b.last_line).contains(&row) { return None; }
        if let Some(rc) = b.rows.get(&row) {
            if let Some(cell) = rc.completed_bindings.get(column) {
                return Some(Cell { from_row: row, ..cell.clone() });
            }
            if rc.completed_let { return self.cell(function, column, row, row); }
            if rc.snapshot && !rc.block_end && !rc.jumps {
                let mut own = self.cell(function, column, row, row)?;
                // The row's state joins all its exits; the line below it is
                // on the ones that come into the next row (`if let Some(x)
                // = b && x.len() > 1 {`: x is bound in the block below,
                // unassigned only on the way past it). Where those all hold
                // a value, so does the line.
                if own.init == Init::Maybe {
                    let next = b.rows.range(row + 1..).find(|(_, c)| c.before.is_some()).and_then(|(_, c)| c.before.as_ref()?.get(column));
                    // (Its init, as at a block's end below; loans are this
                    // row's, read where its own path leaves it.)
                    if let Some(n) = next.filter(|n| n.local == own.local && n.init == Init::Own) {
                        own.init = n.init;
                        own.parts = n.parts.clone();
                        own.unnamed_maybe = n.unnamed_maybe;
                        own.may = n.may;
                        own.cause = n.cause;
                        own.mixed_init = n.mixed_init;
                        own.always_assigned = n.always_assigned;
                        own.borrowck_maybe = n.borrowck_maybe;
                        own.partial_without_drop = n.partial_without_drop;
                        own.reassigned = n.reassigned;
                        own.unwind_before_write = n.unwind_before_write;
                    }
                }
                return Some(own);
            }
        }
        // A row left only by a jump: the line below it is on the paths
        // that skip it (Q3), which come into the next row.
        let jumps = b.rows.get(&row).is_some_and(|rc| rc.jumps);
        let (&next, boundary) = b.rows.range(row + 1..).find(|(_, c)| c.before.is_some())?;
        let mut cell = boundary.before_scope_end.get(column).and_then(|cells| cells.get(column))
            .or_else(|| boundary.before.as_ref()?.get(column))?.clone();
        let definitely_dropped = boundary.why.get(column).is_some_and(|events| events.iter().any(|(arm, why)|
            arm.is_none() && matches!(why, Why::Dropped { local, how: "drops", early_exit: None, at_reassign: false, .. }
                if *local == cell.local)));
        if let Some(here) = self.cell(function, column, row, row).filter(|here| !jumps && here.local == cell.local) {
            // Paths on which a block-local was never in scope can meet at
            // its StorageDead. Inside its scope the binding has its own state.
            if (definitely_dropped && here.init == Init::Own) || here.why.iter().any(|w| matches!(w, Why::Assigned { .. }))
                || (cell.cause == Some("unassigned") && !boundary.cells.contains_key(column)) {
                return Some(here);
            }
            // Loans are read where the row's own path leaves it: the next
            // row's incoming edges can include a jump's target (`break 'blk
            // &h` lands on the block's value, past the next row), whose
            // loans aren't on this path. (Init still comes from the edges
            // into the next row: a block-local's scope end is there.)
            cell.lent = here.lent;
            cell.replaced_references = here.replaced_references;
            cell.maybe_replaced_references = here.maybe_replaced_references;
            cell.reference_carriers = here.reference_carriers;
            cell.caller_reborrow = here.caller_reborrow;
            cell.live_reference = here.live_reference;
            cell.may_lend = here.may_lend;
            cell.borrowed_from = here.borrowed_from;
            cell.occupancy = here.occupancy;
            cell.value_type = here.value_type;
            cell.holder_sources = here.holder_sources;
            let same_type = cell.holder_type == here.holder_type;
            cell.holds = if same_type { here.holds } else { Vec::new() };
            cell.option_holds = if same_type { here.option_holds } else { Vec::new() };
        }
        cell.from_row = next;
        Some(cell)
    }

    pub fn closure_captures(&self, function: FunctionStart, column: &str) -> Option<usize> {
        self.bodies.get(&function.body)?.closure_captures.get(column).copied()
    }

    /// What a closure column's closure captures, and how.
    pub(crate) fn closure_capture_list(&self, function: FunctionStart, column: &str) -> &[(String, &'static str)] {
        self.bodies.get(&function.body).and_then(|b| b.closure_capture_list.get(column)).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn join_cell(
        &self, body: DefId, id: rustc_hir::HirId,
        column: &crate::svg_generator::data::ResourceAccessPoint,
    ) -> Option<&JoinCell> {
        let body = self.joins.get(&body)?;
        let place = body.joins.get(&id)?.get(column.name())?;
        let local = column.owner_local().or_else(|| column.ref_local()).or_else(|| {
            body.unique_places.get(column.name()).copied().flatten()
        })?;
        (place.cell.local == Some(local)).then_some(place)
    }

    pub(crate) fn join_row(&self, body: DefId, branch: rustc_hir::HirId) -> Option<usize> {
        self.joins.get(&body)?.continuations.get(&branch).copied()
    }

    pub(crate) fn join_field_cell(&self, function: FunctionStart, join: &JoinCell, column: &str) -> Option<&Cell> {
        let field = self.joins.get(&function.body)?.joins.get(&join.branch)?.get(column)?;
        (field.cell.local == join.cell.local).then_some(&field.cell)
    }

    pub fn incoming_cell(&self, function: FunctionStart, column: &str, row: usize) -> Option<&Cell> {
        self.bodies.get(&function.body)?.rows.get(&row)?.before.as_ref()?.get(column)
    }

    pub fn branch_entry_cell(&self, function: FunctionStart, column: &str, branch: rustc_hir::HirId) -> Option<&Cell> {
        self.bodies.get(&function.body)?.branch_entries.get(&branch)?.get(column)
    }

    pub fn arm_boundary_cell(&self, function: FunctionStart, column: &str, arm: SourceArm, joining: bool) -> Option<&Cell> {
        let bounds = self.bodies.get(&function.body)?.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
        let cells = if joining { &bounds.join } else { &bounds.entry };
        cells.as_ref()?.get(column)
    }

    #[cfg(test)]
    pub(crate) fn executable_arm_join_cell(
        &self, function: FunctionStart, arm: SourceArm,
        column: &crate::svg_generator::data::ResourceAccessPoint,
    ) -> Option<&Cell> {
        let bounds = self.bodies.get(&function.body)?.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
        let cell = bounds.join.as_ref()?.get(column.name())?;
        (bounds.join_runs && cell.local == Some(column.scope_local()?)).then_some(cell)
    }

    /// Whole-owner availability on this break's exits to the given
    /// loop. Every MIR copy of the jump must agree about the same
    /// local and preserve it through any shared storage cleanup.
    pub(crate) fn whole_owner_on_break(
        &self, function: FunctionStart, target: rustc_hir::HirId, jump: rustc_hir::HirId,
        column: &crate::svg_generator::data::ResourceAccessPoint,
    ) -> Option<bool> {
        let local = column.scope_local()?;
        agreed(self.owner_break_cells(function, target, jump, column.name(), local)
            .map(|sample| sample.map(|(cell, _)| cell.init == Init::Own)))?
    }

    fn owner_break_cells<'a, 'b>(
        &'a self, function: FunctionStart, target: rustc_hir::HirId, jump: rustc_hir::HirId,
        name: &'b str, local: Local,
    ) -> impl Iterator<Item = Option<(&'a Cell, Option<usize>)>> + 'b
    where 'a: 'b {
        self.bodies.get(&function.body).and_then(|body| body.loops.get(&target))
            .into_iter().flat_map(|table| &table.breaks).filter(move |edge| edge.jump == jump).map(move |edge| {
            let (storage_ends, cells) = edge.before_shared_storage_ends.as_ref()?;
            let cell = cells.get(name)?;
            if cell.local != Some(local) || cell.borrowck_maybe || storage_ends.contains(&local) {
                return None;
            }
            (cell.init == Init::Moved || cell.is_unrestricted_owner()).then_some((cell, edge.landing_row))
        })
    }

    pub(crate) fn row_plan_owner_break_join(
        &self, function: FunctionStart, target: rustc_hir::HirId,
        column: RowPlanColumn<'_>, jumps: impl Iterator<Item = rustc_hir::HirId>,
    ) -> Option<(ObservedCell<'_>, usize)> {
        let local = column.local?;
        // The dots agree on availability. A stroke also describes the
        // incoming value and the loans it carries, so compare those cells.
        let mut incoming = jumps.flat_map(|jump| self.owner_break_cells(function, target, jump, column.name, local));
        let (first, landing) = incoming.next()??;
        (first.is_unrestricted_owner() && incoming.all(|sample| sample == Some((first, landing))))
            .then_some((ObservedCell { cell: Ok(first), snapshot: RowSnapshot::Places(None, None) }, landing?))
    }

    /// Every loan a `for` loop's hidden iterator releases on its loop's
    /// `None` edge, in any loop of the body: a loan that lasts until its
    /// loop ends.
    /// (Not a loan a binding stores directly, `LoanMaker(&n)`: that one
    /// is the binding's, though its lifetime reaches the iterator.)
    pub(crate) fn loop_long_loans(&self, function: FunctionStart) -> BTreeSet<usize> {
        self.bodies.get(&function.body).map(|body| body.loops.values()
            .flat_map(|cells| cells.exhaustion_releases.iter().map(|r| r.loan))
            .filter(|id| self.loan(function, *id).is_some_and(|info| info.direct_holders.is_empty())).collect()).unwrap_or_default()
    }

    /// Loans the hidden iterator releases on this loop's `None` edge.
    pub(crate) fn iterator_releases(
        &self, function: FunctionStart, target: rustc_hir::HirId,
    ) -> &[super::IteratorRelease] {
        self.bodies.get(&function.body).and_then(|body| body.loops.get(&target))
            .map(|cells| cells.exhaustion_releases.as_slice()).unwrap_or_default()
    }

    /// State where this specific arm starts, for a segment above its first MIR row.
    pub fn before_arm_code(&self, function: FunctionStart, column: &str, arm: SourceArm, row: usize) -> Option<&Cell> {
        let bounds = self.bodies.get(&function.body)?.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
        (row < bounds.entry_row?).then_some(())?;
        bounds.entry.as_ref()?.get(column)
    }

    /// A write that may be skipped and whose drop is conditional.
    /// All stores to this column on the row install the empty Option.
    pub fn assigned_none(&self, function: FunctionStart, column: &str, row: usize) -> bool {
        let Some(why) = self.bodies.get(&function.body).and_then(|body| body.rows.get(&row)).and_then(|r| r.why.get(column)) else { return false };
        let mut writes = why.iter().filter_map(|(_, w)| match w { Why::Assigned { none, .. } => Some(*none), _ => None });
        writes.next() == Some(true) && writes.all(|none| none)
    }

    /// A write that may be skipped and whose drop is conditional.
    pub fn skips_reassignment(&self, function: FunctionStart, column: &str, row: usize) -> bool {
        self.conditional_reassignment_drop(function, column, row) == Some("drops_if_init")
    }

    /// The assignment may be skipped, independently of whether a write
    /// that runs definitely drops a previous value.
    pub fn conditional_reassignment_drop(&self, function: FunctionStart, column: &str, row: usize) -> Option<&'static str> {
        let rc = self.bodies.get(&function.body)?.rows.get(&row)?;
        let why = rc.why.get(column)?;
        let mut writes = why.iter().filter(|(_, w)| matches!(w, Why::Assigned { .. }));
        let Some((Some(arm), Why::Assigned { reassign: true, .. })) = writes.next() else { return None };
        if writes.next().is_some() { return None; }
        let mut drops = why.iter().filter_map(|(a, why)| match why {
            Why::Dropped { how: "drops_if_init", at_reassign: true, .. } if a.as_ref() == Some(arm) => Some("drops_if_init"),
            Why::Dropped { how: "drops", flag: true, at_reassign: true, .. } if a.as_ref() == Some(arm) => Some("drops"),
            _ => None,
        });
        let how = drops.next()?;
        if !drops.all(|other| other == how) { return None; }
        let (written, _) = rc.arms.get(*arm)?;
        (written.runs_at_runtime && rc.arms.iter().any(|(a, cells)| a.runs_at_runtime
            && a.edge.switch == written.edge.switch && a.edge.successor != written.edge.successor
            && (how == "drops" || (
                // A shared target's snapshot includes paths from other tests.
                // It cannot establish what skipping this particular write did.
                !rc.arms.iter().any(|(other, _)| other.edge.switch != a.edge.switch && other.edge.successor == a.edge.successor)
                && cells.get(column).is_some_and(|c| c.init == Init::Maybe && c.cause == Some("moved"))))))
            .then_some(how)
    }

    pub fn reassignment_drop(&self, function: FunctionStart, column: &str, row: usize, local: Option<rustc_middle::mir::Local>) -> Option<&'static str> {
        self.drop_kind(function, column, row, local, true)
    }

    pub fn uses_drop_flag(&self, function: FunctionStart, column: &str, row: usize, local: Option<rustc_middle::mir::Local>, reassign: bool) -> bool {
        self.bodies.get(&function.body).and_then(|b| b.rows.get(&row)).and_then(|r| r.why.get(column))
            .is_some_and(|events| events.iter().any(|(_, why)| matches!(why,
                Why::Dropped { local: l, at_reassign, early_exit: None, flag: true, .. }
                    if *at_reassign == reassign && (local.is_none() || *l == local))))
    }

    /// A flag guarding the entire old value also guards its fields.
    pub(crate) fn uses_whole_reassignment_drop_flag(&self, function: FunctionStart, column: &str, row: usize, local: rustc_middle::mir::Local) -> bool {
        self.bodies.get(&function.body).and_then(|b| b.rows.get(&row)).and_then(|r| r.why.get(column))
            .is_some_and(|events| events.iter().any(|(_, why)| matches!(why,
                Why::Dropped { local: Some(l), at_reassign: true, early_exit: None, whole_flag: true, .. }
                    if *l == local)))
    }

    fn drop_kind(&self, function: FunctionStart, column: &str, row: usize, local: Option<rustc_middle::mir::Local>, reassign: bool) -> Option<&'static str> {
        let events = self.bodies.get(&function.body)?.rows.get(&row)?.why.get(column)?.iter()
            .filter(|(_, why)| matches!(why, Why::Dropped { local: l, at_reassign, .. }
                if *at_reassign == reassign && (local.is_none() || *l == local)));
        if events.clone().any(|(_, w)| matches!(w, Why::Dropped { how: "drops_if_init", early_exit: None, route: DropRoute::Shared, .. })) {
            return None;
        }
        let mut drops = events.filter_map(|(_, w)| match w {
            Why::Dropped { how, early_exit: None, route: DropRoute::Normal | DropRoute::Shared, .. } => Some(*how),
            _ => None,
        });
        let how = drops.next()?;
        drops.all(|h| h == how).then_some(how)
    }

    /// A drop on the residual edge of this compiler span, scoped to the
    /// exact local even when different bindings share a column.
    pub fn try_drop(&self, function: FunctionStart, column: &str, local: rustc_middle::mir::Local, span: rustc_span::Span) -> Option<TryDrop> {
        let wording = self.drop_wording.get(&function.body)?;
        let key = (local, span, Some(column.to_owned()));
        wording.try_drops.get(&key).or_else(|| wording.try_drops.get(&(local, span, None))).copied().flatten()
    }

    pub fn staged_try_drop(&self, function: FunctionStart, column: &str, local: rustc_middle::mir::Local, span: rustc_span::Span) -> Option<&StagedDrop> {
        let wording = self.drop_wording.get(&function.body)?;
        wording.staged_try_drops.get(&(local, span, Some(column.to_owned())))?.as_ref()
    }

    pub fn partial_drop(&self, function: FunctionStart, column: &str, row: usize, local: rustc_middle::mir::Local, site: Option<rustc_span::Span>) -> Option<&PartialDrop> {
        self.drop_wording.get(&function.body)?.scope_partials.get(&row)?
            .get(&(site.map(|s| (s.lo(), s.hi())), local, column.to_owned()))?.as_ref()
    }

    /// The next MIR boundary is the function's scope exit and actually
    /// drops the remainder of this place (drop elaboration).
    pub fn drops_rest_at_exit(&self, function: FunctionStart, column: &str, row: usize) -> bool {
        let Some(body) = self.bodies.get(&function.body) else { return false };
        let Some((&next, next_row)) = body.rows.range(row + 1..).next() else { return false };
        next == body.last_line && next_row.why.get(column).is_some_and(|events| events.iter().any(|(_, why)|
            matches!(why, Why::Dropped { how: "drops_rest", early_exit: None, at_reassign: false, .. })))
    }

    /// Every loan of the body, by id.
    pub fn loans(&self, function: FunctionStart) -> impl Iterator<Item = (usize, &LoanInfo)> {
        self.bodies.get(&function.body).into_iter().flat_map(|b| b.loans.iter().map(|(id, info)| (*id, info)))
    }

    pub fn loan(&self, function: FunctionStart, loan: usize) -> Option<&LoanInfo> {
        self.bodies.get(&function.body)?.loans.get(&loan)
    }

    /// D34: a loan that keeps nothing a student can conflict with borrowed:
    /// a constant's record (`LoanInfo::is_constant`), or a shared reborrow
    /// of data reached only through such references (`*text` of `let text
    /// = "hi";`, `text.split_whitespace()`'s auto-ref). The reborrow is real
    /// in MIR, but the data is immutable and `'static`. No holder or "keeps
    /// … borrowed" clause names it; what the reference points to may still
    /// be named.
    pub(crate) fn static_data(&self, function: FunctionStart, loan: usize) -> bool {
        fn go(t: &StateTable, f: FunctionStart, loan: usize, depth: usize) -> bool {
            let Some(info) = t.loan(f, loan) else { return false };
            info.is_constant() || depth < 8 && info.kind == "shared" && !info.made_through.is_empty()
                && info.made_through.iter().all(|&l| go(t, f, l, depth + 1))
        }
        go(self, function, loan, 0)
    }

    /// The incoming reference parameter's loan, keyed by its MIR local.
    /// Its signature boundary can precede the drawing model's first cell.
    pub(crate) fn incoming_reference_loan(&self, function: FunctionStart, local: rustc_middle::mir::Local) -> Option<&LoanInfo> {
        let mut loans = self.bodies.get(&function.body)?.loans.values()
            .filter(|loan| loan.source == "caller" && loan.lender_local == Some(local));
        let loan = loans.next()?;
        loans.next().is_none().then_some(loan)
    }

    pub fn kept_through_drop(&self, function: FunctionStart, loan: usize, holder: &str) -> bool {
        self.bodies.get(&function.body).and_then(|b| b.drop_holders.get(&loan)).is_some_and(|places| places.contains(holder))
    }

    pub fn shared_drop_holder<'a>(&self, function: FunctionStart, column: &str, cell: &'a Cell) -> Option<&'a super::schema::DropLoanHolder> {
        let [loan] = cell.lent.as_slice() else { return None };
        if loan.kind != "shared" || !self.loan(function, loan.loan)?.whole.contains(column) {
            return None;
        }
        loan.drop_holder.as_ref()
    }

    /// Whether the body moves `column`, a place it is in or a place in it
    /// out on some row (a `Move` fact): a column the table says moved (or
    /// maybe moved) with none is out of its scope there, not moved.
    pub fn has_move(&self, function: FunctionStart, column: &str, cell: &Cell) -> bool {
        let Some(b) = self.bodies.get(&function.body) else { return false };
        let me = column.trim_start_matches('*');
        let within = |a: &str, b: &str| a.starts_with(&format!("{b}.")) || a.starts_with(&format!("{b}["));
        let related = |c: &str| {
            let c = c.trim_start_matches('*');
            c == me || within(me, c) || within(c, me)
        };
        cell.local.and_then(|l| b.moved_places.get(&l)).is_some_and(|places| places.iter().any(|p| related(p)))
    }

    /// The arms of a one-line branch on `row` of the fn starting on
    /// `function` (the body that has `column`).
    pub fn arms(&self, function: FunctionStart, row: usize) -> Vec<ArmInfo> {
        self.bodies.get(&function.body)
            .and_then(|b| b.rows.get(&row))
            .map_or(Vec::new(), |r| r.arms.iter().map(|(a, _)| a.clone()).collect())
    }

    /// A one-line conditional gets separate rows when its own exits disagree.
    /// Compare sibling exits of a single decision. A guard can commit to the
    /// same body on several edges, and a nested branch has a separate join.
    pub fn arms_disagree(&self, function: DefId, row: usize, columns: &BTreeSet<String>, sources: &[Option<SourceArm>]) -> bool {
        type Key<'a> = (Init, Vec<(&'static str, String, BTreeSet<String>)>, Option<Parts>, BTreeSet<&'a str>);
        self.bodies.get(&function).is_some_and(|b| {
            // (What it holds: the variables its loans borrow, not a constant
            // or a temporary, which each arm lends anew: `if c { "a" } else
            // { "b" }` holds a string literal either way.)
            let key = |c: &Cell, ends: &BTreeSet<usize>| -> Key<'_> {
                let mut lent: Vec<(&'static str, String, BTreeSet<String>)> = c.lent.iter().filter(|l| !ends.contains(&l.loan))
                    .map(|l| (l.kind, l.holder.clone(), l.current.clone())).collect();
                lent.sort_unstable();
                lent.dedup();
                let holds = c.holds.iter().filter(|l| !ends.contains(l))
                    .filter_map(|l| b.loans.get(l).map(|i| i.lender.as_str()))
                    .filter(|lender| b.columns.iter().any(|col| col == lender || lender.starts_with(&format!("{col}."))))
                    .collect();
                (c.init, lent, c.parts.clone(), holds)
            };
            let Some(r) = b.rows.get(&row) else { return false };
            let Some(arms) = r.siblings(sources) else { return false };
            let ends = |i| r.why.values().flatten().filter_map(|(a, w)| match w {
                Why::LoanEnded { loan, .. } if a.is_some_and(|j| r.same_target(i, j)) => Some(*loan),
                _ => None,
            }).collect();
            columns.iter().any(|col| {
                let states = arms.iter().map(|group| agreed(group.iter().map(|&i|
                    r.arms[i].1.get(col).map(|c| key(c, &ends(i)))))).collect::<Option<Vec<_>>>();
                states.is_some_and(|s| s.windows(2).any(|w| w[0] != w[1]))
            })
        })
    }

    /// The loans of `column` whose end is one of arm `arm`'s own events on
    /// source row `row` (a loan its code last uses, dying on the arm's way
    /// out to the join): the arm's state, read at its exits, still has
    /// them until the ending edge is applied.
    fn arm_loan_ends(&self, function: FunctionStart, column: &str, row: usize, arm: usize) -> Vec<usize> {
        let Some(r) = self.bodies.get(&function.body).and_then(|b| b.rows.get(&row)) else { return Vec::new() };
        r.why.get(column).into_iter().flatten().filter_map(|(a, w)| match w {
            Why::LoanEnded { loan, .. } if a.is_some_and(|i| r.same_target(i, arm)) => Some(*loan),
            _ => None,
        }).collect()
    }

    /// State after the code on a one-line leg, including loans that end
    /// as that leg leaves the row. Tests within a guard or && are part of
    /// one source decision. A nested source branch has its own join.
    pub fn one_line_arm_cell(&self, function: FunctionStart, column: &str, row: usize, source: SourceArm, sources: &[Option<SourceArm>]) -> Option<Cell> {
        let r = self.bodies.get(&function.body)?.rows.get(&row)?;
        if r.arms.iter().any(|(a, _)| a.parent.is_some_and(|p| r.arms[p].0.branch != a.branch)) { return None; }
        r.siblings(sources)?;
        agreed(r.indices(source).map(|i| {
            let mut cell = self.cell_in_arm(function, column, row, i)?;
            let ends = self.arm_loan_ends(function, column, row, i);
            cell.lent.retain(|l| !ends.contains(&l.loan));
            Some(cell)
        }))?
    }

    pub fn arm_has_exit(&self, function: DefId, row: usize, source: SourceArm) -> bool {
        self.bodies.get(&function).and_then(|b| b.rows.get(&row))
            .and_then(|r| agreed(r.indices(source).map(|i| r.arms[i].0.has_exit))) == Some(true)
    }

    /// The exits on an implicit arm have no source body of their own.
    /// All executable edges of the same compiler arm must agree.
    pub fn continuing_arm_cell(&self, function: FunctionStart, column: &str, row: usize, source: SourceArm) -> Option<Cell> {
        let r = self.bodies.get(&function.body)?.rows.get(&row)?;
        let mut cell = agreed(r.indices(source).map(|i| r.arms[i].0.continuing.as_ref()?.get(column)))??.clone();
        cell.from_row = row;
        Some(cell)
    }

    pub fn empty_sibling_cell(&self, function: FunctionStart, column: &str, row: usize, source: SourceArm, other: SourceArm) -> Option<Cell> {
        let r = self.bodies.get(&function.body)?.rows.get(&row)?;
        if source.branch != other.branch || !self.arm_has_exit(function.body, row, source)
            || agreed(r.indices(other).map(|i| r.arms[i].0.continuing.is_some())) != Some(true) { return None; }
        let mut cell = agreed(r.indices(source).map(|i| r.arms[i].1.get(column)))??.clone();
        cell.from_row = row;
        Some(cell)
    }

    /// `column` where the arms of the one branch on the fn's last row join,
    /// before its scope end drops what is left: a fn written on one line
    /// (`fn f(p: P, c: bool) -> String { if c { p.a } else { p.b } }`),
    /// whose rows have no state between them (`segment_cell`). Partly
    /// moved: the fields moved on every arm, and those moved on some arms
    /// only (p.a or p.b). None where no arm moves a part of it, or an arm
    /// moves all of it, or branches nest.
    pub fn arms_joined_cell(&self, function: FunctionStart, column: &str, row: usize) -> Option<Cell> {
        let b = self.bodies.get(&function.body)?;
        let r = b.rows.get(&row).filter(|_| row == b.last_line)?;
        let first = r.arms.first()?;
        if r.arms.iter().any(|(a, _)| a.parent.is_some() || a.edge.switch != first.0.edge.switch) {
            return None;
        }
        let cells: Vec<&Cell> = r.arms.iter().map(|(_, c)| c.get(column)).collect::<Option<_>>()?;
        if !cells.iter().all(|c| c.local == cells[0].local && matches!(c.init, Init::Own | Init::Partly)) {
            return None;
        }
        let moved = |c: &Cell| -> BTreeSet<String> { c.parts.as_ref().map_or(BTreeSet::new(), |p| p.moved.iter().chain(&p.maybe).cloned().collect()) };
        let sure: BTreeSet<String> = cells.iter().map(|c| moved(c)).reduce(|a, b| a.intersection(&b).cloned().collect())?;
        let any: BTreeSet<String> = cells.iter().flat_map(|c| moved(c)).collect();
        if any.is_empty() {
            return None;
        }
        let mut cell = cells[0].clone();
        cell.init = Init::Partly;
        cell.may = any != sure;
        cell.parts = Some(Parts { moved: sure.iter().cloned().collect(), maybe: any.difference(&sure).cloned().collect() });
        cell.lent.retain(|l| cells.iter().all(|c| c.lent.iter().any(|m| m.loan == l.loan)));
        cell.from_row = row;
        cell.why = Vec::new();
        Some(cell)
    }

    /// The borrow checker's state on entering an arm that never runs.
    pub fn imaginary_arm(&self, edge: super::ImaginaryEdgeId) -> Option<&ImaginaryArm> {
        self.imaginary_arms.get(&edge)
    }

    /// Source rows the borrow checker sees but the function body cannot execute.
    pub fn unreachable_rows(&self) -> impl Iterator<Item = ((usize, usize), usize)> + '_ {
        self.bodies.values().filter_map(|b| Some((b.function_body_start?, &b.dead_lines)))
            .flat_map(|(body, rows)| rows.iter().map(move |&row| (body, row)))
    }

    /// A segment that reads the checked path leaving an unreachable row.
    /// Whether a row's code never runs (`BodyFacts::dead_lines`).
    pub fn dead_line(&self, function: FunctionStart, row: usize) -> bool {
        self.bodies.get(&function.body).is_some_and(|b| b.dead_lines.contains(&row))
    }

    /// Whether some code of a row runs (`BodyFacts::run_lines`).
    pub(crate) fn run_line(&self, function: FunctionStart, row: usize) -> bool {
        self.bodies.get(&function.body).is_some_and(|b| b.run_lines.contains(&row))
    }

    /// The arms of `branch` that never run (`BodyFacts::dead_arms`).
    pub(crate) fn dead_arms(&self, function: FunctionStart, branch: rustc_hir::HirId) -> Option<&BTreeSet<usize>> {
        self.bodies.get(&function.body).and_then(|b| b.dead_arms.get(&branch))
    }

    pub fn segment_never_runs(&self, function: FunctionStart, row: usize) -> bool {
        let Some(body) = self.bodies.get(&function.body) else { return false };
        body.dead_lines.contains(&row) && body.rows.get(&row)
            .is_some_and(|r| r.snapshot && !r.block_end && !r.jumps)
    }

    /// The direct field columns of `column` (`p.a`, `p.b` of `p`).
    pub fn fields_of(&self, function: FunctionStart, column: &str) -> Vec<String> {
        let prefix = format!("{}.", column);
        self.bodies.get(&function.body).map_or(Vec::new(), |b| {
            b.columns
                .iter()
                .filter(|n| n.strip_prefix(&prefix).is_some_and(|rest| !rest.is_empty() && !rest.contains('.')))
                .cloned()
                .collect()
        })
    }

    pub fn is_within(&self, function: FunctionStart, column: &str, ancestor: &str) -> bool {
        let Some(body) = self.bodies.get(&function.body) else { return false };
        let mut column = column;
        loop {
            if column == ancestor {
                return true;
            }
            let Some(parent) = body.parents.get(column) else { return false };
            column = parent;
        }
    }

    pub fn is_box(&self, function: FunctionStart, column: &str) -> bool {
        self.bodies.get(&function.body).is_some_and(|b| b.boxes.contains(column))
    }

    pub(crate) fn column_value_type(&self, function: FunctionStart, column: &str, local: Option<Local>) -> Option<super::semantics::ValueType> {
        let types = self.bodies.get(&function.body)?.column_types.get(column)?;
        if let Some(local) = local { return types.get(&local).copied(); }
        let mut values = types.values().copied();
        let first = values.next()?;
        values.all(|ty| ty == first).then_some(first)
    }

    /// The type of a place the model binds a column to (its MIR locals,
    /// geoP1's identity): the one its locals' column facts agree on. (A
    /// place with no local, a temporary or a static, reads the column's.)
    pub(crate) fn place_value_type(&self, function: FunctionStart, column: &str, locals: &BTreeSet<Local>) -> Option<super::semantics::ValueType> {
        if locals.is_empty() { return self.column_value_type(function, column, None); }
        let types = self.bodies.get(&function.body)?.column_types.get(column)?;
        let mut values = types.iter().filter(|(local, _)| locals.contains(local)).map(|(_, ty)| *ty);
        let first = values.next()?;
        values.all(|ty| ty == first).then_some(first)
    }

    pub(crate) fn column_needs_drop(&self, function: FunctionStart, column: &str, local: Option<Local>) -> Option<bool> {
        let types = self.bodies.get(&function.body)?.column_types.get(column)?;
        if let Some(local) = local { return types.get(&local).map(|ty| ty.needs_drop); }
        let mut values = types.values().map(|ty| ty.needs_drop);
        let first = values.next()?;
        values.all(|needs_drop| needs_drop == first).then_some(first)
    }

    /// The event's column can be absent from either side (a new binding,
    /// or one whose scope ends on the same row). Require agreement across
    /// available snapshots if both sides have a binding.
    pub fn option_ref_copy(&self, function: FunctionStart, column: &str, row: Option<usize>) -> Option<bool> {
        let body = self.bodies.get(&function.body)?;
        if let Some(&copy) = body.uniform_option_refs.get(column) {
            // A branch leg may have no cell of its own. All bindings
            // represented by this column have the same type classification.
            return Some(copy);
        }
        let r = body.rows.get(&row?)?;
        let mut cells = [&r.cells].into_iter()
            .chain(r.before.iter())
            .chain(r.arms.iter().map(|(_, cells)| cells))
            .filter_map(|cells| cells.get(column));
        let holder_type = cells.next()?.holder_type?;
        let HolderType::OptionRef { copy, .. } = holder_type else { return None };
        cells.all(|c| c.holder_type == Some(holder_type)).then_some(copy)
    }

    pub fn array_len(&self, function: FunctionStart, column: &str, cell: &Cell) -> Option<usize> {
        self.bodies.get(&function.body)?.array_lengths.get(&(cell.local?, column.to_owned())).copied()
    }

    /// Whether `column`'s field columns are all of its fields (none is
    /// private to another module).
    pub fn fields_complete(&self, function: FunctionStart, column: &str) -> bool {
        // (A Box's payload's fields are its: `*b`'s hidden ones too.)
        self.bodies.get(&function.body)
            .is_some_and(|b| !b.hidden_fields.contains(column) && !b.hidden_fields.contains(&format!("*{column}")))
    }

    /// The first row below `row` with a state of its own, in the body of
    /// this function body (P1-4b's reference
    /// columns).
    pub fn loan_lender(&self, function: FunctionStart, loan: usize) -> Option<&str> {
        self.loan(function, loan).map(|l| l.lender.as_str())
    }

    pub(crate) fn projected_lender(&self, fn_line: FunctionStart, name: &str) -> Option<&ProjectedPlace> {
        self.bodies.get(&fn_line.body)?.loans.values().find_map(|loan|
            (loan.lender == name).then_some(loan.projected.as_ref()).flatten())
    }

    /// The source line `loan` is taken on.
    pub fn loan_line(&self, function: FunctionStart, loan: usize) -> Option<usize> {
        self.loan(function, loan).map(|l| l.line)
    }

    /// Whether `loan` (restricting `column`) borrows the column itself, a
    /// place it is in (`p` for `p.a`) or, for a Box, its contents (`*b`),
    /// rather than a part of it (`p.a` for `p`, an element `v[_]`).
    pub fn lends_whole(&self, function: FunctionStart, column: &str, loan: usize) -> bool {
        let Some(lender) = self.loan_lender(function, loan) else { return false };
        // The facts name a Box payload's fields without the deref (`b.0` for
        // `(*b).0`): a loan of `*b` (or `**b`) covers `b` and them.
        let place = lender.trim_start_matches('*');
        place == column || column.starts_with(&format!("{place}.")) || column.starts_with(&format!("{place}["))
    }

    /// Exact edge on which the loan was issued on this row, and the
    /// number of real successors of that switch, including empty ones.
    pub fn loan_arm(&self, function: FunctionStart, loan: usize) -> Option<(SwitchEdge, usize)> {
        let body = self.bodies.get(&function.body)?;
        let edge = body.loans.get(&loan)?.issued_on?;
        Some((edge, *body.successor_counts.get(&edge.switch)?))
    }

    /// Whether the table contains this MIR body.
    pub fn has_fn(&self, function: FunctionStart) -> bool {
        self.bodies.contains_key(&function.body)
    }
}

fn cells_of(st: &State) -> Cells {
    let mut cells = Cells::new();
    for (col, s) in &st.state {
        let Some(init) = Init::parse(s) else { continue };
        let lent = st.lent.get(col).cloned().unwrap_or_default();
        let parts = st.parts.get(col).cloned();
        let may = init == Init::Maybe || parts.as_ref().is_some_and(|p| !p.maybe.is_empty());
        cells.insert(
            col.clone(),
            Cell {
                local: st.locals.get(col).copied().flatten(),
                init,
                replaced_references: lent.iter().filter(|loan|
                    st.replaced_references.contains(&(col.clone(), loan.loan))).map(|l| l.loan).collect(),
                maybe_replaced_references: lent.iter().filter(|loan|
                    st.maybe_replaced_references.contains(&(col.clone(), loan.loan))).map(|l| l.loan).collect(),
                lent,
                reference_type: st.reference_types.get(col).copied(),
                reference_moved_with: st.reference_moved_with.get(col).cloned(),
                reference_carriers: st.lent.get(col).into_iter().flatten().filter_map(|l|
                    Some((l.loan, st.reference_carriers.get(&l.loan)?.clone()))).collect(),
                parts,
                cause: st.cause.get(col).copied(),
                mixed_init: st.mixed_init.get(col).copied(),
                always_assigned: st.always_assigned.contains(col),
                borrowck_maybe: st.borrowck_maybe.contains(col),
                partial_without_drop: st.partial_without_drop.contains(col),
                reassigned: st.reassigned.get(col).copied(),
                unwind_before_write: st.unwind_before_write.contains(col),
                moved_in_arm: st.moved_in_arm.contains(col),
                may,
                may_lend: st.may_lend.contains(col),
                unnamed_maybe: st.unnamed_maybe.contains(col),
                borrowed_from: st.holder_sources.get(col).cloned().unwrap_or_default(),
                occupancy: st.occupancy.get(col).cloned().unwrap_or_default(),
                value_type: st.value_types.get(col).copied(),
                holder_sources: st
                    .lent
                    .get(col)
                    .into_iter()
                    .flatten()
                    .flat_map(|l| &l.current)
                    .filter_map(|h| Some((h.clone(), st.holder_sources.get(h)?.clone())))
                    .collect(),
                holds: st.holds.get(col).cloned().or_else(||
                    st.field_holds.get(col).map(|loans| loans.iter().copied().collect())
                ).unwrap_or_default(),
                caller_reborrow: st.locals.get(col).copied().flatten()
                    .is_some_and(|local| st.caller_reborrow.contains(&local)),
                live_reference: super::liveness::Live(st.live_references.contains(col)),
                holder_type: st.holder_types.get(col).copied(),
                manually_taken: st.manually_taken.get(col).cloned(),
                option_holds: st.option_holds.get(col).cloned().unwrap_or_default(),
                from_row: 0,
                why: Vec::new(),
            },
        );
    }
    cells
}

fn body_table(b: &BodyFacts) -> BodyTable {
    // Which columns a loan restricts, for its events.
    let loan_cols: BTreeMap<usize, &Vec<String>> = b.loans.iter().map(|l| (l.loan, &l.columns)).collect();
    let columns: Vec<String> = b.columns.iter().map(|c| c.name.clone()).collect();
    // The columns a field path is inside (`p` for `p.a.b`, `b` for `b.a`).
    let containing = |path: &str| -> Vec<String> {
        columns.iter().filter(|c| path.starts_with(&format!("{}.", c))).cloned().collect()
    };
    let mut moved_places = BTreeMap::<_, BTreeSet<_>>::new();
    let mut rows = BTreeMap::new();
    let leg_cells = |states: &[(Vec<SourceArm>, State)]| {
        states.iter().map(|(path, state)| (path.clone(), (cells_of(state), state.synthetic.clone()))).collect()
    };
    for r in &b.rows {
        let mut rc = RowCells { snapshot: !r.after.state.is_empty() || !r.after.locals.is_empty(), continues_to: r.continues_to, arm_paths: r.arm_paths.clone(), before_arm_paths: r.before_arm_paths.clone(), cells: cells_of(&r.after), before: r.before.as_ref().map(cells_of), runtime_entry: r.runtime_entry, completed_bindings: r.completed_bindings.iter().flat_map(cells_of).collect(), block_end: r.block_end, completed_let: r.completed_let, jumps: r.jumps, ..Default::default() };
        rc.leg_entries = leg_cells(&r.leg_entries);
        rc.leg_exits = leg_cells(&r.leg_exits);
        if let Some(before) = &r.before {
            rc.synthetic_before = before.synthetic.clone();
        }
        rc.continuations = r.arm_continuations.iter().map(|(&next, edges)| {
            (next, edges.iter().map(|edge| (edge.from.clone(), edge.to.clone(),
                cells_of(&edge.state), edge.state.synthetic.clone())).collect())
        }).collect();
        rc.before_scope_end = r.before_scope_end.iter()
            .map(|(column, state)| (column.clone(), cells_of(state))).collect();
        rc.synthetic = r.after.synthetic.clone();
        for a in &r.arms {
            let exit = b.switches.binary_search_by_key(&a.edge, |e| e.edge).ok().map(|i| &b.switches[i]);
            let branch = exit.and_then(|e| e.branch);
            let source = exit.and_then(|e| Some(SourceArm { branch: branch?, index: e.arm? }));
            let info = ArmInfo { edge: a.edge, branch, source, runs: a.runs, runs_at_runtime: a.runs_at_runtime,
                parent: a.parent, has_exit: a.has_exit, continuing: a.continuing.as_ref().map(cells_of) };
            rc.arms.push((info, cells_of(&a.after)));
        }
        for ev in &r.facts {
            let arm = ev.arm;
            let mut add = |col: &str, w: Why| rc.why.entry(col.to_owned()).or_default().push((arm, w));
            match &ev.fact {
                Fact::Move { path, to, .. } => {
                    if let Some(local) = ev.place_local { moved_places.entry(local).or_default().insert(path.clone()); }
                    add(path, Why::Moved { to: to.clone() });
                    for c in containing(path) {
                        add(&c, Why::FieldMoved { field: path.clone(), to: to.clone() });
                    }
                }
                Fact::Init { path, reassign, maybe_had, from } => add(path, Why::Assigned { reassign: *reassign, maybe_had: *maybe_had, none: from == "Option::None" }),
                Fact::Drop { path, how, early_exit, at_reassign, .. } if ev.drop_route != DropRoute::Unwind => add(path, Why::Dropped {
                    local: ev.place_local, how, early_exit: *early_exit, at_reassign: *at_reassign, route: ev.drop_route, flag: b.drop_flags.contains(&ev.location) || b.drop_part_flags.contains(&(ev.location, path.clone())),
                    whole_flag: b.drop_flags.contains(&ev.location),
                }),
                Fact::Borrow { loan, .. } => {
                    for c in loan_cols.get(loan).into_iter().flat_map(|v| v.iter()) {
                        add(c, Why::Lent { loan: *loan });
                    }
                }
                Fact::BorrowEnd { loan, why, to_line, to_col, .. } => {
                    for c in loan_cols.get(loan).into_iter().flat_map(|v| v.iter()) {
                        add(c, Why::LoanEnded { loan: *loan, cause: why.clone(), to_line: *to_line, to_col: *to_col });
                    }
                }
                _ => {}
            }
        }
        rows.insert(r.line, rc);
    }
    let array_lengths = b.columns.iter().filter_map(|c| Some(((c.local, c.name.clone()), c.array_len?))).collect();
    let mut column_types = BTreeMap::<_, BTreeMap<_, _>>::new();
    for c in &b.columns {
        column_types.entry(c.name.clone()).or_default().insert(c.local, c.value_type);
    }
    let boxes = b.columns.iter().filter(|c| c.is_box).map(|c| c.name.clone()).collect();
    let loans = b.loans.iter().map(|l| (l.loan, l.clone())).collect();
    let hidden_fields = b.columns.iter().filter(|c| c.hidden_fields).map(|c| c.name.clone()).collect();
    let mut successor_counts = BTreeMap::new();
    for exit in &b.switches {
        *successor_counts.entry(exit.edge.switch).or_default() += 1;
    }
    let parents = b.columns.iter().filter_map(|c| Some((c.name.clone(), c.parent.clone()?))).collect();
    let branch_entries = b.branch_entries.iter().map(|(&branch, state)| (branch, cells_of(state))).collect();
    let synthetic_branch_entries = b.branch_entries.iter().map(|(&branch, state)|
        (branch, state.synthetic.clone())).collect();
    let arm_boundaries = b.arm_boundaries.iter().map(|(&branch, arms)| {
        (branch, arms.iter().map(|(&index, bounds)| (index, ArmBoundaryCells {
            entry_row: bounds.entry_row,
            row_entry: bounds.row_entry.as_ref().map(|(row, state)| (*row, cells_of(state), state.synthetic.clone())),
            join_from_row: bounds.join_from_row,
            entry: bounds.entry.as_ref().map(cells_of),
            join: bounds.join.as_ref().map(cells_of),
            #[cfg(test)]
            join_runs: bounds.join_runs,
            synthetic_entry: bounds.entry.as_ref().map(|state| state.synthetic.clone()),
            synthetic_join: bounds.join.as_ref().map(|state| state.synthetic.clone()),
        })).collect())
    }).collect();
    let loops = b.loops.iter().map(|(&target, state)| {
        let breaks = state.edges.iter().filter(|edge| edge.kind == LoopEdgeKind::Break).filter_map(|edge| {
            Some(LoopBreakCells {
                jump: edge.jump?,
                landing_row: edge.landing_row,
                before_shared_storage_ends: edge.shared_storage_ends.as_ref().filter(|_| edge.runs)
                    .map(|ends| (ends.clone(), cells_of(&edge.state))),
            })
        }).collect();
        (target, LoopCells { breaks, exhaustion_releases: state.exhaustion_releases.clone() })
    }).collect();
    let iterator_restrictions = b.iterators.iter().flat_map(|it|
        it.opaque_item_loans.iter().filter(|_| !it.identity).chain(it.bindings.iter().filter(|_| it.moves_references)
            .flat_map(|binding| binding.loans.intersection(&it.loans))).map(|&loan| (it.storage, loan))).collect();
    let mut collection_handoffs = BTreeMap::<_, Vec<_>>::new();
    for it in b.iterators.iter().filter(|it| it.borrows_collection) {
        for handoff in it.bindings.iter().flat_map(|binding| &binding.handoffs) {
            if it.opaque_item_loans.contains(&handoff.loan) { continue; }
            if let Some(to) = handoff.occurrence.successor {
                collection_handoffs.entry((it.storage, handoff.loan)).or_default().push((handoff.occurrence.at, to));
            }
        }
    }
    let row_plan_points = b.row_plan_points.iter().map(|(&point, state)|
        (point, (cells_of(state), state.synthetic.clone()))).collect();
    let segment_points = b.segment_points.iter().map(|(&point, state)| (point, cells_of(state))).collect();
    let synthetic_points = b.segment_points.iter().filter(|(_, state)| !state.synthetic.is_empty())
        .map(|(&point, state)| (point, state.synthetic.clone())).collect();
    let mut cleanup_rows: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (local, column, row, point) in b.scope_ends.normal_inputs() {
        cleanup_rows.entry(row).or_default().push((CleanupColumn::Named(local, column.to_owned()), point));
    }
    // A lifetime-extended temporary may reach cleanup on a different
    // edge from the row's entry. An initializer that can skip creating
    // this temporary needs separate cells for its cleanup paths.
    let unconditional: BTreeSet<_> = b.temps.iter().filter(|temp| temp.extended && !temp.conditional)
        .map(|temp| temp.local).collect();
    for row in &b.rows {
        for event in &row.facts {
            let Fact::TempDrop { place, extended: true, early_exit: None, .. } = &event.fact else { continue };
            if event.drop_route == DropRoute::Normal && unconditional.contains(&place.local) {
                cleanup_rows.entry(row.line).or_default().push((CleanupColumn::Synthetic(place.clone()),
                    SegmentPoint::Before(event.occurrence.at)));
            }
        }
    }
    #[cfg(test)]
    let synthetic_cleanup = b.synthetic_cleanup.iter().filter_map(|((drop, place), inputs)| {
        let at = |point| b.segment_points.get(&point)?.synthetic.get(place);
        let before = at(SegmentPoint::Before(*drop))?;
        let after = at(SegmentPoint::After(*drop))?;
        if after.init.has_value() { return None; }
        let legs = inputs.iter().map(|(&point, remainder)| {
            let mut input = at(point)?.clone();
            // The shared suffix cannot change this place or issue a loan.
            // A restriction present at both ends of the suffix survives.
            input.lent.retain(|loan| before.lent.iter().any(|live| live.loan == loan.loan));
            input.holds.retain(|loan| before.holds.contains(loan));
            let mut after = after.clone();
            if !input.init.has_value() {
                after.init = input.init;
            }
            Some((point, SyntheticCleanupLeg { before: input, after, remainder: remainder.clone() }))
        }).collect::<Option<_>>()?;
        Some(((*drop, place.clone()), legs))
    }).collect();
    let synthetic_joins = b.joins.iter().filter_map(|(&id, join)| {
        let entry = &b.branch_entries.get(&id)?.synthetic;
        (!entry.is_empty()).then(|| (id, SyntheticJoin {
            entry: entry.clone(),
            joined: join.state.synthetic.clone(),
            executable: join.incoming.iter().filter(|edge| edge.runs).map(|edge| edge.synthetic.clone()).collect(),
        }))
    }).collect();
    BodyTable { borrowed_result: b.borrowed_result,
        iterator_restrictions, collection_handoffs, successor_counts, segment_points, synthetic_points,
        row_plan_points, legs: b.legs.map_cells(|state| (cells_of(state), state.synthetic.clone())), cleanup_rows,
        #[cfg(test)]
        synthetic_cleanup,
        synthetic_joins, closure_captures: b.closure_captures.clone(), closure_capture_list: b.closure_capture_list.clone(),
        drop_holders: b.drop_holders.clone(), branch_entries, synthetic_branch_entries, arm_boundaries, loops, first_line: b.first_line,
        last_line: b.last_line, function_body_start: b.function_body_start, rows,
        columns, parents, moved_places,
        array_lengths, column_types, boxes, uniform_option_refs: b.uniform_option_refs.clone(), loans,
        hidden_fields, dead_lines: b.dead_lines.clone(), run_lines: b.run_lines.clone(),
        dead_arms: b.dead_arms.clone() }
}

fn body_joins(b: &BodyFacts) -> BodyJoins {
    let joins = b.joins.iter().map(|(&id, join)| {
        let places = cells_of(&join.state).into_iter().map(|(name, cell)| {
            let change = join.changes.get(&name).copied().unwrap_or_default();
            let maybe_empty_box = join.state.maybe_empty_box.contains(&name);
            let shared_ref_unchanged = cell.local.and_then(|local| join.unchanged_shared_refs.get(&local).copied());
            let empty_at_runtime = join.empty_at_runtime.contains(&name);
            let checked_path_owns = join.incoming.iter().any(|edge| !edge.runs && edge.state.get(&name) == Some(&"own"));
            let runtime_init = agreed(join.incoming.iter().filter(|edge| edge.runs)
                .map(|edge| edge.state.get(&name).and_then(|state| Init::parse(state)))).flatten();
            let leaving_moves = join.diverging.iter().filter(|edge| edge.moved.contains(&name)).map(|edge| edge.returns).collect();
            (name, JoinCell { leaving_moves, has_leaving_paths: !join.diverging.is_empty(), branch: id, cell, change, maybe_empty_box, shared_ref_unchanged, checked_only: join.checked_only, empty_at_runtime, checked_path_owns, runtime_init })
        }).collect();
        (id, places)
    }).collect();
    let mut unique_places = BTreeMap::new();
    for column in &b.columns {
        unique_places.entry(column.name.clone()).and_modify(|local| {
            if *local != Some(column.local) { *local = None; }
        }).or_insert(Some(column.local));
    }
    let continuations = b.joins.iter().filter_map(|(&id, join)| Some((id, join.continuation_row?))).collect();
    BodyJoins { joins, continuations, unique_places }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::schema::{Arm, BodyFacts, ColumnInfo, Ev, LoanInfo, Row, State};

    fn state(cols: &[(&str, &'static str)], lent: &[(&str, usize, &'static str)]) -> State {
        let mut after = State::default();
        for (c, s) in cols {
            after.state.insert(c.to_string(), s);
        }
        for (c, loan, kind) in lent {
            after.lent.entry(c.to_string()).or_default().push(Lent { loan: *loan, kind, holder: "r".into(), ..Default::default() });
        }
        after
    }

    fn row(line: usize, cols: &[(&str, &'static str)], lent: &[(&str, usize, &'static str)], facts: Vec<(Option<usize>, Fact)>) -> Row {
        let facts = facts.into_iter().map(|(arm, fact)| Ev { location: rustc_middle::mir::Location::START, display_location: rustc_middle::mir::Location::START, place_local: None, drop_route: DropRoute::Normal, drop_place: None, occurrence: super::super::Occurrence::at(rustc_middle::mir::Location::START), end_places: vec![], holder_proofs: vec![], exact_end_places: vec![], wording_end_places: vec![], operand_end_places: vec![], stopped_references: BTreeSet::new(), lender_writable: false, continuing_places: vec![], continuing_iterator: None, collection_released: false, collection_shared_holder: None, fieldless_operand: None, caller_slot: None, transfer_paths: vec![], col: 1, arm, fact, order: (0, 0, 0) }).collect();
        Row { line, after: state(cols, lent), facts, ..Default::default() }
    }

    fn col(name: &str) -> ColumnInfo {
        ColumnInfo { local: rustc_middle::mir::Local::from_usize(1), name: name.into(), parent: None, root: name.split('.').next().unwrap().into(), kind: "var", copy: false, needs_drop: true, value_type: super::super::semantics::ValueType { copy: false, needs_drop: true, resource: true, reference: None, referent_resource: None }, is_box: false, array_len: None, hidden_fields: false }
    }

    fn body(func: &str, first: usize, cols: &[&str], rows: Vec<Row>) -> BodyFacts {
        BodyFacts {
            borrowed_result: false,
            writes: BTreeMap::new(),
            scope_ends: Default::default(),
            call_relationships: Default::default(),
            value_flow: Default::default(),
            joined_argument_loans: Default::default(),
            exact_reborrow_parents: Default::default(),
            usable_after_release: Default::default(),
            segment_points: Default::default(),
            row_plan_points: Default::default(),
            legs: Default::default(),
            leg_census: None,
            synthetic_cleanup: Default::default(),
            window_only_points: Default::default(),
            projected_columns: Default::default(),
            residual_drops: Vec::new(),
            skipped_residuals: BTreeSet::new(),
            short_call_borrows: Default::default(),
            drop_holders: Default::default(),
            reassign_drop_loans: Default::default(),
            drop_moves: Default::default(),
            short_circuit_branches: Default::default(),
            explicit_drop_ends: Default::default(),
            switches: vec![],
            loops: Default::default(),
            returned_reference_loans: Default::default(),
            closure_result_loans: Default::default(),
            variant_constructions: Default::default(),
            bindings: Default::default(),
            indexed_reads: BTreeMap::new(),
            aggregate_loans: Default::default(),
            issued_operand_loans: Default::default(),
            returned_operand_loans: Default::default(),
            conditional_ends: Default::default(),
            restored_reborrows: Default::default(), direct_releases: Default::default(),
            inline_holder_ends: vec![],
            definite_hold_origins: Default::default(),
            definite_reborrow_sources: Default::default(),
            evaluated_spans: Vec::new(),
            implicit_mut_reborrows: Default::default(),
            effect_sites: Default::default(),
            drop_flags: Default::default(),
            drop_part_flags: Default::default(),
            constructed_vecs: Default::default(),
            def_id: def(1),
            take_calls: BTreeSet::new(),
            skipped_closure_returns: Default::default(),
            func: func.into(),
            kind: "fn",
            parent: None,
            first_line: first,
            last_line: first + 9,
            function_body_start: Some((first, 0)),
            vars: Vec::new(),
            columns: cols.iter().map(|c| col(c)).collect(),
            uniform_option_refs: Default::default(),
            closure_captures: Default::default(), closure_capture_list: Default::default(),
            payload_holders: Default::default(),
            iterators: Vec::new(),
            binding_loans: BTreeMap::new(),
            swapped_holder_bindings: BTreeMap::new(),
            loans: vec![LoanInfo {
                borrowed_type: None, borrow_target: None,
                temp_fields: None, temp_borrow: None,
                projected: None,
                payload: None,
                issue: None,
                lender_local: None,
                reference_label: None,
                reference_drop_holders: Default::default(),
                inherited_holders: Default::default(),
                region_holder: None,
                reference_targets: Default::default(),
                private_fields: Default::default(),
                issued_on: None,
                issuance_path: vec![],
                loan: 0,
                line: 3,
                col: 5,
                lender: "s".into(),
                box_payload: false,
                columns: vec!["s".into()],
                whole: BTreeSet::from(["s".into()]),
                direct_holder: Some("r".into()),
                holds_ref_slot: false,
                part_of: Vec::new(),
                runs: true,
                kind: "shared",
                two_phase: false,
                through: None,
                holders: vec!["r".into()],
                to_call: None,
                in_macro: None,
                end_lines: vec![5],
                source: "borrow",
                made_through: Vec::new(),
                direct_locals: BTreeSet::new(),
                direct_holders: vec!["r".into()],
                holder_stores: Vec::new(),
                via_call: Vec::new(),
                implicit: false,
                guard: None,
            }],
            rows,
            temps: Vec::new(),
            promoted_operands: Default::default(),
            notes: Vec::new(),
            binding_sources: Vec::new(),
            joins: Default::default(),
            branch_entries: Default::default(),
            arm_boundaries: Default::default(),
            dead_lines: BTreeSet::new(),
            dead_regions: Vec::new(),
            run_lines: BTreeSet::new(),
            checked_joins: Vec::new(),
            dead_blocks: BTreeSet::new(), floor_exempt: BTreeSet::new(), capture: BTreeSet::new(), row_exit_paths: BTreeMap::new(),
            normal_end_dead: false,
            let_else_stores: Vec::new(),
            dead_arms: Default::default(),
            dead_guarded_bodies: Default::default(),
            imaginary_edges: Vec::new(),
        }
    }

    fn main_body() -> BodyFacts {
        let mut one_line = row(8, &[("s", "maybe")], &[], vec![(Some(0), Fact::Move { path: "s".into(), to: "f()".into(), in_macro: None })]);
        one_line.after.cause.insert("s".into(), "moved");
        one_line.arms = vec![
            Arm { runs: true, runs_at_runtime: true, branch: 0, arm: 0, parent: None, col_lo: 10, col_hi: 20, has_exit: true,
                edge: SwitchEdge { switch: rustc_middle::mir::Location::START, successor: rustc_middle::mir::BasicBlock::from_usize(1) }, continuing: None, after: state(&[("s", "moved")], &[]) },
            Arm { runs: true, runs_at_runtime: true, branch: 0, arm: 1, parent: None, col_lo: 30, col_hi: 40, has_exit: true,
                edge: SwitchEdge { switch: rustc_middle::mir::Location::START, successor: rustc_middle::mir::BasicBlock::from_usize(2) }, continuing: None, after: state(&[("s", "own")], &[]) },
        ];
        body("main", 1, &["s", "p", "p.a"], vec![
            row(2, &[("s", "own")], &[], vec![(None, Fact::Init { path: "s".into(), from: "<value>".into(), reassign: false, maybe_had: false })]),
            row(3, &[("s", "own")], &[("s", 0, "shared")], vec![(None, Fact::Borrow { loan: 0, lender: "s".into(), kind: "shared", holder: "r".into() })]),
            row(5, &[("s", "own")], &[], vec![(None, Fact::BorrowEnd { loan: 0, lender: "s".into(), holder: "r".into(), why: "no further use".into(), to_line: 6, to_col: 5 })]),
            row(6, &[("s", "own"), ("p", "partly"), ("p.a", "moved")], &[], vec![(None, Fact::Move { path: "p.a".into(), to: "x".into(), in_macro: None })]),
            one_line,
            // `}`: s dropped, out of scope (a state without it).
            row(10, &[("q", "own")], &[], vec![(None, Fact::Drop { path: "s".into(), how: "drops", at_reassign: false, early_exit: None, also_on_exits: Vec::new() })]),
        ])
    }

    fn def(index: usize) -> DefId {
        DefId { krate: rustc_hir::def_id::LOCAL_CRATE, index: rustc_hir::def_id::DefIndex::from_usize(index) }
    }

    fn start(index: usize) -> FunctionStart { FunctionStart { body: def(index), line: 1 } }

    #[test]
    fn a_drop_on_one_arm_does_not_initialize_the_incoming_column() {
        let local = col("s").local;
        let mut boundary = row(4, &[], &[], vec![(Some(0), Fact::Drop {
            path: "s".into(), how: "drops", at_reassign: false, early_exit: None, also_on_exits: Vec::new(),
        })]);
        boundary.facts[0].place_local = Some(local);
        let mut before = state(&[("s", "maybe")], &[]);
        before.cause.insert("s".into(), "unassigned");
        before.locals.insert("s".into(), Some(local));
        boundary.before = Some(before);
        let table = StateTable::from_facts(&CrateFacts {
            version: 2, bodies: vec![body("main", 1, &["s"], vec![boundary])], errors: Vec::new(),
        });
        assert_eq!(table.segment_cell(start(1), "s", 3).unwrap().init, Init::Maybe);
    }

    fn table() -> StateTable {
        let mut other = body("g", 1, &["s"], vec![row(2, &[("s", "moved")], &[], Vec::new())]);
        other.def_id = def(2);
        StateTable::from_facts(&CrateFacts { version: 2, bodies: vec![main_body(), other], errors: Vec::new() })
    }

    #[test]
    fn an_arm_row_exit_requires_the_complete_mir_path() {
        use rustc_hir::{HirId, ItemLocalId, OwnerId};
        use rustc_middle::mir::{BasicBlock, Location};

        let function = start(1);
        let branch = |local_id| HirId {
            owner: OwnerId { def_id: function.body.expect_local() },
            local_id: ItemLocalId::from_u32(local_id),
        };
        let outer = SourceArm { branch: branch(1), index: 0 };
        let sibling = SourceArm { branch: branch(1), index: 1 };
        let nested = |index| SourceArm { branch: branch(2), index };
        let moved = cells_of(&state(&[("s", "moved")], &[]));
        let mut table = table();
        let rows = &mut table.bodies.get_mut(&function.body).unwrap().rows;
        rows.insert(7, RowCells {
            snapshot: true,
            cells: moved.clone(),
            arm_paths: vec![vec![outer, nested(0)], vec![outer, nested(1)]],
            arms: (0..2).map(|i| {
                let source = nested(i);
                let edge = SwitchEdge { switch: Location::START, successor: BasicBlock::from_usize(i + 1) };
                (ArmInfo {
                    runs: true, runs_at_runtime: true, parent: None, edge, source: Some(source),
                    branch: Some(source.branch), has_exit: true, continuing: None,
                }, moved.clone())
            }).collect(),
            ..Default::default()
        });
        rows.insert(8, RowCells {
            snapshot: true,
            cells: cells_of(&state(&[("s", "maybe")], &[])),
            arm_paths: vec![vec![outer, nested(0)], vec![sibling]],
            ..Default::default()
        });
        // Both nested exits move s, but neither is on the outer else leg.
        assert!(table.arm_row_exit(function, 7, "s", &[sibling], None).is_none());
        // The same state on nested siblings still doesn't turn them into
        // an exit on the parent leg. Its own join supplies that boundary.
        assert!(table.arm_row_exit(function, 7, "s", &[outer], None).is_none());
        assert!(table.arm_row_exit(function, 8, "s", &[sibling], None).is_none());
        assert!(table.arm_row_exit(function, 8, "s", &[sibling, nested(0)], None).is_none());
    }

    #[test]
    fn a_nested_place_contains_its_fields_and_excludes_siblings() {
        let mut main = body("main", 1, &["p", "p.inner", "p.inner.a", "p.other"], Vec::new());
        main.columns[1].parent = Some("p".into());
        main.columns[2].parent = Some("p.inner".into());
        main.columns[3].parent = Some("p".into());
        let table = StateTable::from_facts(&CrateFacts { version: 2, bodies: vec![main], errors: Vec::new() });
        assert!(table.is_within(start(1), "p.inner.a", "p.inner"));
        assert!(table.is_within(start(1), "p.inner.a", "p"));
        assert!(!table.is_within(start(1), "p.other", "p.inner"));
    }

    #[test]
    fn a_row_with_state_reads_its_own() {
        let c = table().cell(start(1), "s", 3, 0).unwrap();
        assert_eq!((c.init, c.lent.len(), c.from_row), (Init::Own, 1, 3));
        assert_eq!(c.why, vec![Why::Lent { loan: 0 }]);
    }

    #[test]
    fn a_row_without_state_carries_the_row_above() {
        let c = table().cell(start(1), "s", 4, 0).unwrap();
        assert_eq!((c.init, c.from_row, c.lent.len()), (Init::Own, 3, 1));
        assert!(c.why.is_empty(), "the carried row's events are not this row's");
    }

    #[test]
    fn the_floor_bounds_the_carry_and_an_inverted_floor_is_none() {
        assert_eq!(table().cell(start(1), "s", 4, 4), None);
        assert_eq!(table().cell(start(1), "s", 4, 5), None);
    }

    #[test]
    fn a_dropped_column_is_not_revived() {
        // Row 10 has a state without s: s is out of scope, not row 8's.
        assert_eq!(table().cell(start(1), "s", 10, 0), None);
        assert_eq!(table().cell(start(1), "s", 11, 0), None);
    }

    #[test]
    fn arms_have_their_own_state_and_events() {
        let t = table();
        assert_eq!(t.arms(start(1), 8).len(), 2);
        let a0 = t.cell_in_arm(start(1), "s", 8, 0).unwrap();
        let a1 = t.cell_in_arm(start(1), "s", 8, 1).unwrap();
        assert_eq!((a0.init, a1.init), (Init::Moved, Init::Own));
        assert_eq!(a0.why, vec![Why::Moved { to: "f()".into() }]);
        assert!(a1.why.is_empty(), "the other arm's move is not this arm's");
        let row = t.cell(start(1), "s", 8, 0).unwrap();
        assert_eq!((row.init, row.cause), (Init::Maybe, Some("moved")));
    }

    #[test]
    fn a_field_move_explains_the_struct() {
        let c = table().cell(start(1), "p", 6, 0).unwrap();
        assert_eq!(c.init, Init::Partly);
        assert_eq!(c.why, vec![Why::FieldMoved { field: "p.a".into(), to: "x".into() }]);
    }

    #[test]
    fn loan_ends_keep_their_edge() {
        let c = table().cell(start(1), "s", 5, 0).unwrap();
        assert_eq!(c.why, vec![Why::LoanEnded { loan: 0, cause: "no further use".into(), to_line: 6, to_col: 5 }]);
    }

    #[test]
    fn two_fns_on_one_line_keep_their_own_columns() {
        let t = table();
        assert_eq!(t.cell(start(2), "s", 2, 0).map(|c| c.init), Some(Init::Moved));
        assert_eq!(t.cell(start(1), "s", 2, 0).map(|c| c.init), Some(Init::Own));
        assert!(t.has_fn(start(1)) && t.has_fn(start(2)));
    }

    #[test]
    fn outside_the_body_or_unknown() {
        let t = table();
        assert_eq!(t.cell(start(1), "s", 12, 0), None);
        assert_eq!(t.cell(start(1), "t", 3, 0), None);
        assert_eq!(t.cell(start(3), "s", 3, 0), None);
    }

    #[test]
    fn incoming_leg_state_survives_a_call_and_later_join() {
        use rustc_middle::ty::TyCtxt;

        struct Check;
        impl rustc_driver::Callbacks for Check {
            fn config(&mut self, config: &mut rustc_interface::Config) {
                config.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
            }

            fn after_analysis<'tcx>(
                &mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>,
            ) -> rustc_driver::Compilation {
                let facts = crate::facts::collect_crate(tcx, &|_| true);
                assert!(facts.errors.is_empty(), "{:?}", facts.errors);
                let body = facts.bodies.iter().find(|body| body.func == "conditional_drop").unwrap();
                let local = body.bindings.columns["item"][0];
                let column = RowPlanColumn { name: "item", local: Some(local), locals: None, synthetic: None };
                let table = body_table(body);
                let init = |cell: ObservedCell<'_>| cell.cell.unwrap().init;
                let branch = body.joins.iter().find(|(_, join)| {
                    join.incoming.iter().any(|edge| edge.state.get("item") == Some(&"moved"))
                        && join.incoming.iter().any(|edge| edge.state.get("item") == Some(&"own"))
                }).map(|(&branch, _)| branch).expect("the match on moves");
                let drop_input = body.scope_ends.normal_inputs().find_map(|(slot, name, _, point)|
                    (slot == local && name == "item").then_some(point)).expect("conditional drop of item");
                assert_eq!(init(table.point(drop_input, column).unwrap()), Init::Maybe);
                for (index, expected) in [(0, Init::Moved), (1, Init::Own)] {
                    let leg = [SourceArm { branch, index }];
                    assert_eq!(init(table.point_on_leg(drop_input, column, &leg).unwrap()), expected);
                }
                rustc_driver::Compilation::Stop
            }
        }

        let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/incoming_leg_through_later_join_1966.rs");
        let args = ["rustc", fixture, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
            "--edition=2024", "--crate-type=lib", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
        rustc_driver::run_compiler(&args, &mut Check);
    }
}
