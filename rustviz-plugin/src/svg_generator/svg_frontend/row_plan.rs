//! Project the state table onto each drawn compiler leg.

use super::rv_attrs;
use super::timeline_panel::{event_anchor, fork_anchor, get_y_axis_pos, join_anchor};
use crate::facts::SourceArm;
use crate::facts::legs::Boundary as LegBoundary;
use crate::facts::schema::SegmentPoint;
use crate::facts::table::{Cell, DrawKey, Init, ObservedCell, RowCell, RowPlanColumn, RowTransition};
use crate::svg_generator::data::{BranchData, Event, LineState, ResourceAccessPoint, ResourceTy, State, Timeline, VisualizationData, LINE_SPACE};
use rustc_middle::mir::{Local, Location};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub(crate) type Leg = [SourceArm];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoundaryKind {
    Entry,
    StorageLive,
    Receipt,
    Move,
    Transition,
    LoanEnd,
    StorageDead,
    Fork,
    Join,
    ArmEntry,
    ArmExit,
    LoopEntry,
    LoopExit,
    Return,
    Continuation,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Boundary {
    pub kind: BoundaryKind,
    pub row: usize,
    offset: i64,
    pub checked_only: bool,
}

impl Boundary {
    pub(crate) fn at(kind: BoundaryKind, row: usize, offset: i64) -> Self {
        Self { kind, row, offset, checked_only: false }
    }
}

pub(crate) fn boundary_y(boundary: Boundary) -> i64 {
    get_y_axis_pos(boundary.row) + boundary.offset
}

fn ends_column(event: &Event) -> bool {
    matches!(event, Event::Move { .. } | Event::ClosureCall { .. }
        | Event::OwnerGoOutOfScope { .. } | Event::RefGoOutOfScope { .. }
        | Event::TemporaryDrop { .. } | Event::LoopIteratorDrop { .. }
        | Event::StaticDie { .. } | Event::MutableDie { .. } | Event::RefDie { .. })
}

#[derive(Clone, Copy)]
pub(crate) struct CellId(usize);

pub(crate) struct Interval<'a> {
    pub from: Boundary,
    pub to: Boundary,
    pub cell: CellId,
    pub input: DrawCell<'a>,
    reference_ended: bool,
    /// The loop's iterator holds this loan of the column's referent on
    /// this stretch of an arm, while the column itself is no longer used:
    /// the loan's kind.
    pub carrier: Option<&'static str>,
}

impl Interval<'_> {
    pub(crate) fn state(&self, cell: &DrawCell<'_>) -> State {
        if let Some(kind) = self.carrier {
            return iterator_carrier_state(kind);
        }
        // Moved on every path that runs, but a checked-only path keeps a
        // value: borrow checking still tracks the place as possibly
        // initialized (E0382 on a use, a drop flag at its scope end).
        // Draw the restriction until that boundary, as for a maybe move.
        if self.from.kind == BoundaryKind::Join && cell.fact().is_ok_and(|fact| fact.init == Init::Moved && fact.borrowck_maybe) {
            return State::FullPrivilege { s: LineState::Uninit };
        }
        if self.reference_ended {
            State::FullPrivilege { s: LineState::ReferenceEnded }
        } else {
            cell.state()
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DrawCell<'a>(ObservedCell<'a>);

impl<'a> DrawCell<'a> {
    pub(crate) fn fact(&self) -> RowCell<'a> {
        self.0.cell
    }

    pub(crate) fn related(&self, name: &str) -> Option<&'a Cell> {
        self.0.related(name)
    }

    pub(crate) fn init(&self) -> Init {
        match self.fact() {
            Ok(cell) => cell.init,
            Err(cell) => cell.init,
        }
    }

    pub(crate) fn reference_live(&self) -> Option<bool> {
        self.0.reference_live()
    }

    fn loans(&self) -> &'a [crate::facts::schema::Lent] {
        match self.fact() {
            Ok(cell) => &cell.lent,
            Err(cell) => &cell.lent,
        }
    }

    fn same_access(&self, other: &Self) -> bool {
        self.same_place(other) && DrawKey::of(self.fact()) == DrawKey::of(other.fact())
    }

    fn same_place(&self, other: &Self) -> bool {
        match (self.fact(), other.fact()) {
            (Ok(a), Ok(b)) => a.local == b.local,
            (Err(_), Err(_)) => true,
            _ => false,
        }
    }

    fn same_interval(&self, other: &Self) -> bool {
        match (self.fact(), other.fact()) {
            (Ok(a), Ok(b)) => {
                // These observations describe the effects at the sample,
                // not the value or its restrictions between samples.
                let mut a = a.clone();
                a.reassigned = b.reassigned;
                a.unwind_before_write = b.unwind_before_write;
                a.moved_in_arm = b.moved_in_arm;
                a == *b
                    && a.lent.iter().all(|loan| self.related(&loan.holder).map(|cell| &cell.holds)
                        == other.related(&loan.holder).map(|cell| &cell.holds))
            }
            _ => self.fact() == other.fact(),
        }
    }

    pub(crate) fn state(&self) -> crate::svg_generator::data::State {
        match self.fact() {
            Ok(cell) => crate::svg_generator::data::display_cell(cell),
            // The storage MIR reserves to receive a temporary is not a
            // source-level binding. Its lifeline starts when it has a value.
            Err(cell) if cell.init == Init::Unassigned => crate::svg_generator::data::State::OutOfScope,
            Err(cell) => crate::svg_generator::data::display_synthetic_cell(cell),
        }
    }
}

pub(crate) struct RowPlan<'a> {
    pub intervals: Vec<Interval<'a>>,
    cells: Vec<DrawCell<'a>>,
    pub stops: Vec<Boundary>,
    pub declarations: Vec<Boundary>,
    dead_reference_rows: Vec<Boundary>,
    missing: Vec<MissingBoundary>,
    pub arms: BTreeMap<(usize, usize), RowPlan<'a>>,
    pub arm_end: Option<Boundary>,
    pub test_moves: BTreeSet<usize>,
    pub exhaustion: BTreeMap<usize, ExhaustionConnector>,
}

pub(crate) const ITERATOR_CARRIES_BORROW: &str = "The iterator carries the borrow until it runs out of items.";

/// The stroke of a loan an iterator holds on a column it borrowed from.
pub(crate) fn iterator_carrier_state(kind: &str) -> State {
    if matches!(kind, "mut" | "unique") {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous,
            prev_state: Box::new(State::FullPrivilege { s: LineState::Full }) }
    } else {
        State::PartialPrivilege { s: LineState::Full }
    }
}

pub(crate) struct ExhaustionConnector {
    pub from: Boundary,
    pub to: Boundary,
    pub mark: usize,
    pub kind: &'static str,
    pub storage: Local,
    pub input: Location,
}

/// These cells describe the selected successor and its own normal join
/// edges. The join's common continuation (including any later store of
/// the branch result) is a separate boundary on the parent leg.
pub(crate) fn arm_cell<'a>(
    vd: &'a VisualizationData, rap: &ResourceAccessPoint, arm: &BranchData, joining: bool,
) -> Option<DrawCell<'a>> {
    if arm.imaginary.is_some() || joining && arm.diverges {
        return None;
    }
    let function = *vd.fn_source_lines.get(rap.hash())?;
    let place = drawing_column(vd, rap);
    vd.state_table.row_plan_arm(function, place, arm.source?, joining).map(DrawCell)
}

fn drawing_column<'a>(vd: &'a VisualizationData, rap: &'a ResourceAccessPoint) -> RowPlanColumn<'a> {
    RowPlanColumn {
        name: rap.name(),
        local: rap.scope_local(),
        locals: vd.row_layout.column_locals.get(rap.hash()),
        synthetic: vd.row_layout.synthetic_places.get(rap.hash()),
    }
}

struct MissingBoundary {
    leg: String,
    between: (Boundary, Boundary),
    kind_guess: BoundaryKind,
    reason: &'static str,
}

