//! Project the state table onto each drawn compiler leg.

use super::rv_attrs;
use super::timeline_panel::{event_anchor, fork_anchor, get_y_axis_pos, join_anchor};
use crate::facts::SourceArm;
use crate::facts::schema::{SegmentPoint, SyntheticCell};
use crate::facts::table::{Cell, DrawKey, FunctionStart, Init, RowCell, RowExit, RowPlanColumn, RowTransition};
use crate::svg_generator::data::{BranchData, Event, ResourceAccessPoint, ResourceTy, Timeline, VisualizationData, LINE_SPACE};
use rustc_middle::mir::Location;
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
    pub point: Option<SegmentPoint>,
    pub checked_only: bool,
}

impl Boundary {
    pub(crate) fn at(kind: BoundaryKind, row: usize, offset: i64) -> Self {
        Self { kind, row, offset, point: None, checked_only: false }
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

pub(crate) struct Interval {
    pub from: Boundary,
    pub to: Boundary,
    pub cell: CellId,
    row_exit: Option<RowExit>,
}

impl Interval {
    pub(crate) fn related_cell(
        &self, vd: &VisualizationData, function: FunctionStart, name: &str, leg: &Leg,
    ) -> Option<Cell> {
        let table = &vd.state_table;
        if let Some(exit) = self.row_exit {
            return table.row_plan_exit(function, name, leg, exit).cloned();
        }
        if let Some(point) = self.from.point {
            return table.row_plan_point(function, name, None, point)?.ok().cloned();
        }
        if matches!(self.from.kind, BoundaryKind::ArmEntry | BoundaryKind::LoopEntry) {
            return table.arm_boundary_cell(function, name, *leg.last()?, false).cloned();
        }
        None
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum DrawCell {
    Named(Box<Cell>),
    Synthetic(SyntheticCell),
}

impl DrawCell {
    pub(crate) fn init(&self) -> Init {
        match self {
            Self::Named(cell) => cell.init,
            Self::Synthetic(cell) => cell.init,
        }
    }

    fn from_fact(cell: RowCell<'_>) -> Self {
        match cell {
            Ok(cell) => Self::Named(Box::new(cell.clone())),
            Err(cell) => Self::Synthetic(cell.clone()),
        }
    }

    fn fact(&self) -> RowCell<'_> {
        match self {
            Self::Named(cell) => Ok(cell),
            Self::Synthetic(cell) => Err(cell),
        }
    }

    pub(crate) fn reference_live(&self) -> Option<bool> {
        match self {
            Self::Named(cell) => cell.reference_live(),
            Self::Synthetic(cell) => cell.reference_type.map(|_| !cell.holds.is_empty()),
        }
    }

    fn same_access(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(a), Self::Named(b)) if a.local != b.local => false,
            _ => DrawKey::of(self.fact()) == DrawKey::of(other.fact()),
        }
    }

    fn same_interval(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(a), Self::Named(b)) => {
                // These observations describe the effects at the sample,
                // not the value or its restrictions between samples.
                let mut a = (**a).clone();
                let b = b.as_ref();
                a.reassigned = b.reassigned;
                a.unwind_before_write = b.unwind_before_write;
                a.moved_in_arm = b.moved_in_arm;
                a == *b
            }
            _ => self == other,
        }
    }

    pub(crate) fn state(&self) -> crate::svg_generator::data::State {
        match self {
            Self::Named(cell) => crate::svg_generator::data::display_cell(cell),
            // The storage MIR reserves to receive a temporary is not a
            // source-level binding. Its lifeline starts when it has a value.
            Self::Synthetic(cell) if cell.init == Init::Unassigned => crate::svg_generator::data::State::OutOfScope,
            Self::Synthetic(cell) => crate::svg_generator::data::display_synthetic_cell(cell),
        }
    }
}

pub(crate) struct RowPlan {
    pub intervals: Vec<Interval>,
    cells: Vec<DrawCell>,
    pub stops: Vec<Boundary>,
    pub declarations: Vec<Boundary>,
    dead_reference_rows: Vec<Boundary>,
    missing: Vec<MissingBoundary>,
    pub arms: BTreeMap<(usize, usize), RowPlan>,
    pub arm_end: Option<Boundary>,
}

