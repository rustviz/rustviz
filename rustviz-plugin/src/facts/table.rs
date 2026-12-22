//! The state table (RustViz 3, P1): what the renderer will read for each
//! column's state on each row, instead of replaying events.
//!
//! Built from the fact layer's [`CrateFacts`] in the plugin (no JSON round
//! trip). A RAP belongs to its compiler body. Its presentation column can
//! represent a different local at each boundary. A row with no state of its own takes the nearest
//! row above it on the same path (design Q3): the caller bounds the search
//! by the first row of the leg it draws, since rows above a leg's start
//! may belong to another arm.

use crate::facts::availability::EmptyCause;
use super::{SharedReferenceJoin, SourceArm, SwitchEdge};
use super::legs::{LegMap};
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{Local, Location};
use rustc_data_structures::fx::FxIndexMap;
use super::schema::{ColumnKind, DropHow, FactBorrowKind, LentKind, LoanSource, SegmentPoint, ReferenceType, ReferenceTarget, DropRoute, LoanInfo, BodyFacts, CrateFacts, Extraction, Fact, HolderType, JoinChange, Lent, PartialDrop, Parts, State, SyntheticCell, SyntheticCells, PlaceId};
pub use super::schema::MixedInit;
use std::collections::{BTreeMap, BTreeSet};

/// A function declaration as drawn in the source panel. Two declarations
/// can start on the same line. Only the compiler body selects semantic facts.
#[derive(Debug, Clone, Copy)]
pub struct FunctionStart {
    pub body: DefId,
    pub line: usize,
}

pub use super::availability::Init;
use super::availability::Availability;

/// Why a cell differs from the row above (the row's own events about the
/// column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Moved out, to a variable, `f()`, `<return>`.
    Moved { to: String },
    /// A field of it (any depth) moved out (`let x = p.a;` for `p`).
    FieldMoved { place: PlaceId, field: String, to: String },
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
    Dropped { local: Option<rustc_middle::mir::Local>, how: DropHow, early_exit: Option<usize>, at_reassign: bool, route: DropRoute, flag: bool, whole_flag: bool },
}

/// One column on one row (or one arm of a row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub(crate) place: PlaceId,
    pub(crate) name: String,
    pub(crate) local: Option<rustc_middle::mir::Local>,
    pub init: Init,
    /// The loans in scope that restrict it here.
    pub lent: Vec<Lent>,
    pub(crate) reference_type: Option<ReferenceType>,
    pub(crate) reference_moved_with: Option<String>,
    pub(crate) replaced_references: BTreeSet<usize>,
    pub(crate) maybe_replaced_references: BTreeSet<usize>,
    pub(crate) reference_carriers: BTreeMap<usize, BTreeSet<PlaceId>>,
    /// Which fields are moved out, for `Partly` (and an `Own` struct some
    /// of whose fields may have been moved).
    pub parts: Option<Parts>,
    /// True on some paths only: the state is `Maybe`, or a field may have
    /// been moved.
    pub may: bool,
    /// At least one path can skip issuing the active borrow.
    pub may_lend: bool,
    /// The shared loans were issued but have ended on some paths.
    pub lend_ended: bool,
    /// A part of it with no name (an enum payload) was moved out on some
    /// paths only (`State.unnamed_maybe`).
    pub unnamed_maybe: bool,
    /// Lenders tracked through this column's own value.
    pub borrowed_from: BTreeSet<usize>,
    pub(crate) occupancy: super::semantics::Occupancy,
    pub(crate) value_type: Option<super::semantics::ValueType>,
    /// Lenders tracked through each current holder, on this same boundary.
    pub holder_sources: BTreeMap<PlaceId, BTreeSet<usize>>,
    /// For `Maybe`: "moved", "unassigned" or "imaginary".
    pub cause: Option<EmptyCause>,
    pub mixed_init: Option<MixedInit>,
    /// The loans its value keeps borrowed here, as the borrow checker
    /// counts them (by loan id; `State.holds`): none for a reference no
    /// later row uses, a moved-out or unassigned variable, or a field
    /// column (only variable columns have them).
    pub holds: Vec<usize>,
    pub(crate) caller_reborrow: bool,
    /// The slot's reference is still in use (`liveness.rs`).
    live_reference: super::liveness::Live,
    /// txfix18 C090: MIR reads the slot later (`State::read_references`).
    read_reference: bool,
    pub holder_type: Option<HolderType>,
    pub manually_taken: Option<Extraction>,
    pub option_holds: Vec<usize>,
    pub always_assigned: bool,
    /// agg5 (#995): `State::assigned_on_running_paths`.
    pub assigned_on_running_paths: bool,
    /// Moved on every path that runs, yet borrow checking sees "maybe".
    pub borrowck_maybe: bool,
    pub partial_without_drop: bool,
    /// geo11: `State::enum_payload_part`.
    pub enum_payload_part: bool,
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

    pub(crate) fn reference_live(&self) -> Option<bool> {
        // `live_reference` is set where a boundary state is built. A cell
        // copied from another snapshot keeps the loans it carries as the
        // minimum evidence of use.
        self.reference_type.map(|_| self.live_reference.0 || !self.holds.is_empty() || self.caller_reborrow)
    }

    /// Whether the slot's reference is used later (`liveness.rs`), without
    /// `reference_live`'s other evidence (the loans it still holds, a
    /// caller's reborrow).
    pub(crate) fn reference_used_later(&self) -> Option<bool> {
        self.reference_type.map(|_| self.live_reference.0)
    }

    /// txfix18 C090: whether MIR reads the slot itself later, as opposed to
    /// [`Self::reference_used_later`], which also counts a reborrow made
    /// through it or a loan it keeps.
    pub(crate) fn reference_read_later(&self) -> Option<bool> {
        self.reference_type.map(|_| self.read_reference)
    }
}

pub(crate) type RowCell<'a> = Result<&'a Cell, &'a SyntheticCell>;

/// A complete observation at one drawing boundary. Related places must
/// be read from this view even if another view also contains the column.
#[derive(Clone, Copy)]
enum RowSnapshot<'a> {
    Places(Option<&'a Cells>, Option<&'a SyntheticCells>),
    Join(Option<&'a BTreeMap<PlaceId, JoinCell>>, Option<&'a SyntheticCells>),
}

impl<'a> RowSnapshot<'a> {
    fn named(self, place: &PlaceId) -> Option<&'a Cell> {
        match self {
            Self::Places(cells, _) => cells?.get(place),
            Self::Join(cells, _) => Some(&cells?.get(place)?.cell),
        }
    }

    fn select(self, column: RowPlanColumn<'_>) -> Option<ObservedCell<'a>> {
        let synthetic = match self {
            Self::Places(_, cells) | Self::Join(_, cells) => cells,
        };
        let cell = if let Some(place) = column.synthetic {
            Err(synthetic?.get(place)?)
        } else {
            let mut cells = column.places.iter().filter_map(|place| self.named(place));
            let cell = cells.next()?;
            if cells.next().is_some() { return None; }
            Ok(cell)
        };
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

    pub(crate) fn related(self, place: &PlaceId) -> Option<&'a Cell> {
        self.snapshot.named(place)
    }

    pub(crate) fn reference_live(self) -> Option<bool> {
        match self.cell {
            Ok(cell) => cell.reference_live(),
            Err(cell) => cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RowPlanColumn<'a> {
    /// Exact registered places. A boundary may select only one of them.
    pub places: &'a [PlaceId],
    pub synthetic: Option<&'a PlaceId>,
}

impl RowPlanColumn<'_> {
    pub(crate) fn local(self) -> Option<Local> {
        let first = self.places.first()?.local;
        self.places.iter().all(|p| p.local == first).then_some(first)
    }
}

#[derive(PartialEq, Eq)]
pub(crate) struct DrawKey<'a> {
    init: Init,
    parts: Option<&'a Parts>,
    absent: &'a [PlaceId],
    maybe_absent: &'a [PlaceId],
    lent: Vec<(usize, LentKind)>,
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
    /// The same shared reference value is present at entry and at the join.
    pub shared_ref_unchanged: Option<SharedReferenceJoin>,
    /// All executable predecessors have the same initialization state.
    /// A checked-only join or a missing input supplies no runtime proof.
    pub runtime_init: Option<Init>,
    /// Whether a move on an arm that cannot reach this join returns.
    pub leaving_moves: Vec<bool>,
    pub has_leaving_paths: bool,
}