impl<'a> RowPlan<'a> {
    fn empty(arm_end: Option<Boundary>) -> Self {
        Self {
            intervals: Vec::new(), cells: Vec::new(), stops: Vec::new(),
            declarations: Vec::new(), dead_reference_rows: Vec::new(),
            missing: Vec::new(), arms: BTreeMap::new(), arm_end, test_moves: BTreeSet::new(),
            exhaustion: BTreeMap::new(),
        }
    }

    pub(crate) fn cell(&self, id: CellId) -> &DrawCell<'a> {
        &self.cells[id.0]
    }

    pub(crate) fn cell_key(hash: u64, id: CellId) -> String {
        format!("{hash}:{}", id.0)
    }

    pub(crate) fn diagnostics(&self, hash: u64, x: i64, name: &str, leg: &str, out: &mut String) {
        for &boundary in &self.dead_reference_rows {
            let _ = writeln!(out,
                "<metadata data-rv-dead-reference=\"{}\" data-hash=\"{hash}\" data-rv-leg=\"{leg}\"/>",
                boundary_y(boundary));
        }
        for &boundary in &self.stops {
            let kind = boundary.kind;
            let _ = writeln!(
                out,
                "<metadata data-rv-stop=\"{kind:?}\" data-hash=\"{hash}\" data-rv-leg=\"{leg}\" data-rv-x=\"{x}\" data-rv-y=\"{}\"/>",
                boundary_y(boundary)
            );
        }
        let column = super::rv_attrs::escape(name);
        for MissingBoundary {
            leg,
            between: (from, to),
            kind_guess,
            reason,
        } in &self.missing
        {
            let _ = writeln!(
                out,
                "<metadata data-rv-missing-boundary=\"{kind_guess:?}\" data-hash=\"{hash}\" data-rv-column=\"{column}\" data-rv-leg=\"{leg}\" data-rv-x=\"{x}\" data-rv-between=\"{}:{}..{}:{}\" data-rv-reason=\"{reason}\"/>",
                from.row,
                boundary_y(*from),
                to.row,
                boundary_y(*to)
            );
        }
    }
}

struct Endpoint<'a> {
    boundary: Boundary,
    input: Option<DrawCell<'a>>,
    output: Option<DrawCell<'a>>,
    source: Option<usize>,
    between_rows: bool,
    row_summary: bool,
    disconnects: bool,
    /// Only marks that state a merged "may have no value" (a loop's
    /// possible exit, a scope end) are drawn on this row boundary, and
    /// none of them moves or ends the column.
    at_mark: bool,
    /// A mark here moves, drops or ends the value, so no merge approach
    /// starts from it.
    ending: bool,
}

impl<'a> Endpoint<'a> {
    fn new(boundary: Boundary, input: Option<DrawCell<'a>>, output: Option<DrawCell<'a>>) -> Self {
        Self {
            boundary,
            input,
            output,
            source: None,
            between_rows: false,
            row_summary: false,
            disconnects: false,
            at_mark: false,
            ending: false,
        }
    }

    fn row(mut boundary: Boundary, input: Option<DrawCell<'a>>, output: Option<DrawCell<'a>>, changed: bool) -> Self {
        use BoundaryKind::*;
        boundary.kind = match (&input, &output) {
            (Some(before), after) if before.reference_live() == Some(true)
                && after.as_ref().is_none_or(|cell| cell.reference_live() != Some(true)) => LoanEnd,
            (Some(before), Some(after)) if before.init().has_value() && after.init() == Init::Moved => Move,
            (Some(_), None) if changed => StorageDead,
            (None, Some(after)) if after.init() == Init::Unassigned => StorageLive,
            (before, Some(after)) if after.init() == Init::Own
                && before.as_ref().is_none_or(|cell| !cell.init().has_value()) => Receipt,
            _ if changed => Transition,
            _ => Continuation,
        };
        Self::new(boundary, input, output)
    }
}

/// Attach the row's ordered changes to proved marks when the complete
/// transition chain agrees with both row snapshots. A call return can
/// be sampled both after its terminator and on its outgoing edge.
fn anchored_row<'a>(
    transitions: &[RowTransition<'a>], marks: &BTreeMap<SegmentPoint, Boundary>,
    input: Option<&DrawCell<'_>>, output: Option<&DrawCell<'_>>, visible: impl Fn(Boundary) -> bool,
) -> Option<Vec<Endpoint<'a>>> {
    // An empty generation between a move and a new installation is
    // part of the transfer sequence, even when it draws no owner stroke.
    let replaces_moved_value = transitions.iter().any(|effect| {
        effect.input.map(DrawCell).is_some_and(|cell| cell.init() == Init::Moved)
            && effect.output.map(DrawCell).is_some_and(|cell| cell.init().has_value())
    });
    let inactive = |cell: Option<&DrawCell<'_>>| cell.is_none_or(|cell|
        cell.init() == Init::Unassigned || cell.reference_live() == Some(false)
            || !replaces_moved_value && cell.init() == Init::Moved && cell.reference_live().is_none());
    let same = |a: Option<&DrawCell<'_>>, b: Option<&DrawCell<'_>>| {
        inactive(a) && inactive(b) || a.zip(b).is_some_and(|(a, b)| a.same_access(b))
    };
    let occurrence = |point| match point {
        SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. } => at,
    };
    let mut result: Vec<Endpoint<'a>> = Vec::new();
    let mut between = None;
    for change in transitions.chunk_by(|a, b| !b.after_receipt && occurrence(a.point) == occurrence(b.point)) {
        // Two different outgoing sides of one effect require different
        // observations. Only merge snapshots that agree on this leg.
        let mut anchors = change.iter().filter_map(|effect| {
            let mark = *marks.get(&effect.point)?;
            Some((effect, mark))
        });
        let Some((first, anchor)) = anchors.next() else {
            if change.iter().all(|effect| inactive(effect.input.map(DrawCell).as_ref())
                && inactive(effect.output.map(DrawCell).as_ref())) { continue; }
            // Several ordered effects can share one display mark. A
            // hidden effect between them belongs at that same mark only
            // when its complete state change connects the two effects.
            let previous = result.last()?;
            let (input, output) = (change[0].input.map(DrawCell), change[0].output.map(DrawCell));
            if !same(between.as_ref().unwrap_or(&previous.output).as_ref(), input.as_ref())
                || !change.iter().all(|effect| same(input.as_ref(), effect.input.map(DrawCell).as_ref())
                    && same(output.as_ref(), effect.output.map(DrawCell).as_ref()))
            {
                return None;
            }
            between = Some(output);
            continue;
        };
        let (before, after) = (first.input.map(DrawCell), first.output.map(DrawCell));
        let y = boundary_y(anchor);
        if !visible(anchor) || !anchors.all(|(effect, other)| boundary_y(other) == y
            && effect.input.map(|sample| sample.cell) == first.input.map(|sample| sample.cell)
            && effect.output.map(|sample| sample.cell) == first.output.map(|sample| sample.cell))
        {
            return None;
        }
        if let Some(previous) = result.last_mut() {
            let previous_y = boundary_y(previous.boundary);
            let pending = between.take();
            if previous_y > y || pending.is_some() && previous_y != y
                || !same(pending.as_ref().unwrap_or(&previous.output).as_ref(), before.as_ref())
            {
                return None;
            }
            if boundary_y(previous.boundary) == y {
                *previous = Endpoint::row(anchor, previous.input.take(), after,
                    first.changed || previous.boundary.kind != BoundaryKind::Continuation);
                continue;
            }
        }
        result.push(Endpoint::row(anchor, before, after, first.changed));
    }
    if let Some(after) = between {
        let last = result.last_mut()?;
        // A row may finish with effects for another column, for example
        // a borrow of a field after a borrow of the whole struct returns.
        // Keep the proved interval between the two pictured marks. The
        // unpictured suffix must reach this leg's row exit.
        // A reference's liveness can also end on the row's exit edge after
        // its last pictured mark: that mark ends it.
        let exit_edge_end = matches!(transitions.last().map(|t| t.point), Some(SegmentPoint::Edge { .. }))
            && output.is_none_or(|cell| cell.reference_live() == Some(true))
            && after.is_some_and(|cell| cell.reference_live() != Some(true))
            && last.output.is_some_and(|cell| cell.reference_live() == Some(true));
        if !exit_edge_end && (output.is_none() || !same(after.as_ref(), output)) { return None; }
        *last = Endpoint::row(last.boundary, last.input, after, true);
    }
    let first = result.first()?;
    let last = result.last()?;
    // A reference's liveness can end on the edge out of the row's last
    // statement (the loan leaves rustc's in-scope set on entry to the next
    // one). The row's exit snapshot is taken before that edge, so it
    // still shows the live reference the mark then ends.
    let ends_on_exit_edge = last.boundary.kind == BoundaryKind::LoanEnd
        && matches!(transitions.last().map(|t| t.point), Some(SegmentPoint::Edge { .. }));
    if !input.is_none_or(|input| same(Some(input), first.input.as_ref())) { return None; }
    match output {
        Some(output) if !same(Some(output), last.output.as_ref()) => {
            // The row's exit holds the reference still live (its loans can
            // already be out of the compiler's region there); the release
            // mark on the exit edge then ends it.
            (ends_on_exit_edge && output.reference_live() == Some(true)
                && last.input.is_some_and(|before| before.same_place(output))).then_some(result)
        }
        _ => Some(result),
    }
}