/// These cells describe the selected successor and its own normal join
/// edges. The join's common continuation (including any later store of
/// the branch result) is a separate boundary on the parent leg.
pub(crate) fn arm_cell(
    vd: &VisualizationData, rap: &ResourceAccessPoint, arm: &BranchData, joining: bool,
) -> Option<DrawCell> {
    if arm.imaginary.is_some() || joining && arm.diverges {
        return None;
    }
    let table = &vd.state_table;
    let function = *vd.fn_source_lines.get(rap.hash())?;
    let source = arm.source?;
    if let Some(place) = vd.row_layout.synthetic_places.get(rap.hash()) {
        return table.synthetic_arm_boundary(function, place, source, joining)
            .cloned().map(DrawCell::Synthetic);
    }
    let cell = table.arm_boundary_cell(function, rap.name(), source, joining).cloned()
        .or_else(|| (joining && arm.e_data.is_empty())
            .then(|| table.implicit_arm_cell(function, rap.name(), source)).flatten())?;
    (cell.local.is_some() && rap.scope_local().is_none_or(|local| cell.local == Some(local)))
        .then(|| DrawCell::Named(Box::new(cell)))
}

struct MissingBoundary {
    leg: String,
    between: (Boundary, Boundary),
    kind_guess: BoundaryKind,
    reason: &'static str,
}

impl RowPlan {
    fn empty(arm_end: Option<Boundary>) -> Self {
        Self {
            intervals: Vec::new(), cells: Vec::new(), stops: Vec::new(),
            declarations: Vec::new(), dead_reference_rows: Vec::new(),
            missing: Vec::new(), arms: BTreeMap::new(), arm_end,
        }
    }