type Cells = BTreeMap<PlaceId, Cell>;
type LegStates = Vec<(Vec<SourceArm>, (Cells, SyntheticCells))>;
type EdgeStates = Vec<(Vec<SourceArm>, Vec<SourceArm>, Cells, SyntheticCells)>;

/// An arm of a one-line branch on a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmInfo {
    edge: SwitchEdge,
}

#[derive(Debug, Default)]
struct RowCells {
    /// The row has a state of its own (MIR code runs on it on a way that
    /// goes on): a column missing from it is out of scope there.
    snapshot: bool,
    arm_paths: Vec<Vec<SourceArm>>,
    before_arm_paths: Vec<Vec<SourceArm>>,
    leg_entries: LegStates,
    leg_exits: LegStates,
    continuations: BTreeMap<usize, EdgeStates>,
    cells: Cells,
    before: Option<Cells>,
    synthetic_before: SyntheticCells,
    before_scope_end: BTreeMap<PlaceId, Cells>,
    #[cfg(test)]
    completed_bindings: Cells,
    block_end: bool,
    #[cfg(test)]
    completed_let: bool,
    jumps: bool,
    /// The row's events by column, each with the arm it happens in.
    why: BTreeMap<PlaceId, Vec<(Option<usize>, Why)>>,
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
}

#[derive(Debug)]
struct BodyTable {
    closure_captures: BTreeMap<PlaceId, usize>,
    closure_capture_list: BTreeMap<PlaceId, Vec<(String, &'static str)>>,
    first_line: usize,
    last_line: usize,
    function_body_start: Option<(usize, usize)>,
    rows: BTreeMap<usize, RowCells>,
    segment_points: BTreeMap<SegmentPoint, Cells>,
    synthetic_points: BTreeMap<SegmentPoint, SyntheticCells>,
    row_plan_points: BTreeMap<SegmentPoint, (Cells, SyntheticCells)>,
    legs: LegMap<(Cells, SyntheticCells)>,
    cleanup_rows: BTreeMap<usize, Vec<(CleanupColumn, SegmentPoint)>>,
    #[cfg(test)]
    synthetic_cleanup: BTreeMap<(Location, PlaceId), BTreeMap<SegmentPoint, SyntheticCleanupLeg>>,
    synthetic_joins: FxIndexMap<rustc_hir::HirId, SyntheticJoin>,
    branch_entries: FxIndexMap<rustc_hir::HirId, Cells>,
    synthetic_branch_entries: FxIndexMap<rustc_hir::HirId, SyntheticCells>,
    arm_boundaries: FxIndexMap<rustc_hir::HirId, BTreeMap<usize, ArmBoundaryCells>>,
    loops: FxIndexMap<rustc_hir::HirId, LoopCells>,
    /// Column names, in the facts' order.
    columns: BTreeMap<PlaceId, (String, usize)>,
    parents: BTreeMap<PlaceId, PlaceId>,
    moved_places: BTreeMap<rustc_middle::mir::Local, BTreeSet<PlaceId>>,
    array_lengths: BTreeMap<PlaceId, usize>,
    column_types: BTreeMap<PlaceId, super::semantics::ValueType>,
    boxes: BTreeSet<PlaceId>,
    /// K10: the boxes that own a heap allocation (`ColumnInfo::box_allocates`).
    box_allocations: BTreeSet<PlaceId>,
    /// K3/K10: `BodyFacts::constant_ref_holders`.
    constant_ref_holders: BTreeSet<PlaceId>,
    uniform_option_refs: BTreeMap<PlaceId, bool>,
    /// Each loan's borrowed place (`s`, `p.a`, `*b`, `v[_]`).
    loans: BTreeMap<usize, LoanInfo>,
    iterator_restrictions: BTreeSet<(Local, usize)>,
    collection_handoffs: BTreeMap<(Local, usize), Vec<(Location, Location)>>,
    drop_holders: BTreeMap<usize, BTreeSet<PlaceId>>,
    /// Columns with fields this body can't name (no columns of their own).
    hidden_fields: BTreeSet<PlaceId>,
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
    Named(PlaceId),
    Synthetic(PlaceId),
}

impl CleanupColumn {
    fn selects(&self, column: RowPlanColumn<'_>) -> bool {
        match (self, column.synthetic) {
            (Self::Named(place), None) => column.places.contains(place),
            (Self::Synthetic(root), Some(place)) => root.local == place.local && place.projection.starts_with(&root.projection),
            _ => false,
        }
    }

    fn accepts(&self, cell: RowCell<'_>) -> bool {
        match (self, cell) {
            (Self::Named(place), Ok(cell)) => cell.local == Some(place.local),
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
                    && a.may_lend == b.may_lend && a.lend_ended == b.lend_ended && a.borrowed_from == b.borrowed_from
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
    row_entry: Option<(usize, Cells, SyntheticCells)>,
    join_from_row: Option<usize>,
    entry: Option<Cells>,
    join: Option<Cells>,
    #[cfg(test)]
    join_runs: bool,
    synthetic_entry: Option<SyntheticCells>,
    synthetic_join: Option<SyntheticCells>,
    /// lv3: `ArmBoundaries::real_entry`, `real_entry_own`.
    real_entry: Option<Cells>,
    real_entry_own: BTreeSet<usize>,
    synthetic_real_entry: Option<SyntheticCells>,
}

#[derive(Debug)]
struct LoopCells {
    exhaustion_releases: Vec<super::IteratorRelease>,
    released_inside: BTreeSet<usize>,
    /// The cells on each running `Exhaustion` edge of the loop (a
    /// `for` loop's `None` edge, where its iterator runs out; a `while`
    /// condition's false edge), as MIR's switch takes it.
    exhaustion: Vec<(Cells, SyntheticCells)>,
    /// The cells on the loop's running back edges, merged
    /// (`LoopState::next_iteration`): what a pass brings round to the head.
    /// `None` where no back edge runs.
    next_iteration: Option<(Cells, SyntheticCells)>,
    /// The variables every drawn pass gives away (`LoopChange::given_up`),
    /// even where it then gives them a new value.
    given_up: BTreeSet<String>,
}

#[derive(Debug)]
struct SyntheticJoin {
    #[cfg(test)]
    entry: SyntheticCells,
    joined: SyntheticCells,
    #[cfg(test)]
    executable: Vec<SyntheticCells>,
}

#[cfg(test)]
#[derive(Debug)]
pub(crate) struct SyntheticCleanupLeg {
    pub before: SyntheticCell,
    pub after: SyntheticCell,
    pub remainder: super::schema::TempRemainder,
}

type ScopePartials = BTreeMap<(Option<(rustc_span::BytePos, rustc_span::BytePos)>, PlaceId), Option<PartialDrop>>;
#[derive(Debug, Default)]
struct DropWording {
    scope_partials: BTreeMap<usize, ScopePartials>,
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
            for (site, place, partial) in &row.partial_drops {
                let parts = wording.scope_partials.entry(row.line).or_default();
                record(parts, (site.map(|s| (s.lo(), s.hi())), place.clone()), partial.clone());
            }
        }
        wording
    }
}

#[derive(Debug)]
struct BodyJoins {
    joins: FxIndexMap<rustc_hir::HirId, BTreeMap<PlaceId, JoinCell>>,
    continuations: FxIndexMap<rustc_hir::HirId, usize>,
}

/// The state table of a crate: per fn body, per row (and arm), per
/// column. Rows are source lines: a renderer that hides or inserts lines
/// maps its visual rows back (`VisualizationData::row_lines`) before it
/// asks.
#[derive(Debug, Default)]
pub struct StateTable {
    /// Unreachable bindings per `(body, local)`: whether non-executing storage
    /// is still present in borrowck MIR (`ScopeEnds::unreachable`).
    pub unreachable_bindings: FxIndexMap<DefId, BTreeMap<Local, bool>>,
    bodies: FxIndexMap<DefId, BodyTable>,
    drop_wording: FxIndexMap<DefId, DropWording>,
    joins: FxIndexMap<DefId, BodyJoins>,
}

impl StateTable {
    pub fn from_facts(facts: &CrateFacts) -> StateTable {
        // (clos1: closures' too, which are drawn inline.)
        let bodies = facts.bodies.iter()
            .map(|b| (b.def_id, body_table(b))).collect();
        let drop_wording = facts.bodies.iter()
            .map(|b| (b.def_id, DropWording::from_body(b))).collect();
        let joins = facts.bodies.iter().filter(|b| !b.joins.is_empty())
            .map(|b| (b.def_id, body_joins(b))).collect();
        let unreachable_bindings = facts.bodies.iter()
            .filter(|b| !b.scope_ends.unreachable.is_empty())
            .map(|b| (b.def_id, b.scope_ends.unreachable.clone()))
            .collect();
        StateTable { bodies, drop_wording, joins, unreachable_bindings, ..Default::default() }
    }