// Only one successor of a residual fork reaches its continuation. The
// visitor records that selected MIR edge on the branch itself.
fn residual_continuation(vd: &VisualizationData, event: &Event) -> Option<SegmentPoint> {
    use crate::svg_generator::data::{BranchExit, BranchType};
    let Event::Branch { id, ty: BranchType::Match(..), branch_history, .. } = event else { return None };
    let [a, b] = branch_history.as_slice() else { return None };
    let exit = match (a.diverges, b.diverges) {
        (true, false) => a,
        (false, true) => b,
        _ => return None,
    };
    if !matches!(exit.exits.as_slice(), [BranchExit::Return | BranchExit::BreakBlock]) { return None; }
    let point = *vd.row_layout.segment_points.get(id)?;
    matches!(point, SegmentPoint::Edge { .. }).then_some(point)
}

pub(crate) fn plan<'a>(vd: &'a VisualizationData, column: &Timeline) -> RowPlan<'a> {
    plan_leg(vd, column, &column.history, &[], Vec::new(), None, false)
}

fn plan_leg<'a>(
    vd: &'a VisualizationData,
    column: &Timeline,
    history: &[(usize, Event)],
    leg: &Leg,
    mut endpoints: Vec<Endpoint<'a>>,
    arm_end: Option<Boundary>,
    in_loop: bool,
) -> RowPlan<'a> {
    use BoundaryKind::*;

    let mut result = RowPlan::empty(arm_end);
    let rap = &column.resource_access_point;
    let hash = rap.hash();
    let function = vd.fn_source_lines.get(hash).copied();
    let table = &vd.state_table;
    let place = drawing_column(vd, rap);
    let at = |point| table.row_plan_cell(function?, place, point).map(DrawCell);

    let display_rows: BTreeMap<_, _> = vd.row_lines.iter().enumerate()
        .filter_map(|(row, source)| Some(((*source)?, row))).collect();
    let mut marks = BTreeMap::new();
    let mut ending_marks = BTreeSet::new();
    let mut transition_marks = BTreeMap::new();
    let mut conflicting_marks = BTreeSet::new();
    let mut receipt_points = BTreeSet::new();
    let mut return_points = BTreeSet::new();
    let mut edges: BTreeMap<_, _> = function.into_iter()
        .flat_map(|function| table.row_plan_continuations(function, place, leg, false))
        .map(|(from, to, cell)| ((from, to), DrawCell(cell))).collect();
    let mut cleanup_inputs = BTreeMap::new();
    let mut assignment_approaches = BTreeMap::new();
    let mut break_landings = BTreeMap::new();
    let mut reference_end_marks = BTreeSet::new();
    let mut reference_scope_marks = Vec::new();
    let mut fork_ranges = Vec::new();
    let mut scope_marks = Vec::new();
    let mut mark_counts = BTreeMap::<_, usize>::new();
    // Per mark row: whether every mark there only states a merged state.
    let mut merge_marks = BTreeMap::<i64, bool>::new();
    // Marks that move, drop or end the value: no approach starts there.
    let mut leaving_marks = BTreeSet::new();
    for (index, (_, event)) in history.iter().enumerate() {
        let Event::Branch { branch_history, join, id: branch_id, on_exhaustion, .. } = event else {
            let anchor = event_anchor(history, index, Continuation);
            marks.insert(anchor.row, anchor);
            *mark_counts.entry(boundary_y(anchor)).or_default() += 1;
            let merge = matches!(event, Event::LoopMaybeInit { .. } | Event::OwnerGoOutOfScope { .. } | Event::RefGoOutOfScope { .. });
            *merge_marks.entry(boundary_y(anchor)).or_insert(true) &= merge;
            if ends_column(event) {
                ending_marks.insert(boundary_y(anchor));
            }
            if ends_column(event) || matches!(event, Event::LoopExitMove { .. } | Event::LoopExitKept { .. }
                | Event::OrAltMove { .. } | Event::OwnerDropIfTryReturns { .. } | Event::OwnerDropUnlessReturned { .. }
                | Event::PassRestDrop { .. } | Event::ManuallyDropByHand { .. } | Event::TupleTempDrop { .. }
                | Event::ChainFailAssign { .. } | Event::ChainFailUse { .. })
            {
                leaving_marks.insert(boundary_y(anchor));
            }
            if let Event::AssignmentJoin { input: Some((from, to)), .. } = *event {
                if let Some(cell) = at(SegmentPoint::Edge { from, to }).filter(|cell| cell.init() == Init::Own) {
                    assignment_approaches.insert(boundary_y(anchor), cell);
                }
            }
            let id = event.get_id();
            let layout = &vd.row_layout;
            if matches!(event, Event::StaticDie { .. } | Event::MutableDie { .. } | Event::RefDie { .. }) {
                reference_end_marks.insert(boundary_y(anchor));
            }
            if let Some(cleanup) = layout.scope_ends.get(&id).and_then(|end|
                table.cleanup_boundary(function?, place, leg, end))
            {
                if let Some(input) = cleanup.normal_input.map(DrawCell) {
                    cleanup_inputs.entry(boundary_y(anchor)).or_insert(input);
                }
                if let Some((_, point)) = cleanup.release.filter(|&(row, _)| matches!(event, Event::RefGoOutOfScope { .. })
                    && rv_attrs::line_of(anchor.row, &vd.row_lines) == Some(row))
                {
                    reference_scope_marks.push((anchor, point));
                }
                if let Some(cell) = cleanup.exit_input.map(DrawCell).filter(|cell|
                    matches!(event, Event::OwnerGoOutOfScope { .. }) && cell.init().has_value())
                {
                    scope_marks.push(Endpoint::new(Boundary { kind: StorageDead, ..anchor }, Some(cell), None));
                }
                if let Some((from, cell)) = cleanup.continuation.map(|(from, cell)| (from, DrawCell(cell))) {
                    if let Some(to) = rv_attrs::line_of(anchor.row, &vd.row_lines)
                        .filter(|&to| from < to && cell.init().has_value())
                    {
                        edges.entry((from, to)).or_insert(cell);
                    }
                }
            }
            // A borrow into an aggregate field has two MIR points: the
            // operand reborrow and the store that installs it in the field.
            let receipt = layout.direct_receipts.get(&id).filter(|_| rap.is_member() && rap.is_ref()
                && matches!(event, Event::StaticBorrow { .. } | Event::MutableBorrow { .. }))
                .map(|&point| (point, true));
            if let Some((point, receipt)) = receipt.or_else(|| layout.mark_points.get(&id).copied()) {
                if matches!(event, Event::StaticReacquire { .. } | Event::MutableReacquire { .. }) {
                    return_points.insert(point);
                }
                if receipt && matches!(event, Event::Acquire { .. } | Event::Copy { .. }
                    | Event::StaticBorrow { .. } | Event::MutableBorrow { .. })
                {
                    receipt_points.insert(point);
                }
                if transition_marks.insert(point, anchor)
                    .is_some_and(|previous| boundary_y(previous) != boundary_y(anchor))
                {
                    conflicting_marks.insert(point);
                }
            }
            if leg.is_empty() && matches!(event, Event::InitRefParam { .. }
                | Event::Acquire { from: ResourceTy::Caller, .. }) {
                if let Some(cell) = at(SegmentPoint::Before(Location::START)) {
                    endpoints.push(Endpoint::new(Boundary { kind: Entry, ..anchor }, None, Some(cell)));
                }
            }
            continue;
        };
        let source = branch_history.iter().find_map(|arm| arm.source);
        let entry = function.zip(source).and_then(|(function, source)|
            table.row_plan_fork(function, place, source)).map(DrawCell);
        let store = join.as_ref().and_then(|join| join.change.result_store).map(SegmentPoint::After);
        let joined = if let Some(store) = store {
            at(store)
        } else {
            let branch = if place.synthetic.is_some() {
                source.map(|arm| arm.branch)
            } else {
                join.as_ref().map(|join| join.branch)
            };
            function.zip(branch).and_then(|(function, branch)| table.row_plan_join(function, place, branch)).map(DrawCell)
        };
        let (fork_row, rise) = fork_anchor(history, index);
        let test_input = super::timeline_panel::scrutinee_move(vd, event, fork_row)
            .and_then(|point| at(SegmentPoint::Before(point)))
            .filter(|input| {
                // A forward edge into this row may already carry the
                // owning approach. Otherwise read the move's exact input.
                let source = rv_attrs::line_of(fork_row, &vd.row_lines);
                !edges.iter().any(|(&(_, to), edge)| Some(to) == source && input.same_access(edge))
            });
        let fork = Boundary::at(if test_input.is_some() { Move } else { Fork }, fork_row, -rise);
        let entry = test_input.or(entry);
        let checked_only = join.as_ref().is_some_and(|join| join.checked_only);
        let join = Boundary { checked_only, ..join_anchor(vd, hash, history, event) };
        let joined = joined.or_else(|| residual_continuation(vd, event).and_then(at));
        let joined = joined.or_else(|| {
            if !matches!(event, Event::Branch { ty: crate::svg_generator::data::BranchType::Loop(..), .. }) { return None; }
            at(vd.row_layout.mark_points.get(branch_id)?.0)
        });
        let joined = joined.or_else(|| {
            let (all_carry, carrying) = vd.owner_break_join_arms(rap, *branch_id, branch_history)?;
            if !all_carry { return None; }
            let target = *vd.row_layout.branch_loop_targets.get(branch_id)?;
            let jumps = carrying.into_iter().filter_map(|index| branch_history[index].break_jump.map(|(jump, _)| jump));
            let (sample, landing) = table.row_plan_owner_break_join(function?, target, place, jumps)?;
            let source = rv_attrs::line_of(join.row, &vd.row_lines)?;
            let sample = DrawCell(sample);
            if source < landing {
                edges.entry((source, landing)).or_insert(sample);
                break_landings.insert(landing, sample);
            }
            Some(sample)
        });
        if let Some(connector) = function.zip(*on_exhaustion).and_then(|(function, (mark, edge))| {
            let target = *vd.row_layout.branch_loop_targets.get(branch_id)?;
            let local = rap.ref_local()?;
            let loan = table.loan(function, edge.loan)?;
            let release = table.iterator_releases(function, target).iter()
                .find(|release| release.edge == edge.edge && release.loan == edge.loan)?;
            if loan.source != "caller" || loan.lender_local != Some(local)
                || !release.before.holds.contains(&release.loan) || release.after.holds.contains(&release.loan) {
                return None;
            }
            let index = history[index + 1..].iter().position(|(_, e)| e.get_id() == mark)? + index + 1;
            let to = event_anchor(history, index, LoanEnd);
            (boundary_y(join) < boundary_y(to)).then_some(ExhaustionConnector {
                from: join, to, mark, kind: loan.kind, storage: release.storage.local, input: release.input_at,
            })
        }) {
            result.exhaustion.insert(*branch_id, connector);
        }
        fork_ranges.push((boundary_y(fork), boundary_y(join)));
        let mut endpoint = Endpoint::new(fork, entry, None);
        if test_input.is_some() {
            result.test_moves.insert(event.get_id());
            result.record_endpoint(&endpoint);
        }
        endpoint.disconnects = true;
        endpoints.push(endpoint);
        endpoints.push(Endpoint::new(join, None, joined));
        result.plan_arms(vd, column, event, leg, fork, join, in_loop);
    }
    // A last use immediately before StorageDead can share the scope dot.
    // The incoming reference stroke uses the holder's own last-use edge.
    let mut scope_releases = BTreeSet::new();
    for (anchor, point) in reference_scope_marks {
        if reference_end_marks.contains(&boundary_y(anchor))
        {
            scope_releases.insert(boundary_y(anchor));
            if transition_marks.insert(point, anchor)
                .is_some_and(|previous| boundary_y(previous) != boundary_y(anchor))
            {
                conflicting_marks.insert(point);
            }
        }
    }
    transition_marks.retain(|point, _| !conflicting_marks.contains(point));

    if let Some(function) = function {
        let mut transitions = BTreeMap::<_, Vec<_>>::new();
        for transition in table.transitions(function, place, leg, |point| transition_marks.contains_key(&point),
            |point| receipt_points.contains(&point)) {
            transitions.entry(transition.row).or_default().push(transition);
        }
        let structural_count = endpoints.len();
        for endpoint in endpoints.iter_mut().filter(|end| end.boundary.kind == Join) {
            let y = boundary_y(endpoint.boundary);
            let Some(before) = endpoint.output else { continue };
            let returns = transitions.values().flatten().filter_map(|effect| {
                let anchor = transition_marks.get(&effect.point)?;
                (effect.on_leg && return_points.contains(&effect.point) && boundary_y(*anchor) == y
                    && effect.input.map(DrawCell).is_some_and(|input| input.same_access(&before)))
                    .then(|| effect.output.map(DrawCell)).flatten()
            });
            let mut returns = returns.filter(|after| {
                // A call's lend and reacquire can share an anchor and
                // point at its borrow issue. Require a genuine release.
                after.init() == before.init() && after.loans().len() < before.loans().len()
                    && after.loans().iter().all(|loan| before.loans().iter()
                        .any(|prior| (prior.loan, prior.kind) == (loan.loan, loan.kind)))
            });
            if let Some(after) = returns.next().filter(|first| returns.all(|cell| first.same_access(&cell))) {
                // The join's input is also the input to the return on
                // this dot. Its outgoing stroke sees the completed return.
                endpoint.output = Some(after);
            }
        }
        let mut structural: BTreeSet<_> = endpoints.iter()
            .map(|endpoint| boundary_y(endpoint.boundary)).collect();
        let start = endpoints.iter().find(|endpoint| matches!(endpoint.boundary.kind, Entry | ArmEntry | LoopEntry))
            .map_or(i64::MIN, |endpoint| boundary_y(endpoint.boundary));
        let end = arm_end.map_or(i64::MAX, boundary_y);
        let terminal = (!leg.is_empty() && arm_end.is_none())
            .then(|| table.arm_terminal(function, place, leg)).flatten();
        let in_leg = |boundary| {
            let y = boundary_y(boundary);
            y >= start && y <= end
                && !fork_ranges.iter().any(|&(fork, join)| fork < y && y < join)
        };
        // A release on the incoming edge may be drawn below the fork,
        // even when the row model associates the edge with a different
        // source row. Several short-circuit tests can enter this same
        // arm. Use their input up to the mark only when the cells agree.
        let entry_release = (|| {
            let entry = endpoints.first()?;
            if !matches!(entry.boundary.kind, ArmEntry | LoopEntry) { return None; }
            let mut selected = transitions.values().flatten().filter(|effect|
                matches!(effect.boundary, LegBoundary::ArmEntry(arm) if Some(&arm) == leg.last()));
            let first = selected.next()?;
            let mark = *transition_marks.get(&first.point)?;
            let y = boundary_y(mark);
            if !(reference_end_marks.contains(&y) || return_points.contains(&first.point))
                || !in_leg(mark) || y <= start
                || receipt_points.iter().any(|point| transition_marks.get(point).is_some_and(|b| boundary_y(*b) == y))
            {
                return None;
            }
            let before = DrawCell(first.input?);
            let after = DrawCell(first.output?);
            if transitions.values().flatten().any(|effect| effect.on_leg && effect.changed
                && effect.boundary != first.boundary && transition_marks.get(&effect.point)
                    .is_some_and(|anchor| boundary_y(*anchor) <= y)) { return None; }
            if !entry.output?.same_access(&after) || !before.init().has_value()
                || reference_end_marks.contains(&y) && !return_points.contains(&first.point) && before.reference_live() != Some(true)
                || !selected.all(|other| transition_marks.get(&other.point).is_some_and(|anchor| boundary_y(*anchor) == y)
                    && other.input.map(DrawCell).is_some_and(|cell| cell.same_access(&before))
                    && other.output.map(DrawCell).is_some_and(|cell| cell.same_access(&after))) {
                return None;
            }

            // On a lender that stays usable, the selected edge already
            // carries the returned access. Only a stopped holder needs
            // its incoming, live reference drawn up to the end mark.
            let approach = if return_points.contains(&first.point) && after.init().has_value()
                && after.reference_live() != Some(false) { after } else { before };
            Some((mark, first.row, approach, after))
        })();
        for endpoint in scope_marks {
            // A drop or storage end can have its own display row, even
            // when its MIR occurrence belongs to a preceding jump. If
            // effects share the mark, the row must enter it before all
            // of them, including a borrow return just before the drop.
            let y = boundary_y(endpoint.boundary);
            if mark_counts.get(&y) == Some(&1) && in_leg(endpoint.boundary) && structural.insert(y) {
                endpoints.push(endpoint);
            }
        }
        let visible = |boundary| in_leg(boundary) && !structural.contains(&boundary_y(boundary));

        let rows: Vec<_> = table.row_cells(function, place, leg)
            .filter_map(|(source, entry, input, output, join_only)| {
                let row = *display_rows.get(&source)?;
                let marked = transitions.get(&source).is_some_and(|changes|
                    changes.iter().any(|change| transition_marks.contains_key(&change.point)));
                if join_only && input.is_none() && !marked && !marks.contains_key(&row) {
                    // The arm exit already represents this edge. Keep
                    // its cell at the structural boundary.
                    return None;
                }
                (input.is_some() || output.is_some() || break_landings.contains_key(&source)
                    || terminal.is_some_and(|(line, _)| line == source) || marked)
                    .then_some((source, row, entry, input, output))
            }).collect();
        for (index, &(source, row, entry, input, output)) in rows.iter().enumerate() {
            if terminal.is_some_and(|(row, _)| source > row) { continue; }
            let mut boundary = marks.get(&row).copied().unwrap_or_else(|| Boundary::at(Continuation, row, 0));
            let mut input = input.map(DrawCell).or_else(|| break_landings.get(&source).copied());
            let output = output.map(DrawCell);
            let changes = transitions.get(&source);
            let arm_edge = changes.and_then(|changes| {
                let mut entries = changes.iter().filter(|effect| matches!(effect.boundary, LegBoundary::ArmEntry(_)));
                entries.next().filter(|_| entries.next().is_none())
            });
            let terminal_input = terminal.filter(|(row, _)| *row == source).map(|(_, input)| input.map(DrawCell));
            let anchored = changes
                .filter(|_| terminal_input.is_none() || arm_edge.is_some())
                .and_then(|changes| anchored_row(changes, &transition_marks,
                    arm_edge.and_then(|edge| edge.input).or(entry).map(DrawCell).as_ref(), output.as_ref(), |anchor| {
                        // A proved effect can be stacked on a display row
                        // assigned to another source line. Keep its anchor
                        // inside the adjacent samples on its selected leg.
                        visible(anchor) && (rv_attrs::line_of(anchor.row, &vd.row_lines) == Some(source)
                            || (index == 0 || anchor.row > rows[index - 1].1)
                                && rows.get(index + 1).is_none_or(|next| anchor.row < next.1
                                    || anchor.row == next.1 && scope_releases.contains(&boundary_y(anchor))))
                    })).filter(|anchors| terminal_input.is_none_or(|exit|
                        anchors.len() == 1 && ending_marks.contains(&boundary_y(anchors[0].boundary))
                            && exit.zip(anchors[0].output).is_some_and(|(exit, after)| exit.same_access(&after))));
            if let Some(mut anchored) = anchored {
                let multiple = anchored.len() > 1;
                let first = &mut anchored[0];
                if arm_edge.is_some_and(|edge| return_points.contains(&edge.point))
                    && first.output.is_some_and(|cell| cell.init().has_value() && cell.reference_live() != Some(false))
                {
                    // The diagonal already represents the selected successor.
                    // Show the lender's returned access there when it
                    // stays available through the return mark.
                    first.input = first.output;
                }
                if let Some(arm) = endpoints.first_mut().filter(|arm|
                    matches!(arm.boundary.kind, ArmEntry | LoopEntry)
                        && boundary_y(arm.boundary) < boundary_y(first.boundary))
                {
                    let source_at_fork = rv_attrs::line_of(arm.boundary.row, &vd.row_lines);
                    let entered = arm_edge.and_then(|edge| edge.output).map(DrawCell);
                    if let Some(input) = first.input.filter(|input| input.init().has_value()) {
                        let after = entered.or(first.output);
                        if (arm_edge.is_some() || source_at_fork == Some(source))
                            && after.zip(arm.output).is_some_and(|(after, entry)| after.same_access(&entry))
                        {
                            // Use the selected edge's input when its effect
                            // is drawn below the fork.
                            arm.output = Some(input);
                        }
                    }
                }
                if terminal_input.is_some() {
                    first.boundary.kind = Return;
                    first.output = None;
                    result.arm_end = Some(first.boundary);
                }
                // A reference whose liveness ends on the row's exit edge:
                // the row summary would still show it live past its end.
                let ends_live_reference = first.boundary.kind == LoanEnd
                    && output.is_some_and(|cell| cell.reference_live() == Some(true))
                    && first.output.is_some_and(|cell| cell.reference_live() != Some(true));
                if arm_edge.is_some() || multiple || boundary_y(first.boundary) != boundary_y(boundary) || ends_live_reference {
                    for mut endpoint in anchored {
                        endpoint.source = Some(source);
                        endpoints.push(endpoint);
                    }
                    continue;
                }
            }
            // The selected compiler edge owns an apex. Sample later
            // effects on this same source row only at distinct anchors.
            if !visible(boundary) { continue; }
            if let Some((terminal_row, before_exit)) = terminal {
                if source == terminal_row {
                    let before_exit = before_exit.map(DrawCell);
                    let mark_y = boundary_y(boundary);
                    let below = Boundary { offset: boundary.offset + LINE_SPACE / 2, ..boundary };
                    if marks.contains_key(&row) && !ending_marks.contains(&mark_y) && visible(below)
                        && before_exit.as_ref().is_some_and(|cell|
                            cell.init().has_value() && cell.reference_live() != Some(false))
                    {
                        // The dot is an effect before the control-flow
                        // stop. The terminal input proves the value
                        // displayed in the gap between those two marks.
                        let mut endpoint = Endpoint::row(boundary, input, before_exit, true);
                        endpoint.source = Some(source);
                        endpoints.push(endpoint);
                        boundary = below;
                        input = before_exit;
                    } else {
                        input = input.or(before_exit);
                    }
                    boundary.kind = Return;
                    result.arm_end = Some(boundary);
                    let mut endpoint = Endpoint::new(boundary, input, None);
                    endpoint.source = Some(source);
                    endpoints.push(endpoint);
                    continue;
                }
            }
            if input.is_none() && output.is_none() { continue; }
            if let Some(&cell) = assignment_approaches.get(&boundary_y(boundary))
                .filter(|_| mark_counts.get(&boundary_y(boundary)) == Some(&1))
            {
                input = Some(cell);
            }
            let changed = transitions.get(&source).is_some_and(|effects| effects.iter().any(|effect| effect.changed));
            let mut endpoint = Endpoint::row(boundary, input, output, changed);
            endpoint.source = Some(source);
            endpoint.row_summary = true;
            endpoint.between_rows = !changed && !marks.contains_key(&row);
            endpoint.at_mark = merge_marks.get(&boundary_y(endpoint.boundary)).copied().unwrap_or(false);
            if endpoint.boundary.kind == StorageLive && !rap.is_member() && !marks.contains_key(&row) {
                result.declarations.push(endpoint.boundary);
            }
            endpoints.push(endpoint);
        }
        // A mark can sit on a row with no observation of its own on this
        // leg (a loop's closing row, where its exits meet). The mark's MIR
        // transition proves both of its sides. It connects the samples
        // around it when they agree with those sides.
        let sampled: BTreeSet<i64> = endpoints.iter().map(|e| boundary_y(e.boundary)).collect();
        let mut bridges = Vec::new();
        for (&point, &anchor) in &transition_marks {
            let y = boundary_y(anchor);
            if !visible(anchor) || sampled.contains(&y) { continue; }
            let (SegmentPoint::Edge { from, .. } | SegmentPoint::After(from)) = point else { continue };
            let (Some(before), Some(after)) = (at(SegmentPoint::Before(from)), at(point)) else { continue };
            if before.same_access(&after) { continue; }
            let previous = endpoints.iter().filter(|e| boundary_y(e.boundary) < y).max_by_key(|e| boundary_y(e.boundary));
            let next = endpoints.iter().filter(|e| boundary_y(e.boundary) > y).min_by_key(|e| boundary_y(e.boundary));
            if previous.and_then(|e| e.output).is_some_and(|out| out.same_access(&before))
                && next.and_then(|e| e.input).is_some_and(|input| input.same_access(&after))
            {
                let mut endpoint = Endpoint::row(anchor, Some(before), Some(after), true);
                endpoint.source = rv_attrs::line_of(anchor.row, &vd.row_lines);
                bridges.push(endpoint);
            }
        }
        endpoints.extend(bridges);
        // A later operand of a short-circuit condition need not run.
        // Only extend a missing approach for a place already present at
        // the pictured fork, before the alternative edges are selected.
        let fork_value = leg.last().and_then(|&arm| table.row_plan_fork(function, place, arm)).map(DrawCell)
            .filter(|cell| cell.init() == Init::Own && cell.reference_live() != Some(false));
        // An arm entrance can be pictured above the decision's display
        // row. Its row exit then repeats the successor observation without
        // a row input. A bound return on this leg confirms that the
        // lender was installed before the test and survives the release.
        if let Some(entry) = endpoints.first().filter(|e| e.boundary.kind == ArmEntry)
            .and_then(|e| e.output).filter(|cell| cell.init().has_value()
                && fork_value.is_some_and(|fork| fork.same_place(cell))) {
            if let Some(first) = endpoints[structural_count..].iter_mut().min_by_key(|e| boundary_y(e.boundary)) {
                if first.input.is_none() && first.output.is_some_and(|cell| cell.same_access(&entry))
                    && !marks.values().any(|mark| boundary_y(*mark) < boundary_y(first.boundary))
                    && return_points.iter().any(|point| {
                        let SegmentPoint::Edge { from, .. } = *point else { return false };
                        let Some(before) = at(SegmentPoint::Before(from)) else { return false };
                        let Some(after) = at(*point) else { return false };
                        transition_marks.get(point).is_some_and(|mark| boundary_y(*mark) >= boundary_y(first.boundary))
                            && before.init().has_value() && before.same_place(&entry) && after.same_access(&entry)
                            && before.loans().len() > after.loans().len()
                            && after.loans().iter().all(|loan| before.loans().iter().any(|prior| prior.loan == loan.loan))
                    }) {
                    first.input = Some(entry);
                    first.boundary.kind = Continuation;
                }
            }
        }
        if let Some((mark, edge_row, before, after)) = entry_release {
            let y = boundary_y(mark);
            let previous = endpoints.iter().filter(|e| boundary_y(e.boundary) < y)
                .max_by_key(|e| boundary_y(e.boundary));
            let marked = endpoints[structural_count..].iter().find(|e| boundary_y(e.boundary) == y);
            // The first row on a compressed decision may have only an exit
            // snapshot. It repeats the selected edge; its missing input is
            // not a new receipt of this place.
            let first_row = endpoints[structural_count..].iter().min_by_key(|e| boundary_y(e.boundary));
            let missing_approach = first_row.is_some_and(|e| e.input.is_none() &&
                boundary_y(e.boundary) <= y && e.output.is_some_and(|out| out.same_access(&after)));
            let connected = !missing_approach && previous.and_then(|e| e.output).zip(marked.and_then(|e| e.input))
                .is_some_and(|(left, right)| left.same_access(&right) && right.same_access(&before));
            let already_sampled = rv_attrs::line_of(mark.row, &vd.row_lines) == Some(edge_row)
                || marks.values().any(|other| boundary_y(*other) < y);
            let stops_reference = before.reference_live() == Some(true) && after.reference_live() == Some(false);
            let extends_fork = fork_value.is_some_and(|fork| fork.same_place(&before)) && (missing_approach || stops_reference);
            if !connected && (!already_sampled || extends_fork)
                && !endpoints[..structural_count].iter().any(|e| {
                let pos = boundary_y(e.boundary);
                start < pos && (pos < y || pos == y && e.boundary.kind != ArmExit)
            }) {
                // The successor's snapshots already describe the completed
                // release. Use the selected edge up to its drawn mark,
                // including an arm exit that shares the release's row.
                endpoints[0].output = Some(before);
                if let Some(exit) = endpoints[..structural_count].iter_mut().find(|e|
                    e.boundary.kind == ArmExit && boundary_y(e.boundary) == y) {
                    exit.input = Some(before);
                }
                let rows = endpoints.split_off(structural_count);
                endpoints.extend(rows.into_iter().filter(|e| boundary_y(e.boundary) > y));
                let storage_ends = history.iter().enumerate().any(|(i, (_, event))|
                    matches!(event, Event::RefGoOutOfScope { .. } | Event::OwnerGoOutOfScope { .. })
                        && boundary_y(event_anchor(history, i, Continuation)) == y);
                let output = (!storage_ends).then_some(after);
                let mut endpoint = Endpoint::row(mark, Some(before), output, true);
                endpoint.source = rv_attrs::line_of(mark.row, &vd.row_lines);
                endpoints.push(endpoint);
            }
        }
        if let Some((arm, rest)) = endpoints.split_first_mut().filter(|(first, _)|
            matches!(first.boundary.kind, ArmEntry | LoopEntry))
        {
            let source = |endpoint: &Endpoint<'_>| endpoint.source.or_else(||
                vd.row_lines.get(endpoint.boundary.row).copied().flatten());
            if let Some(first) = rest.iter().min_by_key(|endpoint| boundary_y(endpoint.boundary))
                .filter(|first| boundary_y(arm.boundary) < boundary_y(first.boundary))
            {
                let continuation = source(arm).zip(source(first)).and_then(|rows| edges.get(&rows));
                if let Some(&cell) = continuation.filter(|cell| first.input.is_some_and(|input| input.same_access(cell))) {
                    // A test can run on this leg before the decision
                    // that commits to its body. Use the forward edge's
                    // observation for the approach to that test.
                    arm.output = Some(cell);
                }
            }
        }
        for endpoint in &endpoints[structural_count..] {
            result.record_endpoint(endpoint);
        }
        for endpoint in &endpoints[..structural_count] {
            result.note_reference_exit(endpoint.boundary, endpoint.output.as_ref());
        }
    }

    for endpoint in &mut endpoints {
        if endpoint.source.is_none() {
            endpoint.source = vd.row_lines.get(endpoint.boundary.row).copied().flatten();
        }
    }
    endpoints.sort_by_key(|endpoint| boundary_y(endpoint.boundary));
    // A source row can be observed on only one side of the column: a
    // closing brace that only jumps reach, the edge of a loop, a row whose
    // code runs on its exit edges. With no effect or mark on that row, the
    // neighbouring observation supplies the other side when both agree:
    // nothing on the row changes the place. The neighbour must itself be
    // anchored (a row observed on one side only, code no path reaches at
    // runtime, starts nothing) and must not move, drop or end the place,
    // and no mark may lie between them.
    let quiet = |left: &Endpoint<'_>, right: &Endpoint<'_>| !left.disconnects && !right.disconnects
        && !leaving_marks.contains(&boundary_y(left.boundary))
        && mark_counts.range(boundary_y(left.boundary) + 1..boundary_y(right.boundary)).next().is_none();
    let mut supplied = Vec::new();
    for i in 1..endpoints.len() {
        // The stroke reaching the left row must itself be connected.
        let reached = i >= 2 && endpoints[i - 2].output.zip(endpoints[i - 1].input)
            .is_some_and(|(a, b)| a.same_access(&b));
        let (left, right) = endpoints.split_at_mut(i);
        let left = left.last_mut().unwrap();
        let right = &mut right[0];
        if left.between_rows && left.output.is_none()
            && (right.boundary.kind == LoopExit || reached && quiet(left, right))
            && left.input.zip(right.input).is_some_and(|(a, b)| a.same_access(&b)) {
            left.output = right.input;
        }
        let entered = left.boundary.kind == LoopEntry || in_loop && left.boundary.kind == ArmEntry;
        if right.between_rows && right.input.is_none()
            && left.output.zip(right.output).is_some_and(|(a, b)| a.same_access(&b))
        {
            if entered {
                right.input = left.output;
            } else if (left.input.is_some() || !left.between_rows) && quiet(left, right) {
                right.input = left.output;
                supplied.push(i);
            }
        }
    }
    // A supplied row only carries the line on: where nothing continues
    // from it, it would end the stroke on a row with no dot.
    for &i in supplied.iter().rev() {
        let continues = endpoints.get(i + 1).is_some_and(|next| next.input.zip(endpoints[i].output)
            .is_some_and(|(a, b)| a.same_access(&b)));
        if !continues {
            endpoints[i].input = None;
        }
    }
    let sole_reference_slot = |cell: &DrawCell<'_>| -> bool {
        !leg.is_empty() && rap.is_ref() && function.is_some_and(|function|
            cell.fact().is_ok_and(|cell| table.sole_reference_slot(function, cell)))
    };
    let cleanup_edges: BTreeMap<_, _> = function.filter(|_| !cleanup_inputs.is_empty()).into_iter()
        .flat_map(|function| table.row_plan_continuations(function, place, leg, true))
        .map(|(from, to, cell)| ((from, to), DrawCell(cell))).collect();
    for endpoint in &mut endpoints {
        endpoint.ending = leaving_marks.contains(&boundary_y(endpoint.boundary));
    }
    let mark_ys: BTreeSet<i64> = mark_counts.keys().copied().collect();
    result.sweep(endpoints, leg, sole_reference_slot, &fork_ranges, &edges, &mark_ys, |rows, start, end, out, input| {
        let edge = cleanup_edges.get(&rows)?;
        let cleanup = cleanup_inputs.get(&end)?;
        (input.same_access(cleanup) && cleanup.same_access(edge) && out.same_place(edge)
            && ending_marks.range(start..end).next().is_none()).then_some(*edge)
    });
    result.declarations.retain(|declaration| result.intervals.iter()
        .any(|interval| boundary_y(interval.from) == boundary_y(*declaration)));
    result
}