    pub(crate) fn cell(&self, id: CellId) -> &DrawCell {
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

struct Endpoint {
    boundary: Boundary,
    input: Option<DrawCell>,
    output: Option<DrawCell>,
    row_exit: Option<RowExit>,
    source: Option<usize>,
    disconnects: bool,
}

impl Endpoint {
    fn new(boundary: Boundary, input: Option<DrawCell>, output: Option<DrawCell>) -> Self {
        Self {
            boundary,
            input,
            output,
            row_exit: None,
            source: None,
            disconnects: false,
        }
    }

    fn row(mut boundary: Boundary, input: Option<DrawCell>, output: Option<DrawCell>, changed: bool) -> Self {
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
fn anchored_row(
    transitions: &[RowTransition<'_>], marks: &BTreeMap<SegmentPoint, Boundary>,
    input: Option<&DrawCell>, output: Option<&DrawCell>, visible: impl Fn(Boundary) -> bool,
) -> Option<Vec<Endpoint>> {
    let inactive = |cell: Option<&DrawCell>| cell.is_none_or(|cell|
        cell.init() == Init::Unassigned || cell.reference_live() == Some(false));
    let same = |a: Option<&DrawCell>, b: Option<&DrawCell>| {
        inactive(a) && inactive(b) || a.zip(b).is_some_and(|(a, b)| a.same_access(b))
    };
    let occurrence = |point| match point {
        SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. } => at,
    };
    let mut result: Vec<Endpoint> = Vec::new();
    for change in transitions.chunk_by(|a, b| occurrence(a.point) == occurrence(b.point)) {
        // Two different outgoing sides of one effect require different
        // observations. Only merge snapshots that agree on this leg.
        let first = &change[0];
        let (before, after) = (first.input.map(DrawCell::from_fact), first.output.map(DrawCell::from_fact));
        if !change.iter().all(|other| other.input == first.input && other.output == first.output) {
            return None;
        }
        let mut anchors = change.iter().filter_map(|effect|
            marks.get(&effect.point).map(|&mark| Boundary { point: Some(effect.point), ..mark }));
        let Some(anchor) = anchors.next() else {
            if inactive(before.as_ref()) && inactive(after.as_ref()) { continue; }
            return None;
        };
        let y = boundary_y(anchor);
        if !visible(anchor) || !anchors.all(|other| boundary_y(other) == y) {
            return None;
        }
        if let Some(previous) = result.last_mut() {
            if boundary_y(previous.boundary) > y || !same(previous.output.as_ref(), before.as_ref()) {
                return None;
            }
            if boundary_y(previous.boundary) == y {
                *previous = Endpoint::row(anchor, previous.input.take(), after, true);
                continue;
            }
        }
        result.push(Endpoint::row(anchor, before, after, true));
    }
    let first = result.first()?;
    let last = result.last()?;
    (same(input, first.input.as_ref()) && same(output, last.output.as_ref())).then_some(result)
}

pub(crate) fn plan(vd: &VisualizationData, column: &Timeline) -> RowPlan {
    plan_leg(vd, column, &column.history, &[], Vec::new(), None)
}

fn plan_leg(
    vd: &VisualizationData,
    column: &Timeline,
    history: &[(usize, Event)],
    leg: &Leg,
    mut endpoints: Vec<Endpoint>,
    arm_end: Option<Boundary>,
) -> RowPlan {
    use BoundaryKind::*;

    let mut result = RowPlan::empty(arm_end);
    let rap = &column.resource_access_point;
    let hash = rap.hash();
    let function = vd.fn_source_lines.get(hash).copied();
    let table = &vd.state_table;
    let place = RowPlanColumn {
        name: rap.name(),
        local: rap.scope_local(),
        synthetic: vd.row_layout.synthetic_places.get(hash),
    };
    let named = |cell: &Cell| {
        (cell.local.is_some() && place.local.is_none_or(|local| cell.local == Some(local)))
            .then(|| DrawCell::Named(Box::new(cell.clone())))
    };
    let at = |point| table.row_plan_cell(function?, place, point).map(DrawCell::from_fact);

    let display_rows: BTreeMap<_, _> = vd.row_lines.iter().enumerate()
        .filter_map(|(row, source)| Some(((*source)?, row))).collect();
    let mut marks = BTreeMap::new();
    let mut ending_marks = BTreeSet::new();
    let mut transition_marks = BTreeMap::new();
    let mut conflicting_marks = BTreeSet::new();
    let mut edges = BTreeMap::new();
    let mut fork_ranges = Vec::new();
    for (index, (_, event)) in history.iter().enumerate() {
        let Event::Branch { branch_history, join, .. } = event else {
            let anchor = event_anchor(history, index, Continuation);
            marks.insert(anchor.row, anchor);
            if ends_column(event) {
                ending_marks.insert(boundary_y(anchor));
            }
            let id = event.get_id();
            let layout = &vd.row_layout;
            let reference_end = layout.direct_reference_ends.get(&id).filter(|end|
                matches!(event, Event::StaticDie { .. } | Event::MutableDie { .. } | Event::RefDie { .. })
                    && place.local.is_none_or(|local| end.slot.local == local)
                    && end.definition.at != end.end.at)
                .and_then(|end| Some(SegmentPoint::Edge { from: end.end.at, to: end.end.successor? }));
            let point = reference_end.or_else(|| layout.segment_points.get(&id).copied())
                .or_else(|| layout.direct_moves.get(&id).map(|(_, point)| *point))
                .or_else(|| layout.direct_receipts.get(&id).copied())
                .or_else(|| layout.scope_ends.get(&id)?.normal_occurrence.map(SegmentPoint::After));
            if let Some(point) = point {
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
        let entry = function.zip(source).and_then(|(function, source)| {
            if let Some(place) = place.synthetic {
                return table.synthetic_branch_entry(function, place, source).cloned().map(DrawCell::Synthetic);
            }
            named(table.branch_entry_cell(function, rap.name(), source.branch)?)
        });
        let store = join.as_ref().and_then(|join| join.change.result_store).map(SegmentPoint::After);
        let joined = if let Some(store) = store {
            at(store)
        } else if let Some(place) = place.synthetic {
            function.zip(source).and_then(|(function, source)| table.synthetic_join_cell(function, place, source))
                .cloned().map(DrawCell::Synthetic)
        } else {
            join.as_ref().and_then(|join| named(&join.cell))
        };
        let (fork_row, rise) = fork_anchor(history, index);
        let fork = Boundary::at(Fork, fork_row, -rise);
        let checked_only = join.as_ref().is_some_and(|join| join.checked_only);
        let join = Boundary { point: store, checked_only, ..join_anchor(vd, hash, history, event) };
        fork_ranges.push((boundary_y(fork), boundary_y(join)));
        let mut endpoint = Endpoint::new(fork, entry, None);
        endpoint.disconnects = true;
        endpoints.push(endpoint);
        endpoints.push(Endpoint::new(join, None, joined));
        result.plan_arms(vd, column, event, leg, fork, join);
    }
    transition_marks.retain(|point, _| !conflicting_marks.contains(point));

    if let Some(function) = function {
        for (from, to, cell) in table.row_plan_continuations(function, place, leg) {
            edges.insert((from, to), DrawCell::from_fact(cell));
        }
        let mut transitions = BTreeMap::<_, Vec<_>>::new();
        for transition in table.transitions(function, place, leg) {
            transitions.entry(transition.row).or_default().push(transition);
        }
        let structural: BTreeSet<_> = endpoints.iter().map(|endpoint| {
            result.note_reference_exit(endpoint.boundary, endpoint.output.as_ref());
            boundary_y(endpoint.boundary)
        }).collect();
        let start = endpoints.iter().find(|endpoint| matches!(endpoint.boundary.kind, Entry | ArmEntry | LoopEntry))
            .map_or(i64::MIN, |endpoint| boundary_y(endpoint.boundary));
        let end = arm_end.map_or(i64::MAX, boundary_y);
        let terminal = (!leg.is_empty() && arm_end.is_none())
            .then(|| table.arm_terminal(function, place, leg)).flatten();
        let visible = |boundary| {
            let y = boundary_y(boundary);
            y >= start && y <= end && !structural.contains(&y)
                && !fork_ranges.iter().any(|&(fork, join)| fork < y && y < join)
        };

        for (source, input, output) in table.row_cells(function, place, leg) {
            if terminal.is_some_and(|(row, _, _)| source > row) { continue; }
            let Some(&row) = display_rows.get(&source) else { continue };
            let mut boundary = marks.get(&row).copied().unwrap_or_else(|| Boundary::at(Continuation, row, 0));
            let mut input = input.map(DrawCell::from_fact);
            let (row_exit, output) = output.map_or((None, None), |(exit, cell)|
                (Some(exit), Some(DrawCell::from_fact(cell))));
            let anchored = transitions.get(&source)
                .filter(|_| terminal.is_none_or(|(row, _, _)| row != source))
                .and_then(|changes| anchored_row(changes, &transition_marks,
                    input.as_ref(), output.as_ref(), |anchor| {
                        visible(anchor) && rv_attrs::line_of(anchor.row, &vd.row_lines) == Some(source)
                    }))
                .filter(|ends| ends.len() > 1 || boundary_y(ends[0].boundary) != boundary_y(boundary));
            if let Some(anchored) = anchored {
                for mut endpoint in anchored {
                    endpoint.source = Some(source);
                    result.record_endpoint(&endpoint);
                    endpoints.push(endpoint);
                }
                continue;
            }
            // The selected compiler edge owns an apex. Sample later
            // effects on this same source row only at distinct anchors.
            if !visible(boundary) { continue; }
            if let Some((terminal_row, point, before_exit)) = terminal {
                if source == terminal_row {
                    let before_exit = before_exit.map(DrawCell::from_fact);
                    let mark_y = boundary_y(boundary);
                    let below = Boundary { offset: boundary.offset + LINE_SPACE / 2, ..boundary };
                    if marks.contains_key(&row) && !ending_marks.contains(&mark_y) && visible(below)
                        && before_exit.as_ref().is_some_and(|cell|
                            cell.init().has_value() && cell.reference_live() != Some(false))
                    {
                        // The dot is an effect before the control-flow
                        // stop. The terminal input proves the value
                        // displayed in the gap between those two marks.
                        let mut endpoint = Endpoint::row(boundary, input, before_exit.clone(), true);
                        endpoint.boundary.point = point;
                        endpoint.source = Some(source);
                        result.record_endpoint(&endpoint);
                        endpoints.push(endpoint);
                        boundary = below;
                        input = before_exit;
                    } else {
                        input = input.or(before_exit);
                    }
                    boundary.kind = Return;
                    boundary.point = point;
                    result.arm_end = Some(boundary);
                    let mut endpoint = Endpoint::new(boundary, input, None);
                    endpoint.source = Some(source);
                    result.record_endpoint(&endpoint);
                    endpoints.push(endpoint);
                    continue;
                }
            }
            if input.is_none() && output.is_none() { continue; }
            let mut endpoint = Endpoint::row(boundary, input, output, transitions.contains_key(&source));
            endpoint.row_exit = row_exit;
            endpoint.source = Some(source);
            result.record_endpoint(&endpoint);
            if endpoint.boundary.kind == StorageLive && !rap.is_member() && !marks.contains_key(&row) {
                result.declarations.push(endpoint.boundary);
            }
            endpoints.push(endpoint);
        }
    }

    for endpoint in &mut endpoints {
        if endpoint.source.is_none() {
            endpoint.source = vd.row_lines.get(endpoint.boundary.row).copied().flatten();
        }
    }
    endpoints.sort_by_key(|endpoint| boundary_y(endpoint.boundary));
    result.sweep(endpoints, leg, &fork_ranges, &edges);
    result.declarations.retain(|declaration| result.intervals.iter()
        .any(|interval| boundary_y(interval.from) == boundary_y(*declaration)));
    result
}

impl RowPlan {
    fn record_endpoint(&mut self, endpoint: &Endpoint) {
        let boundary = endpoint.boundary;
        self.note_reference_exit(boundary, endpoint.output.as_ref());
        if matches!(boundary.kind, BoundaryKind::Return | BoundaryKind::Move |
            BoundaryKind::StorageDead | BoundaryKind::LoanEnd)
        {
            self.stops.push(boundary);
        }
    }

    fn note_reference_exit(&mut self, boundary: Boundary, output: Option<&DrawCell>) {
        if output.is_some_and(|cell|
            matches!(cell.init(), Init::Own | Init::Partly) && cell.reference_live() == Some(false))
        {
            self.dead_reference_rows.push(boundary);
        }
    }

    fn sweep(&mut self, endpoints: Vec<Endpoint>, leg: &Leg, forks: &[(i64, i64)],
        edges: &BTreeMap<(usize, usize), DrawCell>,
    ) {
        for pair in endpoints.windows(2) {
            let [left, right] = pair else { unreachable!() };
            let (start, end) = (boundary_y(left.boundary), boundary_y(right.boundary));
            if left.disconnects || start >= end || forks.iter().any(|&(fork, join)| start < join && fork < end) {
                continue;
            }
            let rows = left.source.zip(right.source);
            let edge = rows.and_then(|rows| edges.get(&rows)).filter(|edge| {
                // The incoming row may combine this edge with other
                // arrivals. For the stroke up to that row, use the state
                // of this edge when its own source confirms it.
                !matches!(left.boundary.kind, BoundaryKind::Return | BoundaryKind::StorageDead)
                    && match (&left.output, &right.input) {
                        (Some(cell), _) | (None, Some(cell)) => cell.same_access(edge),
                        (None, None) => false,
                    }
            });
            match (left.output.as_ref().or(edge), edge.or(right.input.as_ref())) {
                (Some(out), Some(input)) if out.same_access(input) => {
                    if let Some(previous) = self.intervals.last_mut().filter(|previous| {
                        left.boundary.kind == BoundaryKind::Continuation
                            && boundary_y(previous.to) == start
                            && !previous.from.checked_only
                            && self.cells[previous.cell.0].same_interval(out)
                    }) {
                        previous.to = right.boundary;
                    } else {
                        let cell = CellId(self.cells.len());
                        self.cells.push(out.clone());
                        let row_exit = if left.output.is_none() {
                            rows.map(|(from, to)| RowExit::Continuation { from, to })
                        } else {
                            left.row_exit
                        };
                        self.intervals.push(Interval { from: left.boundary, to: right.boundary, cell, row_exit });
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
        &mut self, vd: &VisualizationData, column: &Timeline, event: &Event,
        leg: &Leg, fork: Boundary, join: Boundary,
    ) {
        use crate::svg_generator::data::BranchType;
        let Event::Branch { branch_history, ty, id, .. } = event else { unreachable!() };
        let (entry_kind, exit_kind) = if matches!(ty, BranchType::Loop(..)) {
            (BoundaryKind::LoopEntry, BoundaryKind::LoopExit)
        } else {
            (BoundaryKind::ArmEntry, BoundaryKind::ArmExit)
        };
        let entry = Boundary { kind: entry_kind, ..fork };
        let exit = Boundary { kind: exit_kind, ..join };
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
                    nested.plan_arms(vd, column, event, leg, fork, join);
                }
                self.arms.insert((*id, index), nested);
                continue;
            };
            let mut path = leg.to_vec();
            path.push(source);
            let mut endpoints = vec![Endpoint::new(entry, None, arm_cell(vd, &column.resource_access_point, arm, false))];
            let arm_end = (!arm.diverges).then_some(exit);
            if let Some(exit) = arm_end {
                endpoints.push(Endpoint::new(exit, arm_cell(vd, &column.resource_access_point, arm, true), None));
            }
            let planned = plan_leg(vd, column, &arm.e_data, &path, endpoints, arm_end);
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