    /// The state of `column` of the MIR body `function` after `row`,
    /// carried from the nearest row at or above it that has a state of
    /// its own, but not above `floor` (the first row of the leg being
    /// drawn; `0` for no bound). None where the column is out of scope
    /// (the nearest state doesn't have it) or nothing is known.
    pub fn cell(&self, function: FunctionStart, column: &PlaceId, row: usize, floor: usize) -> Option<Cell> {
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

    #[cfg(test)]
    /// `cell` on one arm of a row with several (`arms`): its own state and
    /// events.
    pub fn cell_in_arm(&self, function: FunctionStart, column: &PlaceId, row: usize, arm: usize) -> Option<Cell> {
        self.cell_on(function, column, row, row, Some(arm))
    }

    fn cell_on(&self, function: FunctionStart, column: &PlaceId, row: usize, floor: usize, arm: Option<usize>) -> Option<Cell> {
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

    pub(crate) fn row_plan_cell(
        &self, function: FunctionStart, column: RowPlanColumn<'_>, point: SegmentPoint,
    ) -> Option<ObservedCell<'_>> {
        self.bodies.get(&function.body)?.point(point, column)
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
                    .then(|| agree_cells(column.places.iter().filter_map(|place| row.before_scope_end.get(place))
                        .map(|cells| RowSnapshot::Places(Some(cells), None).select(column))))
                    .flatten();
                let input = cleanup.or(scope_entry).or(entry);
                (line, entry, input, output, join_only)
            })
        })
    }

    #[cfg(test)]
    pub(crate) fn arm_row_exit(
        &self, function: FunctionStart, row: usize, column: &PlaceId, leg: &[SourceArm],
        place: Option<&PlaceId>,
    ) -> Option<Result<&Cell, &SyntheticCell>> {
        let row = self.bodies.get(&function.body)?.rows.get(&row)?;
        let column = RowPlanColumn { places: std::slice::from_ref(column), synthetic: place };
        Some(row.leg_snapshot(leg, true)?.select(column)?.cell)
    }

    #[cfg(test)]
    pub(crate) fn synthetic_point_cell(&self, function: FunctionStart, place: &PlaceId,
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

    /// lv3: the place's cell on the real edge into `arm`'s own first block
    /// (`ArmBoundaries::real_entry`), what the arm's entry slant draws.
    pub(crate) fn row_plan_arm_real(&self, function: FunctionStart, column: RowPlanColumn<'_>,
        arm: SourceArm,
    ) -> Option<ObservedCell<'_>> {
        let body = self.bodies.get(&function.body)?;
        let bounds = body.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
        RowSnapshot::Places(bounds.real_entry.as_ref(), bounds.synthetic_real_entry.as_ref()).select(column)
    }

    /// lv3: the loans `arm`'s own code issues (`ArmBoundaries::real_entry_own`).
    pub(crate) fn arm_own_loans(&self, function: FunctionStart, arm: SourceArm) -> Option<&BTreeSet<usize>> {
        Some(&self.bodies.get(&function.body)?.arm_boundaries.get(&arm.branch)?.get(&arm.index)?.real_entry_own)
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
    pub(crate) fn synthetic_cleanup_inputs(&self, function: FunctionStart, place: &PlaceId,
        drop: Location,
    ) -> Option<&BTreeMap<SegmentPoint, SyntheticCleanupLeg>> {
        self.bodies.get(&function.body)?.synthetic_cleanup.get(&(drop, place.clone()))
    }

    /// Every executable input either made this value or left its slot
    /// untouched. A checked-only path does not count as a runtime choice.
    #[cfg(test)]
    pub(crate) fn synthetic_join_maybe_assigned(&self, body: DefId, branch: rustc_hir::HirId,
        place: &PlaceId,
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

    pub(crate) fn reference_target(&self, function: FunctionStart, cell: &Cell, loan: usize) -> Option<ReferenceTarget> {
        self.loan(function, loan)?.reference_targets.get(&cell.place).copied()
    }

    #[cfg(test)]
    /// The state between source rows. Read the incoming edges of the
    /// next MIR row, including all predecessors at a join. Empty source
    /// rows between those edges carry the same state.
    pub fn segment_cell(&self, function: FunctionStart, column: &PlaceId, row: usize) -> Option<Cell> {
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
                        own.assigned_on_running_paths = n.assigned_on_running_paths;
                        own.borrowck_maybe = n.borrowck_maybe;
                        own.partial_without_drop = n.partial_without_drop;
                        own.enum_payload_part = n.enum_payload_part;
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
            arm.is_none() && matches!(why, Why::Dropped { local, how: DropHow::Drops, early_exit: None, at_reassign: false, .. }
                if *local == cell.local)));
        if let Some(here) = self.cell(function, column, row, row).filter(|here| !jumps && here.local == cell.local) {
            // Paths on which a block-local was never in scope can meet at
            // its StorageDead. Inside its scope the binding has its own state.
            if (definitely_dropped && here.init == Init::Own) || here.why.iter().any(|w| matches!(w, Why::Assigned { .. }))
                || (cell.cause == Some(EmptyCause::Unassigned) && !boundary.cells.contains_key(column)) {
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
            cell.read_reference = here.read_reference;
            cell.may_lend = here.may_lend;
            cell.lend_ended = here.lend_ended;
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

    pub fn closure_captures(&self, function: FunctionStart, places: &[PlaceId]) -> Option<usize> {
        let body = self.bodies.get(&function.body)?;
        let mut counts = places.iter().map(|p| body.closure_captures.get(p).copied());
        let first = counts.next()??;
        counts.all(|n| n == Some(first)).then_some(first)
    }

    pub(crate) fn closure_capture_list(&self, function: FunctionStart, places: &[PlaceId]) -> &[(String, &'static str)] {
        let Some(body) = self.bodies.get(&function.body) else { return &[] };
        let mut lists = places.iter().map(|p| body.closure_capture_list.get(p));
        let Some(Some(first)) = lists.next() else { return &[] };
        if lists.all(|list| list == Some(first)) { first } else { &[] }
    }

    pub(crate) fn join_cell(&self, body: DefId, id: rustc_hir::HirId, places: &[PlaceId]) -> Option<&JoinCell> {
        let cells = self.joins.get(&body)?.joins.get(&id)?;
        let mut selected = places.iter().filter_map(|p| cells.get(p));
        let cell = selected.next()?;
        selected.next().is_none().then_some(cell)
    }

    pub(crate) fn join_row(&self, body: DefId, branch: rustc_hir::HirId) -> Option<usize> {
        self.joins.get(&body)?.continuations.get(&branch).copied()
    }

    pub(crate) fn join_field_cell(&self, function: FunctionStart, join: &JoinCell, column: &PlaceId) -> Option<&Cell> {
        let field = self.joins.get(&function.body)?.joins.get(&join.branch)?.get(column)?;
        (field.cell.local == join.cell.local).then_some(&field.cell)
    }

    pub fn incoming_cell(&self, function: FunctionStart, column: &PlaceId, row: usize) -> Option<&Cell> {
        self.bodies.get(&function.body)?.rows.get(&row)?.before.as_ref()?.get(column)
    }

    #[cfg(test)]
    pub(crate) fn executable_arm_join_cell(
        &self, function: FunctionStart, arm: SourceArm,
        column: &PlaceId,
    ) -> Option<&Cell> {
        let bounds = self.bodies.get(&function.body)?.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
        let cell = bounds.join.as_ref()?.get(column)?;
        (bounds.join_runs && cell.place == *column).then_some(cell)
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

    /// D13: whether the loop's exit at its head, its `None` edge
    /// (`LoopEdgeKind::Exhaustion`), can carry the place's value past the
    /// loop while every pass comes back round without one: some running
    /// `None` edge's cell has a value (or may have, `Maybe`), and the
    /// running back edges' cell has none (the body moved or dropped it on
    /// every way round). The path that leaves when the iterator runs out
    /// then holds what the pass drawn below the head no longer does: on
    /// the first test, before any pass ran, the value is still there.
    /// (Not a `break` in the body: that is no `Exhaustion` edge. Not a
    /// loop no back edge of which runs: nothing comes round.)
    /// G1 B: so too where every drawn pass gives the value away
    /// (`LoopChange::given_up`), even if it comes round with a new one: no
    /// drawn pass brings the value from the head to the loop's end.
    pub(crate) fn exhaustion_keeps_what_pass_ends(&self, function: FunctionStart, column: RowPlanColumn<'_>,
        loop_id: rustc_hir::HirId,
    ) -> bool {
        let Some(cells) = self.bodies.get(&function.body).and_then(|body| body.loops.get(&loop_id)) else { return false };
        let has_value = |(named, synthetic): &(Cells, SyntheticCells)| RowSnapshot::Places(Some(named), Some(synthetic)).select(column)
            .map(|observed| match observed.cell { Ok(cell) => cell.init.has_value(), Err(cell) => cell.init.has_value() });
        let given_up = || crate::text_oracle::v2::enabled() && cells.exhaustion.iter().any(|(named, synthetic)|
            RowSnapshot::Places(Some(named), Some(synthetic)).select(column)
                .is_some_and(|observed| observed.cell.is_ok_and(|cell| cells.given_up.contains(&cell.name))));
        (cells.next_iteration.as_ref().and_then(has_value) == Some(false) || given_up())
            && cells.exhaustion.iter().any(|edge| has_value(edge) == Some(true))
    }

    /// The `loop_long_loans` the iterator keeps until its loop ends on
    /// every path, the ones a lend may say so of ("… until the loop ends").
    /// (#2020: not one a path ends inside the loop on its way to a
    /// `break`: the lender can be used there before the loop ends.)
    pub(crate) fn loop_end_loans(&self, function: FunctionStart) -> BTreeSet<usize> {
        let inside: BTreeSet<usize> = self.bodies.get(&function.body)
            .map(|body| body.loops.values().flat_map(|cells| cells.released_inside.iter().copied()).collect()).unwrap_or_default();
        self.loop_long_loans(function).into_iter().filter(|loan| !inside.contains(loan)).collect()
    }

    /// A write that may be skipped and whose drop is conditional.
    /// All stores to this column on the row install the empty Option.
    pub fn assigned_none(&self, function: FunctionStart, column: &PlaceId, row: usize) -> bool {
        let Some(why) = self.bodies.get(&function.body).and_then(|body| body.rows.get(&row)).and_then(|r| r.why.get(column)) else { return false };
        let mut writes = why.iter().filter_map(|(_, w)| match w { Why::Assigned { none, .. } => Some(*none), _ => None });
        writes.next() == Some(true) && writes.all(|none| none)
    }

    pub fn partial_drop(&self, function: FunctionStart, places: &[PlaceId], row: usize, local: Local, site: Option<rustc_span::Span>) -> Option<&PartialDrop> {
        let parts = self.drop_wording.get(&function.body)?.scope_partials.get(&row)?;
        let mut selected = places.iter().filter(|p| p.local == local)
            .filter_map(|p| parts.get(&(site.map(|s| (s.lo(), s.hi())), p.clone())).and_then(Option::as_ref));
        let first = selected.next()?;
        selected.all(|other| other == first).then_some(first)
    }

    /// The next MIR boundary is the function's scope exit and actually
    /// drops the remainder of this place (drop elaboration).
    pub fn drops_rest_at_exit(&self, function: FunctionStart, column: &PlaceId, row: usize) -> bool {
        let Some(body) = self.bodies.get(&function.body) else { return false };
        let Some((&next, next_row)) = body.rows.range(row + 1..).next() else { return false };
        next == body.last_line && next_row.why.get(column).is_some_and(|events| events.iter().any(|(_, why)|
            matches!(why, Why::Dropped { how: DropHow::DropsRest, early_exit: None, at_reassign: false, .. })))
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
            info.is_constant() || depth < 8 && info.kind == FactBorrowKind::Shared && !info.made_through.is_empty()
                && info.made_through.iter().all(|&l| go(t, f, l, depth + 1))
        }
        go(self, function, loan, 0)
    }

    /// The incoming reference parameter's loan, keyed by its MIR local.
    /// Its signature boundary can precede the drawing model's first cell.
    pub(crate) fn incoming_reference_loan(&self, function: FunctionStart, local: rustc_middle::mir::Local) -> Option<&LoanInfo> {
        let mut loans = self.bodies.get(&function.body)?.loans.values()
            .filter(|loan| loan.source == LoanSource::Caller && loan.lender_local == Some(local));
        let loan = loans.next()?;
        loans.next().is_none().then_some(loan)
    }

    pub fn kept_through_drop(&self, function: FunctionStart, loan: usize, holder: &PlaceId) -> bool {
        self.bodies.get(&function.body).and_then(|b| b.drop_holders.get(&loan)).is_some_and(|places| places.contains(holder))
    }

    pub fn shared_drop_holder<'a>(&self, function: FunctionStart, cell: &'a Cell) -> Option<&'a super::schema::DropLoanHolder> {
        let [loan] = cell.lent.as_slice() else { return None };
        if loan.kind != LentKind::Shared || !self.loan(function, loan.loan).is_some_and(|loan| loan.whole.contains(&cell.place)) {
            return None;
        }
        loan.drop_holder.as_ref()
    }

    /// Whether the body moves `column`, a place it is in or a place in it
    /// out on some row (a `Move` fact): a column the table says moved (or
    /// maybe moved) with none is out of its scope there, not moved.
    pub fn has_move(&self, function: FunctionStart, column: &PlaceId, _cell: &Cell) -> bool {
        let Some(b) = self.bodies.get(&function.body) else { return false };
        b.moved_places.get(&column.local).is_some_and(|places| places.iter().any(|p| p.contains(column) || column.contains(p)))
    }

    #[cfg(test)]
    /// The arms of a one-line branch on `row` of the fn starting on
    /// `function` (the body that has `column`).
    pub fn arms(&self, function: FunctionStart, row: usize) -> Vec<ArmInfo> {
        self.bodies.get(&function.body)
            .and_then(|b| b.rows.get(&row))
            .map_or(Vec::new(), |r| r.arms.iter().map(|(a, _)| a.clone()).collect())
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

    /// Direct displayed children, selected by compiler projection prefixes.
    pub fn fields_of(&self, function: FunctionStart, column: &PlaceId) -> Vec<PlaceId> {
        self.bodies.get(&function.body).map_or_else(Vec::new, |b| {
            let mut fields: Vec<_> = b.columns.iter().filter(|(p, _)| b.parents.get(*p) == Some(column)).collect();
            fields.sort_by_key(|(_, (_, order))| *order);
            fields.into_iter().map(|(p, _)| p.clone()).collect()
        })
    }

    pub fn column_name(&self, function: FunctionStart, place: &PlaceId) -> Option<&str> {
        self.bodies.get(&function.body)?.columns.get(place).map(|(name, _)| name.as_str())
    }

    pub fn descendants_of(&self, function: FunctionStart, place: &PlaceId) -> Vec<PlaceId> {
        self.bodies.get(&function.body).map_or_else(Vec::new, |body|
            body.columns.keys().filter(|p| *p != place && place.contains(p)).cloned().collect())
    }

    #[cfg(test)]
    pub fn is_within(&self, _function: FunctionStart, column: &PlaceId, ancestor: &PlaceId) -> bool {
        ancestor.contains(column)
    }

    pub fn is_box(&self, function: FunctionStart, places: &[PlaceId]) -> bool {
        self.bodies.get(&function.body).is_some_and(|b| !places.is_empty() && places.iter().all(|place| b.boxes.contains(place)))
    }

    /// K3/K10: a column whose value may refer to constant data, which no
    /// loan records (`BodyFacts::constant_ref_holders`).
    pub fn may_refer_to_constant(&self, function: FunctionStart, places: &[PlaceId]) -> bool {
        self.bodies.get(&function.body).is_none_or(|b| !places.is_empty() && places.iter().all(|place| b.constant_ref_holders.contains(place)))
    }

    /// K10: a Box column whose payload has a nonzero size, so it surely
    /// owns a heap allocation: no "if it has one" hedge.
    pub fn box_allocates(&self, function: FunctionStart, places: &[PlaceId]) -> bool {
        self.bodies.get(&function.body).is_some_and(|b| !places.is_empty() && places.iter().all(|place| b.box_allocations.contains(place)))
    }

    pub(crate) fn column_value_type(&self, function: FunctionStart, place: &PlaceId) -> Option<super::semantics::ValueType> {
        self.bodies.get(&function.body)?.column_types.get(place).copied()
    }

    pub(crate) fn place_value_type(&self, function: FunctionStart, places: &[PlaceId]) -> Option<super::semantics::ValueType> {
        let mut values = places.iter().map(|p| self.column_value_type(function, p));
        let first = values.next()??;
        values.all(|ty| ty == Some(first)).then_some(first)
    }

    /// The event's column can be absent from either side (a new binding,
    /// or one whose scope ends on the same row). Require agreement across
    /// available snapshots if both sides have a binding.
    pub fn option_ref_copy(&self, function: FunctionStart, column: &PlaceId, row: Option<usize>) -> Option<bool> {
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

    pub fn array_len(&self, function: FunctionStart, cell: &Cell) -> Option<usize> {
        self.bodies.get(&function.body)?.array_lengths.get(&cell.place).copied()
    }

    /// Whether `column`'s field columns are all of its fields (none is
    /// private to another module).
    pub fn fields_complete(&self, function: FunctionStart, column: &PlaceId) -> bool {
        self.bodies.get(&function.body).is_some_and(|b|
            !b.hidden_fields.iter().any(|p| p == column || (column.contains(p)
                && p.projection[column.projection.len()..].iter().all(|s| *s == super::schema::EndProjection::Deref))))
    }

    /// Whether nothing is left of a place because each of its fields was
    /// moved out: its field columns show their own ends.
    pub(crate) fn emptied_by_fields<'a>(&self, function: FunctionStart, place: &PlaceId, cell_for: &impl Fn(&PlaceId) -> Option<&'a Cell>) -> bool {
        let fields = self.fields_of(function, place);
        !fields.is_empty() && self.fields_complete(function, place) && fields.iter().all(|field|
            cell_for(field).is_some_and(|cell| cell.init == Init::Moved && self.has_move(function, field, cell))
                || self.emptied_by_fields(function, field, cell_for))
    }

    #[cfg(test)]
    /// Whether the table contains this MIR body.
    pub fn has_fn(&self, function: FunctionStart) -> bool {
        self.bodies.contains_key(&function.body)
    }
}

fn cells_of(st: &State) -> Cells {
    let mut cells = Cells::new();
    for (col, s) in &st.state {
        let init = *s;
        let Some(place) = st.places.get(col) else { continue };
        let lent = st.lent.get(col).cloned().unwrap_or_default();
        let parts = st.parts.get(col).cloned();
        let may = st.availability(col)==Some(Availability::Conditional) || parts.as_ref().is_some_and(|p| !p.maybe.is_empty());
        cells.insert(
            place.clone(),
            Cell {
                place: place.clone(), name: col.clone(),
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
                    Some((l.loan, st.reference_carriers.get(&l.loan)?.iter().filter_map(|name| st.places.get(name).cloned()).collect()))).collect(),
                parts,
                cause: st.cause.get(col).copied(),
                mixed_init: st.mixed_init.get(col).copied(),
                always_assigned: st.always_assigned.contains(col),
                assigned_on_running_paths: st.assigned_on_running_paths.contains(col),
                borrowck_maybe: st.borrowck_maybe.contains(col),
                partial_without_drop: st.partial_without_drop.contains(col),
                enum_payload_part: st.enum_payload_part.contains(col),
                reassigned: st.reassigned.get(col).copied(),
                unwind_before_write: st.unwind_before_write.contains(col),
                moved_in_arm: st.moved_in_arm.contains(col),
                may,
                may_lend: st.may_lend.contains(col),
                lend_ended: st.lend_ended.contains(col),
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
                    .filter_map(|h| Some((st.places.get(h)?.clone(), st.holder_sources.get(h)?.clone())))
                    .collect(),
                holds: st.holds.get(col).cloned().or_else(||
                    st.field_holds.get(col).map(|loans| loans.iter().copied().collect())
                ).unwrap_or_default(),
                caller_reborrow: st.locals.get(col).copied().flatten()
                    .is_some_and(|local| st.caller_reborrow.contains(&local)),
                live_reference: super::liveness::Live(st.live_references.contains(col)),
                read_reference: st.read_references.contains(col),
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
    let loan_cols: BTreeMap<usize, &BTreeSet<PlaceId>> = b.loans.iter().map(|l| (l.loan, &l.columns)).collect();
    let columns = b.columns.iter().enumerate().map(|(order, c)| (c.place.clone(), (c.name.clone(), order))).collect();
    let mut moved_places = BTreeMap::<_, BTreeSet<_>>::new();
    let mut rows = BTreeMap::new();
    let leg_cells = |states: &[(Vec<SourceArm>, State)]| {
        states.iter().map(|(path, state)| (path.clone(), (cells_of(state), state.synthetic.clone()))).collect()
    };
    for r in &b.rows {
        let mut rc = RowCells { snapshot: !r.after.state.is_empty() || !r.after.locals.is_empty(), arm_paths: r.arm_paths.clone(), before_arm_paths: r.before_arm_paths.clone(), cells: cells_of(&r.after), before: r.before.as_ref().map(cells_of), block_end: r.block_end, jumps: r.jumps, ..Default::default() };
        #[cfg(test)]
        {
            rc.completed_bindings = r.completed_bindings.iter().flat_map(cells_of).collect();
            rc.completed_let = r.completed_let;
        }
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
            .filter_map(|(column, state)| Some((state.places.get(column)?.clone(), cells_of(state)))).collect();
        rc.synthetic = r.after.synthetic.clone();
        for a in &r.arms {
            rc.arms.push((ArmInfo { edge: a.edge }, cells_of(&a.after)));
        }
        for ev in &r.facts {
            let arm = ev.arm;
            let mut add = |col: &PlaceId, w: Why| rc.why.entry(col.clone()).or_default().push((arm, w));
            match &ev.fact {
                Fact::Move { path, to, .. } => {
                    if let Some(place) = &ev.place { moved_places.entry(place.local).or_default().insert(place.clone()); }
                    if let Some(place) = &ev.place { add(place, Why::Moved { to: to.clone() }); }
                    for c in ev.place.iter().flat_map(|place| b.columns.iter().filter(move |c| c.place != *place && c.place.contains(place)).map(|c| &c.place)) {
                        add(&c, Why::FieldMoved { place: ev.place.clone().unwrap(), field: path.clone(), to: to.clone() });
                    }
                }
                Fact::Init { reassign, maybe_had, from, .. } => if let Some(place) = &ev.place { add(place, Why::Assigned { reassign: *reassign, maybe_had: *maybe_had, none: from == "Option::None" }); },
                Fact::Drop { path, how, early_exit, at_reassign, .. } if ev.drop_route != DropRoute::Unwind => if let Some(place) = &ev.place { add(place, Why::Dropped {
                    local: ev.changed_local(), how: *how, early_exit: *early_exit, at_reassign: *at_reassign, route: ev.drop_route, flag: b.drop_flags.contains(&ev.location) || b.drop_part_flags.contains(&(ev.location, path.clone())),
                    whole_flag: b.drop_flags.contains(&ev.location),
                }); },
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
    let array_lengths = b.columns.iter().filter_map(|c| Some((c.place.clone(), c.array_len?))).collect();
    let column_types = b.columns.iter().map(|c| (c.place.clone(), c.value_type)).collect();
    let boxes = b.columns.iter().filter(|c| c.is_box).map(|c| c.place.clone()).collect();
    let box_allocations = b.columns.iter().filter(|c| c.box_allocates).map(|c| c.place.clone()).collect();
    let loans = b.loans.iter().map(|l| (l.loan, l.clone())).collect();
    let hidden_fields = b.columns.iter().filter(|c| c.hidden_fields).map(|c| c.place.clone()).collect();
    let parents = b.columns.iter().filter(|c| c.kind == ColumnKind::Field).filter_map(|c| {
        let parent = b.columns.iter().filter(|p| p.kind != ColumnKind::BoxPayload && p.place != c.place && p.place.contains(&c.place))
            .max_by_key(|p| p.place.projection.len())?;
        Some((c.place.clone(), parent.place.clone()))
    }).collect();
    let branch_entries = b.branch_entries.iter().map(|(&branch, state)| (branch, cells_of(state))).collect();
    let synthetic_branch_entries = b.branch_entries.iter().map(|(&branch, state)|
        (branch, state.synthetic.clone())).collect();
    let arm_boundaries = b.arm_boundaries.iter().map(|(&branch, arms)| {
        (branch, arms.iter().map(|(&index, bounds)| (index, ArmBoundaryCells {
            row_entry: bounds.row_entry.as_ref().map(|(row, state)| (*row, cells_of(state), state.synthetic.clone())),
            join_from_row: bounds.join_from_row,
            entry: bounds.entry.as_ref().map(cells_of),
            join: bounds.join.as_ref().map(cells_of),
            #[cfg(test)]
            join_runs: bounds.join_runs,
            synthetic_entry: bounds.entry.as_ref().map(|state| state.synthetic.clone()),
            synthetic_join: bounds.join.as_ref().map(|state| state.synthetic.clone()),
            real_entry: bounds.real_entry.as_ref().map(cells_of),
            real_entry_own: bounds.real_entry_own.clone(),
            synthetic_real_entry: bounds.real_entry.as_ref().map(|state| state.synthetic.clone()),
        })).collect())
    }).collect();
    let loops = b.loops.iter().map(|(&target, state)|
        (target, LoopCells { exhaustion_releases: state.exhaustion_releases.clone(), released_inside: state.released_inside.clone(),
            exhaustion: state.edges.iter().filter(|e| e.runs && e.kind == super::LoopEdgeKind::Exhaustion)
                .map(|e| (cells_of(&e.state), e.state.synthetic.clone())).collect(),
            next_iteration: state.next_iteration.as_ref().map(|st| (cells_of(st), st.synthetic.clone())),
            given_up: state.changes.iter().filter(|(_, change)| change.given_up).map(|(name, _)| name.clone()).collect() })).collect();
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
    for (place, row, point) in b.scope_ends.normal_inputs() {
        if b.columns.iter().any(|column| column.place == *place) {
            cleanup_rows.entry(row).or_default().push((CleanupColumn::Named(place.clone()), point));
        }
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
            #[cfg(test)]
            entry: entry.clone(),
            joined: join.state.synthetic.clone(),
            #[cfg(test)]
            executable: join.incoming.iter().filter(|edge| edge.runs).map(|edge| edge.synthetic.clone()).collect(),
        }))
    }).collect();
    BodyTable {
        iterator_restrictions, collection_handoffs, segment_points, synthetic_points,
        row_plan_points, legs: b.legs.map_cells(|state| (cells_of(state), state.synthetic.clone())), cleanup_rows,
        #[cfg(test)]
        synthetic_cleanup,
        synthetic_joins, closure_captures: b.closure_captures.clone(), closure_capture_list: b.closure_capture_list.clone(),
        drop_holders: b.drop_holders.clone(), branch_entries, synthetic_branch_entries, arm_boundaries, loops, first_line: b.first_line,
        last_line: b.last_line, function_body_start: b.function_body_start, rows,
        columns, parents, moved_places,
        array_lengths, column_types, boxes, box_allocations, constant_ref_holders: b.constant_ref_holders.clone(), uniform_option_refs: b.columns.iter().filter_map(|c| Some((c.place.clone(), *b.uniform_option_refs.get(&c.name)?))).collect(), loans,
        hidden_fields, dead_lines: b.dead_lines.clone(), run_lines: b.run_lines.clone(),
        dead_arms: b.dead_arms.clone() }
}

fn body_joins(b: &BodyFacts) -> BodyJoins {
    let joins = b.joins.iter().map(|(&id, join)| {
        let places = cells_of(&join.state).into_iter().filter_map(|(place, cell)| {
            let name = join.state.places.iter().find(|(_, id)| **id == place).map(|(name, _)| name)?;
            let change = join.changes.get(name).copied().unwrap_or_default();
            let shared_ref_unchanged = cell.local.and_then(|local| join.unchanged_shared_refs.get(&local).copied());
            let runtime_init = agreed(join.incoming.iter().filter(|edge| edge.runs)
                .map(|edge| edge.state.get(name).copied())).flatten();
            let leaving_moves = join.diverging.iter().filter(|edge| edge.moved.contains(name)).map(|edge| edge.returns).collect();
            Some((place, JoinCell { leaving_moves, has_leaving_paths: !join.diverging.is_empty(), branch: id, cell, change, shared_ref_unchanged, runtime_init }))
        }).collect();
        (id, places)
    }).collect();
    let continuations = b.joins.iter().filter_map(|(&id, join)| Some((id, join.continuation_row?))).collect();
    BodyJoins { joins, continuations }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::facts::schema::{Arm, BodyFacts, BodyKind, ColumnInfo, Ev, LoanInfo, Row, State};

    fn state(cols: &[(&str, Init)], lent: &[(&str, usize, LentKind)]) -> State {
        let mut after = State::default();
        for (c, s) in cols {
            after.state.insert(c.to_string(), *s);
            after.places.insert(c.to_string(), col(c).place);
            after.locals.insert(c.to_string(), Some(col(c).local));
        }
        for (c, loan, kind) in lent {
            after.lent.entry(c.to_string()).or_default().push(Lent { loan: *loan, kind: *kind, holder: "r".into(), ..Default::default() });
        }
        after
    }

    fn row(line: usize, cols: &[(&str, Init)], lent: &[(&str, usize, LentKind)], facts: Vec<(Option<usize>, Fact)>) -> Row {
        let facts = facts.into_iter().map(|(arm, fact)| Ev { destination: None, dest: None, loan_holders: BTreeSet::new(), location: rustc_middle::mir::Location::START, display_location: rustc_middle::mir::Location::START, drop_route: DropRoute::Normal, place: match &fact { Fact::Move { path, .. } | Fact::Init { path, .. } | Fact::Drop { path, .. } => Some(col(path).place), _ => None }, occurrence: super::super::Occurrence::at(rustc_middle::mir::Location::START), end_places: vec![], holder_proofs: vec![], exact_end_places: vec![], wording_end_places: vec![], operand_end_places: vec![], stopped_references: BTreeSet::new(), lender_writable: false, continuing_places: vec![], continuing_iterator: None, collection_released: false, collection_shared_holder: None, fieldless_operand: None, caller_slot: None, transfer_paths: vec![], col: 1, arm, fact, order: (0, 0, 0) }).collect();
        Row { line, after: state(cols, lent), facts, ..Default::default() }
    }

    fn col(name: &str) -> ColumnInfo {
        use super::super::schema::EndProjection::Field;
        let (local, projection) = match name {
            "s" => (1, vec![]), "p" => (2, vec![]), "p.a" => (2, vec![Field(0)]),
            "p.inner" => (2, vec![Field(1)]), "p.inner.a" => (2, vec![Field(1), Field(0)]),
            "p.other" => (2, vec![Field(2)]), "q" => (3, vec![]), _ => panic!("unregistered test column {name}"),
        };
        let place = PlaceId { local: Local::from_usize(local), projection };
        ColumnInfo { local: place.local, place, name: name.into(), parent: None, root: name.split('.').next().unwrap().into(), kind: if name.contains('.') { ColumnKind::Field } else { ColumnKind::Var }, copy: false, needs_drop: true, value_type: super::super::semantics::ValueType { copy: false, needs_drop: true, resource: true, reference: None, referent_resource: None }, is_box: false, box_allocates: false, array_len: None, hidden_fields: false }
    }

    pub(in crate::facts) fn body(func: &str, first: usize, cols: &[&str], rows: Vec<Row>) -> BodyFacts {
        BodyFacts {
            reference_limits: Default::default(),
            activation_sites: Default::default(),
            diverging_scope: Default::default(),
            checked_ends: Default::default(),
            cfgs: Default::default(),
            claim_guards: Default::default(),
            nll_rows: Default::default(),
            borrowed_result: false,
            writes: BTreeMap::new(),
            scope_ends: Default::default(),
            call_relationships: Default::default(),
            value_flow: Default::default(),
            checked_drops: Default::default(),
            segment_points: Default::default(),
            row_plan_points: Default::default(),
            legs: Default::default(),
            leg_census: None,
            synthetic_cleanup: Default::default(),
            projected_columns: Default::default(),
            residual_drops: Vec::new(),
            skipped_residuals: BTreeSet::new(),
            drop_holders: Default::default(),
            short_circuit_branches: Default::default(),
            switches: vec![],
            loops: Default::default(),
            returned_reference_loans: Default::default(),
            closure_result_loans: Default::default(),
            variant_constructions: Default::default(),
            bindings: Default::default(),
            returned_operand_loans: Default::default(),
            never_return_drops: Default::default(),
            effect_sites: Default::default(),
            drop_flags: Default::default(),
            drop_part_flags: Default::default(),
            emptied_box_drops: Default::default(),
            temp_drop_inputs: Default::default(),
            constant_ref_holders: Default::default(),
            def_id: def(1),
            take_calls: BTreeSet::new(),
            func: func.into(),
            kind: BodyKind::Fn,
            parent: None,
            first_line: first,
            last_line: first + 9,
            function_body_start: Some((first, 0)),
            vars: Vec::new(),
            columns: cols.iter().enumerate().map(|(index, c)| {
                let mut column = col(c);
                column.local = Local::from_usize(index + 1);
                column.place = PlaceId::local(column.local);
                column
            }).collect(),
            uniform_option_refs: Default::default(),
            closure_captures: Default::default(), closure_capture_list: Default::default(),
            payload_holders: Default::default(),
            iterators: Vec::new(),
            binding_loans: BTreeMap::new(),
            loans: vec![LoanInfo {
                trace: Default::default(),
                place_words: Default::default(),
                place_phrases: Default::default(),
                borrowed_type: None, borrow_target: None,
                temp_fields: None, temp_borrow: None,
                projected: None,
                payload: None,
                issue: None,
                lender_local: None,
                lender_place: Some(PlaceId::local(Local::from_usize(1))),
                reference_label: None,
                reference_phrase: None,
                deref_coercion: false,
                by_value_argument: false,
                reference_drop_holders: Default::default(),
                inherited_holders: Default::default(),
                region_holder: None,
                reference_targets: Default::default(),
                part_behind_reference: None,
                private_fields: Default::default(),
                issued_on: None,
                issuance_path: vec![], option_tests: Default::default(),
                loan: 0,
                line: 3,
                col: 5,
                lender: "s".into(),
                box_payload: false,
                columns: BTreeSet::from([PlaceId::local(Local::from_usize(1))]),
                whole: BTreeSet::from([PlaceId::local(Local::from_usize(1))]),
                direct_holder: Some(PlaceId::local(Local::from_usize(2))),
                part_of: BTreeSet::new(),
                runs: true,
                kind: FactBorrowKind::Shared,
                two_phase: false,
                reserved_uses: None,
                reserved_repoint: None,
                activation: None,
                through_raw: false,
                to_raw_ptr: false,
                through: None,
                holders: BTreeSet::from([PlaceId::local(Local::from_usize(2))]),
                initial_holder: Some(PlaceId::local(Local::from_usize(2))),
                to_call: None,
                in_macro: None,
                in_macro_arg: false,
                end_lines: vec![5],
                source: LoanSource::Borrow,
                made_through: Vec::new(),
                direct_locals: BTreeSet::new(),
                direct_holders: BTreeSet::from([PlaceId::local(Local::from_usize(2))]),
                direct_holder_focus: Some(PlaceId::local(Local::from_usize(2))),
                holder_stores: Vec::new(),
                via_call: BTreeSet::new(),
                implicit: false,
                outlives_call: false,
                lender_reassigned_while_live: false,
                guard: None,
                guard_unread: false,
            }],
            rows,
            temps: Vec::new(),
            notes: Vec::new(),
            binding_sources: Vec::new(),
            joins: Default::default(),
            branch_entries: Default::default(),
            arm_boundaries: Default::default(),
            dead_lines: BTreeSet::new(),
            dead_regions: Vec::new(),
            partly_dead: Vec::new(),
            run_lines: BTreeSet::new(),
            checked_joins: Vec::new(),
            dead_blocks: BTreeSet::new(), floor_exempt: BTreeSet::new(), capture: BTreeSet::new(), row_exit_paths: BTreeMap::new(),
            normal_end_dead: false,
            let_else_stores: Vec::new(),
            dead_arms: Default::default(),
        }
    }

    fn main_body() -> BodyFacts {
        let mut one_line = row(8, &[("s", Init::Maybe)], &[], vec![(Some(0), Fact::Move { path: "s".into(), to: "f()".into(), in_macro: None })]);
        one_line.after.cause.insert("s".into(), EmptyCause::Moved);
        one_line.arms = vec![
            Arm { branch: 0, arm: 0, parent: None, col_lo: 10, col_hi: 20,
                edge: SwitchEdge { switch: rustc_middle::mir::Location::START, successor: rustc_middle::mir::BasicBlock::from_usize(1) }, after: state(&[("s", Init::Moved)], &[]) },
            Arm { branch: 0, arm: 1, parent: None, col_lo: 30, col_hi: 40,
                edge: SwitchEdge { switch: rustc_middle::mir::Location::START, successor: rustc_middle::mir::BasicBlock::from_usize(2) }, after: state(&[("s", Init::Own)], &[]) },
        ];
        body("main", 1, &["s", "p", "p.a"], vec![
            row(2, &[("s", Init::Own)], &[], vec![(None, Fact::Init { path: "s".into(), from: "<value>".into(), reassign: false, maybe_had: false })]),
            row(3, &[("s", Init::Own)], &[("s", 0, LentKind::Shared)], vec![(None, Fact::Borrow { loan: 0, lender: "s".into(), kind: FactBorrowKind::Shared, holder: "r".into() })]),
            row(5, &[("s", Init::Own)], &[], vec![(None, Fact::BorrowEnd { loan: 0, lender: "s".into(), holder: "r".into(), why: "no further use".into(), to_line: 6, to_col: 5 })]),
            row(6, &[("s", Init::Own), ("p", Init::Partly), ("p.a", Init::Moved)], &[], vec![(None, Fact::Move { path: "p.a".into(), to: "x".into(), in_macro: None })]),
            one_line,
            // `}`: s dropped, out of scope (a state without it).
            row(10, &[("q", Init::Own)], &[], vec![(None, Fact::Drop { path: "s".into(), how: DropHow::Drops, at_reassign: false, early_exit: None, also_on_exits: Vec::new() })]),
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
            path: "s".into(), how: DropHow::Drops, at_reassign: false, early_exit: None, also_on_exits: Vec::new(),
        })]);
        boundary.facts[0].place = Some(PlaceId::local(local));
        let mut before = state(&[("s", Init::Maybe)], &[]);
        before.cause.insert("s".into(), EmptyCause::Unassigned);
        before.locals.insert("s".into(), Some(local));
        boundary.before = Some(before);
        let table = StateTable::from_facts(&CrateFacts {
            version: 2, bodies: vec![body("main", 1, &["s"], vec![boundary])], errors: Vec::new(),
        });
        assert_eq!(table.segment_cell(start(1), &col("s").place, 3).unwrap().init, Init::Maybe);
    }

    fn table() -> StateTable {
        let mut other = body("g", 1, &["s"], vec![row(2, &[("s", Init::Moved)], &[], Vec::new())]);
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
        let moved = cells_of(&state(&[("s", Init::Moved)], &[]));
        let mut table = table();
        let rows = &mut table.bodies.get_mut(&function.body).unwrap().rows;
        rows.insert(7, RowCells {
            snapshot: true,
            cells: moved.clone(),
            arm_paths: vec![vec![outer, nested(0)], vec![outer, nested(1)]],
            arms: (0..2).map(|i| {
                let edge = SwitchEdge { switch: Location::START, successor: BasicBlock::from_usize(i + 1) };
                (ArmInfo { edge }, moved.clone())
            }).collect(),
            ..Default::default()
        });
        rows.insert(8, RowCells {
            snapshot: true,
            cells: cells_of(&state(&[("s", Init::Maybe)], &[])),
            arm_paths: vec![vec![outer, nested(0)], vec![sibling]],
            ..Default::default()
        });
        // Both nested exits move s, but neither is on the outer else leg.
        assert!(table.arm_row_exit(function, 7, &col("s").place, &[sibling], None).is_none());
        // The same state on nested siblings still doesn't turn them into
        // an exit on the parent leg. Its own join supplies that boundary.
        assert!(table.arm_row_exit(function, 7, &col("s").place, &[outer], None).is_none());
        assert!(table.arm_row_exit(function, 8, &col("s").place, &[sibling], None).is_none());
        assert!(table.arm_row_exit(function, 8, &col("s").place, &[sibling, nested(0)], None).is_none());
    }

    #[test]
    fn a_nested_place_contains_its_fields_and_excludes_siblings() {
        let mut main = body("main", 1, &["p", "p.inner", "p.inner.a", "p.other"], Vec::new());
        main.columns[1].parent = Some("p".into());
        main.columns[2].parent = Some("p.inner".into());
        main.columns[3].parent = Some("p".into());
        let table = StateTable::from_facts(&CrateFacts { version: 2, bodies: vec![main], errors: Vec::new() });
        assert!(table.is_within(start(1), &col("p.inner.a").place, &col("p.inner").place));
        assert!(table.is_within(start(1), &col("p.inner.a").place, &col("p").place));
        assert!(!table.is_within(start(1), &col("p.other").place, &col("p.inner").place));
    }

    #[test]
    fn a_row_with_state_reads_its_own() {
        let c = table().cell(start(1), &col("s").place, 3, 0).unwrap();
        assert_eq!((c.init, c.lent.len(), c.from_row), (Init::Own, 1, 3));
        assert_eq!(c.why, vec![Why::Lent { loan: 0 }]);
    }

    #[test]
    fn a_row_without_state_carries_the_row_above() {
        let c = table().cell(start(1), &col("s").place, 4, 0).unwrap();
        assert_eq!((c.init, c.from_row, c.lent.len()), (Init::Own, 3, 1));
        assert!(c.why.is_empty(), "the carried row's events are not this row's");
    }

    #[test]
    fn the_floor_bounds_the_carry_and_an_inverted_floor_is_none() {
        assert_eq!(table().cell(start(1), &col("s").place, 4, 4), None);
        assert_eq!(table().cell(start(1), &col("s").place, 4, 5), None);
    }

    #[test]
    fn a_dropped_column_is_not_revived() {
        // Row 10 has a state without s: s is out of scope, not row 8's.
        assert_eq!(table().cell(start(1), &col("s").place, 10, 0), None);
        assert_eq!(table().cell(start(1), &col("s").place, 11, 0), None);
    }

    #[test]
    fn arms_have_their_own_state_and_events() {
        let t = table();
        assert_eq!(t.arms(start(1), 8).len(), 2);
        let a0 = t.cell_in_arm(start(1), &col("s").place, 8, 0).unwrap();
        let a1 = t.cell_in_arm(start(1), &col("s").place, 8, 1).unwrap();
        assert_eq!((a0.init, a1.init), (Init::Moved, Init::Own));
        assert_eq!(a0.why, vec![Why::Moved { to: "f()".into() }]);
        assert!(a1.why.is_empty(), "the other arm's move is not this arm's");
        let row = t.cell(start(1), &col("s").place, 8, 0).unwrap();
        assert_eq!((row.init, row.cause), (Init::Maybe, Some(EmptyCause::Moved)));
    }

    #[test]
    fn a_field_move_explains_the_struct() {
        let c = table().cell(start(1), &col("p").place, 6, 0).unwrap();
        assert_eq!(c.init, Init::Partly);
        assert_eq!(c.why, vec![Why::FieldMoved { place: col("p.a").place, field: "p.a".into(), to: "x".into() }]);
    }

    #[test]
    fn loan_ends_keep_their_edge() {
        let c = table().cell(start(1), &col("s").place, 5, 0).unwrap();
        assert_eq!(c.why, vec![Why::LoanEnded { loan: 0, cause: "no further use".into(), to_line: 6, to_col: 5 }]);
    }

    #[test]
    fn two_fns_on_one_line_keep_their_own_columns() {
        let t = table();
        assert_eq!(t.cell(start(2), &col("s").place, 2, 0).map(|c| c.init), Some(Init::Moved));
        assert_eq!(t.cell(start(1), &col("s").place, 2, 0).map(|c| c.init), Some(Init::Own));
        assert!(t.has_fn(start(1)) && t.has_fn(start(2)));
    }

    #[test]
    fn outside_the_body_or_unknown() {
        let t = table();
        assert_eq!(t.cell(start(1), &col("s").place, 12, 0), None);
        assert_eq!(t.cell(start(1), &PlaceId::local(Local::from_usize(99)), 3, 0), None);
        assert_eq!(t.cell(start(3), &col("s").place, 3, 0), None);
    }

    #[test]
    fn cleanup_places_survive_display_label_changes() {
        struct Check;
        impl rustc_driver::Callbacks for Check {
            fn config(&mut self, config: &mut rustc_interface::Config) {
                config.override_queries = Some(crate::portable::override_queries);
            }

            fn after_analysis<'tcx>(
                &mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>,
            ) -> rustc_driver::Compilation {
                let mut facts = crate::facts::collect_crate(tcx, &|_| true, &crate::expr_visitor_utils::BindingNameCache::new());
                assert!(facts.errors.is_empty(), "{:?}", facts.errors);
                for function in ["cleanup", "nested_empty"] {
                    let body = facts.bodies.iter_mut().find(|body| body.func == function).unwrap();
                    let cleanups = |body: &BodyFacts| body_table(body).cleanup_rows.into_iter()
                        .flat_map(|(row, columns)| columns.into_iter().filter_map(move |(column, point)| match column {
                            CleanupColumn::Named(place) => Some((row, place, point)),
                            CleanupColumn::Synthetic(_) => None,
                        })).collect::<Vec<_>>();
                    let before = cleanups(body);
                    let partials = DropWording::from_body(body).scope_partials;
                    assert!(!before.is_empty(), "fixture must exercise normal cleanup places");
                    assert!(partials.values().any(|parts| !parts.is_empty()), "fixture must exercise partial drops");
                    assert!(before.iter().any(|(_, place, _)| !place.projection.is_empty()),
                        "fixture must exercise distinct projections within one local");
                    // Labels are metadata. Both a relabel and a label collision
                    // must leave the compiler's cleanup identities unchanged.
                    for column in &mut body.columns { column.name = "same display label".into(); }
                    assert_eq!(cleanups(body), before, "cleanup identity depends on a display label in {function}");
                    assert_eq!(DropWording::from_body(body).scope_partials, partials,
                        "partial-drop identity depends on a display label in {function}");
                }
                rustc_driver::Compilation::Stop
            }
        }

        let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/identity_cleanup_places.rs");
        let args = ["rustc", fixture, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
            "--edition=2024", "--crate-type=lib", "-Awarnings", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
        rustc_driver::run_compiler(&args, &mut Check);
    }

    #[test]
    fn incoming_leg_state_survives_a_call_and_later_join() {
        use rustc_middle::ty::TyCtxt;

        struct Check;
        impl rustc_driver::Callbacks for Check {
            fn config(&mut self, config: &mut rustc_interface::Config) {
                config.override_queries = Some(crate::portable::override_queries);
            }

            fn after_analysis<'tcx>(
                &mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>,
            ) -> rustc_driver::Compilation {
                let facts = crate::facts::collect_crate(tcx, &|_| true, &crate::expr_visitor_utils::BindingNameCache::new());
                assert!(facts.errors.is_empty(), "{:?}", facts.errors);
                let body = facts.bodies.iter().find(|body| body.func == "conditional_drop").unwrap();
                let local = body.bindings.locals_named("item")[0];
                let column = RowPlanColumn { places: &[PlaceId::local(local)], synthetic: None };
                let table = body_table(body);
                let init = |cell: ObservedCell<'_>| cell.cell.unwrap().init;
                let branch = body.joins.iter().find(|(_, join)| {
                    join.incoming.iter().any(|edge| edge.state.get("item") == Some(&Init::Moved))
                        && join.incoming.iter().any(|edge| edge.state.get("item") == Some(&Init::Own))
                }).map(|(&branch, _)| branch).expect("the match on moves");
                let drop_input = body.scope_ends.normal_inputs().find_map(|(place, _, point)|
                    (*place == PlaceId::local(local)).then_some(point)).expect("conditional drop of item");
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