impl<'a> RowPlan<'a> {
    fn record_endpoint(&mut self, endpoint: &Endpoint<'_>) {
        let boundary = endpoint.boundary;
        self.note_reference_exit(boundary, endpoint.output.as_ref());
        if matches!(boundary.kind, BoundaryKind::Return | BoundaryKind::Move |
            BoundaryKind::StorageDead | BoundaryKind::LoanEnd)
        {
            self.stops.push(boundary);
        }
    }

    fn note_reference_exit(&mut self, boundary: Boundary, output: Option<&DrawCell<'_>>) {
        if output.is_some_and(|cell|
            matches!(cell.init(), Init::Own | Init::Partly) && cell.reference_live() == Some(false))
        {
            self.dead_reference_rows.push(boundary);
        }
    }

    fn sweep(&mut self, mut endpoints: Vec<Endpoint<'a>>, leg: &Leg,
        sole_reference_slot: impl Fn(&DrawCell<'_>) -> bool, forks: &[(i64, i64)],
        edges: &BTreeMap<(usize, usize), DrawCell<'a>>, mark_ys: &BTreeSet<i64>,
        cleanup_approach: impl Fn((usize, usize), i64, i64, DrawCell<'a>, DrawCell<'a>) -> Option<DrawCell<'a>>,
    ) {
        // A selected forward edge can skip a display row that has a
        // snapshot on only one side. Use that edge through the padding
        // if the two ends and all existing samples agree. A pictured
        // effect or a structural boundary owns its own observation.
        let mut by_source = BTreeMap::<_, (usize, usize)>::new();
        for (i, endpoint) in endpoints.iter().enumerate() {
            if let Some(source) = endpoint.source {
                by_source.entry(source).and_modify(|range| range.1 = i).or_insert((i, i));
            }
        }
        for (&(from, to), &cell) in edges {
            let Some((&(_, first), &(last, _))) = by_source.get(&from).zip(by_source.get(&to)) else { continue; };
            // One source row can exit a condition with different values.
            // On a selected arm, the edge into the next observation is
            // more precise than the summary of every exit from that row.
            // An exact effect (including a stacked mark) owns its output.
            if !leg.is_empty() && first + 1 == last && endpoints[first].row_summary
                && matches!(endpoints[first].boundary.kind, BoundaryKind::Transition | BoundaryKind::Continuation)
                && cell.init() == Init::Own
                && endpoints[first].output.is_some_and(|out|
                    out.init() == Init::Maybe && out.same_place(&cell))
                && endpoints[last].input.is_some_and(|input| input.same_access(&cell))
            {
                endpoints[first].output = Some(cell);
            }
            if first + 1 >= last
                || !endpoints[first].output.is_some_and(|out| out.same_access(&cell))
                || !endpoints[last].input.is_some_and(|input| input.same_access(&cell))
            {
                continue;
            }
            let padding = &mut endpoints[first + 1..last];
            if padding.iter().all(|sample| sample.between_rows
                && (sample.boundary.kind == BoundaryKind::Continuation
                    || sample.boundary.kind == BoundaryKind::Receipt && sample.input.is_none())
                && sample.input.iter().chain(&sample.output).all(|seen| seen.same_access(&cell)))
            {
                for sample in padding {
                    sample.input.get_or_insert(cell);
                    sample.output.get_or_insert(cell);
                    sample.boundary.kind = BoundaryKind::Continuation;
                }
            }
        }
        let mut former_holder = None;
        for pair in endpoints.windows(2) {
            let [left, right] = pair else { unreachable!() };
            for seen in left.input.iter().chain(&left.output) {
                if let Ok(cell) = seen.fact() {
                    if cell.init != Init::Own {
                        former_holder = None;
                    } else if !cell.holds.is_empty() {
                        former_holder = cell.local.filter(|_| sole_reference_slot(seen));
                    }
                }
            }
            let (start, end) = (boundary_y(left.boundary), boundary_y(right.boundary));
            if left.disconnects || start >= end || forks.iter().any(|&(fork, join)| start < join && fork < end) {
                continue;
            }
            let rows = left.source.zip(right.source);
            let edge = rows.and_then(|rows| edges.get(&rows)).copied().filter(|cell| {
                !matches!(left.boundary.kind, BoundaryKind::Return | BoundaryKind::StorageDead)
                    && left.output.or(right.input).is_some_and(|out| out.same_access(cell))
            });
            let refinement = (|| {
                let (out, input) = left.output.zip(right.input)?;
                if out.init() != Init::Maybe || !matches!(left.boundary.kind, BoundaryKind::Transition | BoundaryKind::Continuation)
                    || forks.iter().any(|&(_, join)| join == start)
                { return None; }
                // The selected cleanup route can extend an established
                // lifeline. Its later input cannot start a new lifeline
                // in the middle of the column.
                self.intervals.last().filter(|previous| boundary_y(previous.to) == start
                    && previous.input.same_place(&out))?;
                cleanup_approach(rows?, start, end, out, input)
            })();
            let output = refinement.as_ref().or(left.output.as_ref()).or(edge.as_ref());
            match (output, refinement.as_ref().or(edge.as_ref()).or(right.input.as_ref())) {
                (Some(out), Some(input)) if out.same_access(input) => {
                    let reference_ended = out.reference_live() == Some(false)
                        && out.fact().is_ok_and(|cell| cell.init == Init::Own && cell.local.is_some()
                            && cell.local == former_holder);
                    if let Some(previous) = self.intervals.last_mut().filter(|previous| {
                        (leg.is_empty() || left.between_rows) && left.boundary.kind == BoundaryKind::Continuation
                            && boundary_y(previous.to) == start
                            && !previous.from.checked_only
                            && previous.reference_ended == reference_ended
                            && self.cells[previous.cell.0].same_interval(out)
                    }) {
                        previous.to = right.boundary;
                        previous.input = *input;
                    } else {
                        let cell = CellId(self.cells.len());
                        self.cells.push(*out);
                        self.intervals.push(Interval {
                            from: left.boundary, to: right.boundary, cell, input: *input, reference_ended,
                            carrier: None,
                        });
                    }
                }
                // Several paths merge at a marked row (a loop's closing
                // row, where it can exit). The path drawn into the mark
                // keeps its own value; the weaker merged state starts at
                // the mark that explains it.
                // The same holds for a fork: its input is observed after
                // the decision row's own evaluation (a scrutinee borrow, a
                // condition's call), whose marks sit on the fork. Up to
                // that row the place keeps the previous row's exit.
                (Some(out), Some(input)) if !left.ending && out.same_place(input)
                    && !matches!(left.boundary.kind, BoundaryKind::ArmEntry | BoundaryKind::LoopEntry)
                    && mark_ys.range(start + 1..end).next().is_none()
                    && (right.at_mark && matches!(out.init(), Init::Own | Init::Partly) && input.init() == Init::Maybe
                        || right.boundary.kind == BoundaryKind::Fork && out.init().has_value()
                            && out.init() == input.init() && out.reference_live() == input.reference_live()) =>
                {
                    if let Some(previous) = self.intervals.last_mut().filter(|previous|
                        boundary_y(previous.to) == start && !previous.reference_ended
                            && previous.carrier.is_none() && self.cells[previous.cell.0].same_interval(out))
                    {
                        previous.to = right.boundary;
                        previous.input = *out;
                    } else {
                        let cell = CellId(self.cells.len());
                        self.cells.push(*out);
                        self.intervals.push(Interval {
                            from: left.boundary, to: right.boundary, cell, input: *out, reference_ended: false,
                            carrier: None,
                        });
                    }
                }
                (None, None) => {}
                (output, input) => {
                    let reason = match (output.is_some(), input.is_some()) {
                        (true, true) => "row exit and next row entry disagree",
                        (true, false) => "no entry cell on this leg at the next row",
                        (false, true) => "no exit cell on this leg at the previous row",
                        (false, false) => unreachable!(),
                    };
                    self.record_gap(leg, left.boundary, right.boundary, reason);
                }
            }
        }
    }

    fn record_gap(&mut self, leg: &Leg, from: Boundary, to: Boundary, reason: &'static str) {
        let kind_guess = if matches!(to.kind, BoundaryKind::Continuation) {
            from.kind
        } else {
            to.kind
        };
        let leg = leg_label(leg);
        self.missing.push(MissingBoundary {
            leg,
            between: (from, to),
            kind_guess,
            reason,
        });
    }

    fn plan_arms(
        &mut self, vd: &'a VisualizationData, column: &Timeline, event: &Event,
        leg: &Leg, fork: Boundary, join: Boundary, in_loop: bool,
    ) {
        use crate::svg_generator::data::BranchType;
        let Event::Branch { branch_history, ty, id, .. } = event else { unreachable!() };
        let is_loop = matches!(ty, BranchType::Loop(..));
        let in_loop = in_loop || is_loop;
        let (entry_kind, exit_kind) = if is_loop {
            (BoundaryKind::LoopEntry, BoundaryKind::LoopExit)
        } else {
            (BoundaryKind::ArmEntry, BoundaryKind::ArmExit)
        };
        let entry = Boundary { kind: entry_kind, ..fork };
        let exit = Boundary { kind: exit_kind, ..join };
        let carrier = self.exhaustion.get(id).map(|connector| connector.kind);
        for (index, arm) in branch_history.iter().enumerate() {
            if arm.imaginary.is_some() { continue; }
            let Some(source) = arm.source else {
                if !arm.e_data.is_empty() {
                    self.missing.push(MissingBoundary {
                        leg: format!("{}/unmapped-{id}-{index}", leg_label(leg)),
                        between: (entry, exit),
                        kind_guess: entry_kind,
                        reason: "the drawn arm has no selected MIR successor",
                    });
                }
                // Nested arms can still have their own compiler identity.
                let mut nested = Self::empty(None);
                for (index, (_, event)) in arm.e_data.iter().enumerate() {
                    let Event::Branch { .. } = event else { continue };
                    let (row, rise) = fork_anchor(&arm.e_data, index);
                    let fork = Boundary::at(BoundaryKind::Fork, row, -rise);
                    let join = join_anchor(vd, column.resource_access_point.hash(), &arm.e_data, event);
                    nested.plan_arms(vd, column, event, leg, fork, join, in_loop);
                }
                self.arms.insert((*id, index), nested);
                continue;
            };
            let mut path = leg.to_vec();
            path.push(source);
            let mut endpoints = vec![Endpoint::new(entry, None, arm_cell(vd, &column.resource_access_point, arm, false))];
            let arm_end = (!arm.diverges).then_some(exit);
            if let Some(exit) = arm_end {
                let rap = &column.resource_access_point;
                let input = arm_cell(vd, rap, arm, true).or_else(|| {
                    // The success leg of a residual fork is its own continuation.
                    let point = residual_continuation(vd, event)?;
                    let function = *vd.fn_source_lines.get(rap.hash())?;
                    vd.state_table.row_plan_cell(function, drawing_column(vd, rap), point).map(DrawCell)
                });
                endpoints.push(Endpoint::new(exit, input, None));
            }
            let mut planned = plan_leg(vd, column, &arm.e_data, &path, endpoints, arm_end, in_loop);
            if let Some(kind) = carrier {
                // The column's own reference is no longer used, but the
                // iterator still holds the loan on this arm until the
                // arm's release, its exit or the join.
                for interval in &mut planned.intervals {
                    let cell = planned.cells[interval.cell.0];
                    if cell.init().has_value() && cell.reference_live() == Some(false) {
                        interval.carrier = Some(kind);
                    }
                }
            }
            if arm.diverges && planned.arm_end.is_none() {
                // The arm leaves the conditional (continue, break or a
                // jump the fact layer records no exit site for). Its last
                // stroke ends on the arm, so it stops there, unless a
                // mark of the column's own end (a move, drop or release)
                // already closes it.
                if let Some(last) = planned.intervals.iter().map(|interval| interval.to)
                    .max_by_key(|&to| boundary_y(to))
                {
                    let y = boundary_y(last);
                    let closed = arm.e_data.iter().enumerate().any(|(k, (_, event))| ends_column(event)
                        && boundary_y(event_anchor(&arm.e_data, k, BoundaryKind::Continuation)) == y);
                    // A nested conditional at or below that point carries
                    // the column on its own arms, which stop for themselves.
                    let nested = arm.e_data.iter().enumerate().any(|(k, (_, event))| {
                        let Event::Branch { .. } = event else { return false };
                        let (row, rise) = fork_anchor(&arm.e_data, k);
                        boundary_y(Boundary::at(BoundaryKind::Fork, row, -rise)) >= y
                    });
                    if !closed && !nested && y > boundary_y(entry) {
                        planned.arm_end = Some(Boundary { kind: BoundaryKind::Return, ..last });
                    }
                }
            }
            self.arms.insert((*id, index), planned);
        }
    }
}

pub(crate) fn leg_label(leg: &Leg) -> String {
    leg.iter()
        .map(|arm| format!("{}:{}", arm.branch.local_id.as_u32(), arm.index))
        .collect::<Vec<_>>()
        .join("/")
}
