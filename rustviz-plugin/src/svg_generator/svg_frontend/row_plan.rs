//! Project compiler boundaries onto a column. A stroke needs the same place
//! state leaving its first boundary and entering its second boundary.

use super::timeline_panel::{event_dot_y, fork_anchor, get_y_axis_pos, join_anchor};
use crate::facts::SourceArm;
use crate::facts::schema::{RowPlanEffectKind, SegmentPoint, SyntheticCell, TempValue};
use crate::facts::table::{Cell, Init, same_arm_path};
use crate::svg_generator::data::{BranchData, Event, ResourceAccessPoint, ResourceTy, Timeline, VisualizationData};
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
    LoanStart,
    LoanEnd,
    Drop,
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
}

impl Boundary {
    pub(crate) fn at(kind: BoundaryKind, row: usize, offset: i64) -> Self {
        Self {
            kind,
            row,
            offset,
            point: None,
        }
    }

    fn at_point(mut self, point: Option<SegmentPoint>) -> Self {
        self.point = point;
        self
    }

    pub(crate) fn stops_value(self) -> bool {
        matches!(
            self.kind,
            BoundaryKind::Move
                | BoundaryKind::Drop
                | BoundaryKind::StorageDead
                | BoundaryKind::Return
        )
    }
}

pub(crate) fn boundary_y(boundary: Boundary) -> i64 {
    get_y_axis_pos(boundary.row) + boundary.offset
}

#[derive(Clone, Copy)]
pub(crate) struct CellId(usize);

pub(crate) struct Interval {
    pub from: Boundary,
    pub to: Boundary,
    pub cell: CellId,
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

    fn bears_restriction(&self, loan: usize) -> bool {
        let lent = match self {
            Self::Named(cell) => &cell.lent,
            Self::Synthetic(cell) => &cell.lent,
        };
        lent.iter().any(|lent| lent.loan == loan)
    }

    fn same_access(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(a), Self::Named(b)) => {
                a.local == b.local
                    && a.init == b.init
                    && a.parts == b.parts
                    && a.unnamed_maybe == b.unnamed_maybe
                    && a.reference_type == b.reference_type
                    && a.borrowck_maybe == b.borrowck_maybe
                    && a.may_lend == b.may_lend
                    && a.lent
                        .iter()
                        .map(|loan| (loan.loan, loan.kind))
                        .eq(b.lent.iter().map(|loan| (loan.loan, loan.kind)))
            }
            (Self::Synthetic(a), Self::Synthetic(b)) => a == b,
            _ => false,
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
            Self::Synthetic(cell) => crate::svg_generator::data::display_synthetic_cell(cell),
        }
    }
}

pub(crate) struct RowPlan {
    pub intervals: Vec<Interval>,
    cells: Vec<DrawCell>,
    pub stops: Vec<Boundary>,
    pub declarations: Vec<Boundary>,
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
            declarations: Vec::new(), missing: Vec::new(), arms: BTreeMap::new(), arm_end,
        }
    }

    pub(crate) fn cell(&self, id: CellId) -> &DrawCell {
        &self.cells[id.0]
    }

    pub(crate) fn cell_key(hash: u64, id: CellId) -> String {
        format!("{hash}:{}", id.0)
    }

    pub(crate) fn missing_mark(&self, hash: u64, name: &str, leg: &str, boundary: Boundary, out: &mut String) {
        let column = super::rv_attrs::escape(name);
        let row = boundary.row;
        let y = boundary_y(boundary);
        let _ = writeln!(
            out,
            "<metadata data-rv-missing-boundary=\"DisplayMark\" data-hash=\"{hash}\" data-rv-column=\"{column}\" data-rv-leg=\"{leg}\" data-rv-between=\"{row}:{y}..{row}:{y}\" data-rv-reason=\"no mark or incident stroke at the endpoint\"/>"
        );
    }

    pub(crate) fn diagnostics(&self, hash: u64, x: i64, name: &str, leg: &str, out: &mut String) {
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
                "<metadata data-rv-missing-boundary=\"{kind_guess:?}\" data-hash=\"{hash}\" data-rv-column=\"{column}\" data-rv-leg=\"{leg}\" data-rv-between=\"{}:{}..{}:{}\" data-rv-reason=\"{reason}\"/>",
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
    disconnects: bool,
}

impl Endpoint {
    fn new(boundary: Boundary, input: Option<DrawCell>, output: Option<DrawCell>) -> Self {
        Self {
            boundary,
            input,
            output,
            disconnects: false,
        }
    }
}

fn before(point: SegmentPoint) -> SegmentPoint {
    match point {
        SegmentPoint::Before(at)
        | SegmentPoint::After(at)
        | SegmentPoint::Edge { from: at, .. } => SegmentPoint::Before(at),
    }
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
    let mut result = RowPlan::empty(arm_end);
    let rap = &column.resource_access_point;
    let hash = rap.hash();
    let function = vd.fn_source_lines.get(hash).copied();
    let table = &vd.state_table;
    let layout = &vd.row_layout;
    let synthetic = layout.synthetic_places.get(hash);
    let local = rap.scope_local();
    let named = |cell: &Cell| {
        (cell.local.is_some() && (local.is_none() || cell.local == local))
            .then(|| DrawCell::Named(Box::new(cell.clone())))
    };
    let on_leg = |point| {
        leg.is_empty() || function.and_then(|function| table.row_plan_path(function, point))
            .is_some_and(|path| same_arm_path(path, leg))
    };
    let at = |point| {
        let function = function?;
        if !on_leg(point) { return None; }
        match table.row_plan_point(function, rap.name(), synthetic, point)? {
            Ok(cell) => named(cell),
            Err(cell) => Some(DrawCell::Synthetic(cell.clone())),
        }
    };

    // All rows here are display coordinates. The event IDs and compiler
    // places select the facts regardless of where the marks were stacked.
    let mut fork_ranges = Vec::new();
    for (index, (row, event)) in history.iter().enumerate() {
        use BoundaryKind::*;
        if let Event::Branch {
            split_point,
            merge_point,
            branch_history,
            join,
            ..
        } = event
        {
            let source = branch_history.iter().find_map(|arm| arm.source);
            let entry = function.zip(source).and_then(|(function, source)| {
                if let Some(place) = synthetic {
                    return table
                        .synthetic_branch_entry(function, place, source)
                        .cloned()
                        .map(DrawCell::Synthetic);
                }
                named(table.branch_entry_cell(function, rap.name(), source.branch)?)
            });
            let store = join.as_ref().and_then(|join| join.change.result_store).map(SegmentPoint::After);
            let joined = if let Some(store) = store {
                at(store)
            } else if let Some(place) = synthetic {
                function
                    .zip(source)
                    .and_then(|(function, source)| {
                        table.synthetic_join_cell(function, place, source)
                    })
                    .cloned()
                    .map(DrawCell::Synthetic)
            } else {
                join.as_ref().and_then(|join| named(&join.cell))
            };
            let (fork_row, rise) = fork_anchor(history, index);
            let fork = Boundary::at(Fork, fork_row, -rise);
            let join = join_anchor(vd, hash, history, *split_point, *merge_point).at_point(store);
            fork_ranges.push((boundary_y(fork), boundary_y(join)));
            let mut endpoint = Endpoint::new(fork, entry, None);
            endpoint.disconnects = true;
            endpoints.push(endpoint);
            endpoints.push(Endpoint::new(join, None, joined));
            result.plan_arms(vd, column, event, leg, fork, join);
            continue;
        }
        let id = match event {
            Event::RefDie { id, .. } => *id,
            _ => event.get_id(),
        };
        let marked_local = match event {
            Event::OwnerGoOutOfScope { ro, .. } => ro.scope_local(),
            Event::RefGoOutOfScope { local, .. } => *local,
            Event::RefDie { is, .. } => is.extract_rap().and_then(|rap| rap.scope_local()),
            _ => event.boundary_place().and_then(|p| p.scope_local()),
        };
        let shown_local = synthetic.map(|p| p.local).or(marked_local).or(local);
        // A mark can lack an exact point or refer to an ambiguous set of
        // occurrences. It still bounds the drawing. Its unproved sides
        // leave a gap instead of allowing a stroke through the mark.
        let point = vd.mark_point(event).filter(|&point| on_leg(point));
        let (kind, input, output) = match event {
            Event::InitRefParam { .. }
            | Event::Acquire {
                from: ResourceTy::Caller,
                ..
            } => (Entry, None, Some(SegmentPoint::Before(Location::START))),
            Event::Acquire { .. }
            | Event::Copy { .. }
            | Event::StaticBorrow { .. }
            | Event::MutableBorrow { .. } => (Receipt, point.map(before), point),
            Event::Move { .. } if event.is_box_payload_move() && point.is_none() => continue,
            Event::Move { .. } => (Move, point.map(before), point),
            Event::StaticLend { .. } | Event::MutableLend { .. } => {
                let point = point.or_else(|| layout.plan_loan_starts.get(&id).copied().filter(|&p| on_leg(p)));
                (LoanStart, point.map(before), point)
            }
            Event::StaticReacquire { .. } | Event::MutableReacquire { .. } => {
                let point = layout.plan_loan_ends.get(&id).copied().filter(|&p| on_leg(p)).or(point);
                (LoanEnd, point.map(before), point)
            }
            Event::StaticDie { .. } | Event::MutableDie { .. } | Event::RefDie { .. } => {
                let input = layout
                    .reference_stops
                    .get(&id)
                    .filter(|&&(local, _)| Some(local) == shown_local)
                    .map(|&(_, at)| SegmentPoint::Before(at))
                    .or_else(|| {
                        let end = layout.direct_reference_ends.get(&id)?;
                        (Some(end.local) == shown_local).then_some(if end.store == end.at {
                            SegmentPoint::After(end.at)
                        } else {
                            SegmentPoint::Before(end.at)
                        })
                    });
                let projected = layout.projected_reference_ends.get(&id)
                    .filter(|&&(local, _)| Some(local) == shown_local)
                    .map(|&(_, point)| point);
                (LoanEnd, input.or(projected).or_else(|| point.map(before)), None)
            }
            Event::OwnerGoOutOfScope { .. } | Event::RefGoOutOfScope { .. } => {
                let end = layout.scope_ends.get(&id);
                let terminal = layout.terminal_scope_points.get(&id).copied();
                let temporary_drop = layout.direct_temporary_ends.get(&id)
                    .filter(|end| Some(end.local) == shown_local)
                    .map(|end| SegmentPoint::Before(end.at));
                let kind = if terminal.is_some() {
                    Return
                } else if temporary_drop.is_some() || end.is_some_and(|end| matches!(end.effect,
                    crate::facts::ScopeDrop::Empty) || end.effect.runs()) {
                    Drop
                } else {
                    StorageDead
                };
                (kind, terminal.or_else(|| end?.input()).or(temporary_drop), None)
            }
            Event::TemporaryDrop { id, .. } => {
                let point = layout.direct_temporary_ends.get(id).and_then(|end| {
                    let (function, place) = function.zip(synthetic)?;
                    if end.local != place.local {
                        return None;
                    }
                    let point = SegmentPoint::Before(end.at);
                    let cell = table
                        .row_plan_point(function, rap.name(), Some(place), point)?
                        .err()?;
                    if end
                        .continuing_loan
                        .is_some_and(|loan| cell.lent.iter().any(|lent| lent.loan == loan))
                        || table
                            .synthetic_cleanup_inputs(function, place, end.at)
                            .is_some_and(|inputs| {
                                inputs.values().any(|leg| {
                                    leg.before != *cell
                                        || leg.after.init.has_value()
                                        || !matches!(
                                            leg.remainder.value,
                                            TempValue::Whole | TempValue::Remaining
                                        )
                                })
                            })
                    {
                        return None;
                    }
                    Some(point)
                });
                (Drop, point, None)
            }
            Event::OwnerDropAtReassign {
                id, skipped: false, ..
            } => {
                let drop = layout
                    .assignment_stores
                    .get(id)
                    .filter(|store| function.is_some_and(|function| function.body == store.body))
                    .and_then(|store| store.drop)
                    .map(SegmentPoint::Before);
                (
                    Drop,
                    drop.or_else(|| layout.segment_points.get(id).copied().map(before)),
                    None,
                )
            }
            Event::LoopExitMove { definite: true, .. } => (Move, point.map(before), point),
            _ => continue,
        };
        let boundary = Boundary::at(
            kind,
            *row,
            event_dot_y(history, index) - get_y_axis_pos(*row),
        )
        .at_point(output.or(input));
        let at_mark = |point| match on_leg(point).then(|| table.row_plan_point(function?, rap.name(), synthetic, point)).flatten()? {
            Ok(cell) if cell.local.is_some() && shown_local.is_none_or(|local| cell.local == Some(local)) =>
                Some(DrawCell::Named(Box::new(cell.clone()))),
            Err(cell) if marked_local.is_none() || marked_local == shown_local =>
                Some(DrawCell::Synthetic(cell.clone())),
            _ => None,
        };
        let input = input.and_then(at_mark);
        let output = output.and_then(at_mark);
        let direct = layout
            .direct_loan_boundaries
            .get(&id)
            .filter(|boundary| Some(boundary.local) == shown_local);
        let output = output.filter(|cell| {
            direct.is_none_or(|loan| {
                let matching_loan = match cell {
                    DrawCell::Named(cell) => &cell.lent,
                    DrawCell::Synthetic(cell) => &cell.lent,
                }
                .iter()
                .any(|lent| lent.loan == loan.loan && lent.kind == loan.kind);
                kind != LoanStart && !matching_loan || kind == LoanStart && matching_loan
            })
        });
        if boundary.stops_value()
            && input.as_ref().is_some_and(|cell| cell.init().has_value())
            && output.as_ref().is_none_or(|cell| !cell.init().has_value())
        {
            result.stops.push(boundary);
        }
        endpoints.push(Endpoint::new(boundary, input, output));
    }

    if let Some(function) = function.filter(|_| leg.is_empty() && synthetic.is_none()) {
        for child in vd.timelines.values() {
            let member = &child.resource_access_point;
            if !member.is_member()
                || member.scope_local() != local
                || member.hash() == hash
                || vd
                    .fn_source_lines
                    .get(member.hash())
                    .is_none_or(|owner| owner.body != function.body)
                || !table.is_within(function, member.name(), rap.name())
            {
                continue;
            }
            for (index, (row, event)) in child.history.iter().enumerate() {
                let kind = match event {
                    Event::Acquire { .. }
                    | Event::Copy { .. }
                    | Event::StaticBorrow { .. }
                    | Event::MutableBorrow { .. } => BoundaryKind::Receipt,
                    Event::Move { .. } => BoundaryKind::Move,
                    Event::StaticLend { .. } | Event::MutableLend { .. } => BoundaryKind::LoanStart,
                    Event::StaticReacquire { .. } | Event::MutableReacquire { .. } => {
                        BoundaryKind::LoanEnd
                    }
                    _ => continue,
                };
                let Some(point) = vd.mark_point(event) else {
                    continue;
                };
                let input = at(before(point));
                let output = at(point);
                if input == output {
                    continue;
                }
                let boundary = Boundary::at(
                    kind,
                    *row,
                    event_dot_y(&child.history, index) - get_y_axis_pos(*row),
                )
                .at_point(Some(point));
                let y = boundary_y(boundary);
                if endpoints.iter().any(|endpoint| {
                    endpoint.boundary.point == Some(point) || boundary_y(endpoint.boundary) == y
                }) || fork_ranges.iter().any(|&(fork, join)| fork < y && y < join)
                {
                    continue;
                }
                endpoints.push(Endpoint::new(boundary, input, output));
            }
        }
    }

    let display_rows: BTreeMap<_, _> = vd.row_lines.iter().enumerate()
        .filter_map(|(row, source)| Some(((*source)?, row)))
        .collect();
    if !leg.is_empty() && arm_end.is_none() {
        if let Some((source, point)) = function.and_then(|function| table.arm_terminal(function, leg)) {
            if let Some(&row) = display_rows.get(&source) {
                let terminal = Boundary::at(BoundaryKind::Return, row, 0).at_point(Some(point));
                let y = boundary_y(terminal);
                // If an effect is drawn here (including a scope end or
                // the move of the result), its mark is the endpoint.
                if endpoints.iter().all(|anchor| boundary_y(anchor.boundary) < y) {
                    if let Some(cell) = at(point).filter(|cell| cell.init().has_value()) {
                        endpoints.push(Endpoint::new(terminal, Some(cell), None));
                        result.arm_end = Some(terminal);
                        result.stops.push(terminal);
                    }
                }
            }
        }
    }
    if let Some(function) = function {
        let mut effects = BTreeMap::<_, Option<Endpoint>>::new();
        for effect in table.row_plan_effects(function).iter().filter(|effect| same_arm_path(&effect.leg, leg)) {
            let Some(&row) = display_rows.get(&effect.row) else { continue };
            let kind = match effect.kind {
                RowPlanEffectKind::LoanStart(_) => BoundaryKind::LoanStart,
                RowPlanEffectKind::LoanEnd(_) => BoundaryKind::LoanEnd,
                RowPlanEffectKind::Drop(ref place) if synthetic.map_or_else(
                    || place.projection.is_empty() && Some(place.local) == local, |shown|
                        shown.local == place.local && shown.projection.starts_with(&place.projection)
                ) => BoundaryKind::Drop,
                RowPlanEffectKind::StorageDead(ending)
                    if synthetic.map(|place| place.local).or(local) == Some(ending) =>
                    BoundaryKind::StorageDead,
                _ => continue,
            };
            let input_point = before(effect.point);
            let boundary = Boundary::at(kind, row, 0).at_point(Some(effect.point));
            let y = boundary_y(boundary);
            // Without a selected mark, an effect can use its own source
            // row only where there's no layout ordering to resolve.
            if vd.row_lines.get(row + 1) == Some(&None)
                || endpoints.iter().any(|endpoint| {
                    boundary_y(endpoint.boundary) == y
                        || endpoint.boundary.point.is_some_and(|point|
                            before(point) == input_point)
                })
                || fork_ranges.iter().any(|&(fork, join)| fork <= y && y <= join)
            {
                continue;
            }
            let mut input = at(input_point);
            let mut output = at(effect.point);
            let restricted = |cell: &Option<DrawCell>, loan| {
                cell.as_ref().is_some_and(|cell| cell.bears_restriction(loan))
            };
            if let RowPlanEffectKind::LoanEnd(loan) = effect.kind {
                // This effect has no selected mark within the row. The
                // strokes on either side describe the row's entry and exit.
                let cells = if leg.is_empty() {
                    table.trunk_row_cells(function, effect.row, rap.name())
                } else {
                    table.arm_row_cells(function, effect.row, rap.name(), leg)
                };
                if let Some((entry, exit)) = cells.filter(|_| synthetic.is_none())
                    .and_then(|(entry, exit)| named(entry).zip(named(exit)))
                {
                    if entry.bears_restriction(loan) && !exit.bears_restriction(loan)
                        && restricted(&input, loan) && !restricted(&output, loan)
                    {
                        input = Some(entry);
                        output = Some(exit);
                    }
                }
            }
            let stops = input.as_ref().is_some_and(|cell| cell.init().has_value())
                && output.as_ref().is_none_or(|cell| !cell.init().has_value());
            let changes = match effect.kind {
                RowPlanEffectKind::LoanStart(loan) =>
                    !restricted(&input, loan) && restricted(&output, loan),
                RowPlanEffectKind::LoanEnd(loan) =>
                    restricted(&input, loan) && !restricted(&output, loan),
                _ => stops,
            };
            if changes {
                effects.entry(row)
                    .and_modify(|slot| {
                        if slot.as_ref().is_some_and(|existing| existing.boundary.point != boundary.point) {
                            *slot = None;
                        }
                    })
                    .or_insert_with(|| Some(Endpoint::new(boundary, input, output)));
            }
        }
        for endpoint in effects.into_values().flatten() {
            if endpoint.boundary.stops_value() {
                result.stops.push(endpoint.boundary);
            }
            endpoints.push(endpoint);
        }
    }

    if let Some(function) = function {
        if let Some(local) = local.filter(|_| leg.is_empty() && !rap.is_member()) {
            for &(source, at_point) in table.trunk_storage_entries(function, local) {
                let Some(&row) = display_rows.get(&source) else {
                    continue;
                };
                let point = SegmentPoint::After(at_point);
                let boundary =
                    Boundary::at(BoundaryKind::StorageLive, row, 0).at_point(Some(point));
                let y = boundary_y(boundary);
                if endpoints
                    .iter()
                    .any(|endpoint| boundary_y(endpoint.boundary) == y)
                    || fork_ranges
                        .iter()
                        .any(|&(fork, join)| fork <= y && y < join)
                {
                    continue;
                }
                if let Some(cell) = at(point).filter(|cell| cell.init() == Init::Unassigned) {
                    result.declarations.push(boundary);
                    endpoints.push(Endpoint::new(boundary, None, Some(cell)));
                }
            }
        }
        let marks: BTreeSet<_> = endpoints
            .iter()
            .map(|endpoint| boundary_y(endpoint.boundary))
            .collect();
        type Sides = (Option<Option<DrawCell>>, Option<Option<DrawCell>>);
        let mut checkpoints = BTreeMap::<usize, Sides>::new();
        let mut edge_cell = |row, y, incoming, cell: &DrawCell| {
            if marks.contains(&y) {
                return;
            }
            let (input, output) = checkpoints.entry(row).or_default();
            let side = if incoming { input } else { output };
            match side {
                None => *side = Some(Some(cell.clone())),
                Some(previous) if previous.as_ref() != Some(cell) => *previous = None,
                _ => {}
            }
        };
        let continuations = if leg.is_empty() {
            table.trunk_continuations(function, rap.name(), synthetic).collect()
        } else {
            table.arm_continuations(function, rap.name(), synthetic, leg)
        };
        for (from, to, fact) in continuations {
            let cell = match fact {
                Ok(cell) => {
                    let Some(cell) = named(cell) else { continue };
                    cell
                }
                Err(cell) => DrawCell::Synthetic(cell.clone()),
            };
            let Some((&from, &to)) = display_rows.get(&from).zip(display_rows.get(&to)) else {
                continue;
            };
            let top = boundary_y(Boundary::at(BoundaryKind::Continuation, from, 0));
            let bottom = boundary_y(Boundary::at(BoundaryKind::Continuation, to, 0));
            if top >= bottom
                || marks
                    .range((
                        std::ops::Bound::Excluded(top),
                        std::ops::Bound::Excluded(bottom),
                    ))
                    .next()
                    .is_some()
                || fork_ranges
                    .iter()
                    .any(|&(fork, join)| top < join && bottom > fork)
            {
                continue;
            }
            edge_cell(from, top, false, &cell);
            edge_cell(to, bottom, true, &cell);
        }
        for (row, (mut input, mut output)) in checkpoints {
            let passage = || {
                if synthetic.is_some() || vd.row_lines.get(row + 1) == Some(&None) {
                    return None;
                }
                let source = vd.row_lines[row]?;
                let (entry, exit) = if leg.is_empty() {
                    table.trunk_row_cells(function, source, rap.name())
                } else {
                    table.arm_row_cells(function, source, rap.name(), leg)
                }?;
                named(entry).zip(named(exit)).filter(|(entry, exit)| entry.same_interval(exit))
            };
            if let Some((entry, exit)) = passage() {
                match (&input, &output) {
                    (None, Some(Some(edge))) if edge.same_interval(&entry) => input = Some(Some(entry)),
                    (Some(Some(edge)), None) if edge.same_interval(&exit) => output = Some(Some(exit)),
                    _ => {}
                }
            }
            let boundary = Boundary::at(BoundaryKind::Continuation, row, 0);
            endpoints.push(Endpoint::new(boundary, input.flatten(), output.flatten()));
        }
    }

    endpoints.sort_by_key(|endpoint| boundary_y(endpoint.boundary));
    // Continuation samples constrain the interval between effects. A
    // sample with only one edge must not split a proven interval in two.
    let marks: Vec<_> = endpoints.iter().enumerate()
        .filter_map(|(index, endpoint)| (endpoint.boundary.kind != BoundaryKind::Continuation).then_some(index))
        .collect();
    let mut redundant = BTreeSet::new();
    for pair in marks.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let Some((output, input)) = endpoints[left].output.as_ref().zip(endpoints[right].input.as_ref()) else {
            continue;
        };
        let samples = &endpoints[left + 1..right];
        if output.same_interval(input) && samples.iter().all(|sample| {
            sample.input.iter().chain(&sample.output).all(|cell| output.same_interval(cell))
        }) {
            redundant.extend(left + 1..right);
        }
    }
    let endpoints = endpoints.into_iter().enumerate()
        .filter_map(|(index, endpoint)| (!redundant.contains(&index)).then_some(endpoint))
        .collect();
    result.sweep(endpoints, leg, &fork_ranges);
    if let Some(function) = function {
        let mut conflicts = Vec::new();
        result.intervals.retain(|interval| {
            let cell = &result.cells[interval.cell.0];
            let from = interval.from;
            let to = interval.to;
            // Rows strictly between the end coordinates were crossed by
            // the stroke. Their own exact exits must permit its claim.
            let mismatch = (from.row..to.row).any(|row| {
                // An inserted subrow can be between several effects of
                // the same statement. The full exit is below them.
                if vd.row_lines.get(row + 1) == Some(&None) {
                    return false;
                }
                let Some(source) = vd.row_lines.get(row).copied().flatten() else {
                    return false;
                };
                let exit = if leg.is_empty() {
                    table.row_exit(function, rap.name(), synthetic, source)
                } else {
                    table.arm_row_exit(function, source, rap.name(), leg, synthetic)
                };
                let Some(exit) = exit else {
                    return false;
                };
                let other = match exit {
                    Ok(other) => named(other),
                    Err(other) => Some(DrawCell::Synthetic(other.clone())),
                };
                other.is_some_and(|other| !cell.same_access(&other))
            });
            if mismatch {
                conflicts.push((from, to));
            }
            !mismatch
        });
        for (from, to) in conflicts {
            result.record_gap(leg, from, to, "intermediate row exit differs from the interval");
        }
    }

    result.declarations.retain(|declaration| {
        result
            .intervals
            .iter()
            .any(|interval| boundary_y(interval.from) == boundary_y(*declaration))
    });
    result
}

impl RowPlan {
    fn sweep(&mut self, endpoints: Vec<Endpoint>, leg: &Leg, forks: &[(i64, i64)]) {
        // Several operations can have one dot. The incoming cell is the
        // first operation's input and the outgoing cell is the last's output.
        let mut previous: Option<&Endpoint> = None;
        for group in endpoints.chunk_by(|a, b| boundary_y(a.boundary) == boundary_y(b.boundary)) {
            let first = &group[0];
            if let Some(last) = previous.filter(|last| !last.disconnects) {
                let (start, end) = (boundary_y(last.boundary), boundary_y(first.boundary));
                if forks.iter().any(|&(fork, join)| start < join && fork < end) {
                    previous = group.last();
                    continue;
                }
                match (&last.output, &first.input) {
                    (Some(out), Some(input)) if out.same_interval(input) => {
                        if let Some(previous) = self.intervals.last_mut().filter(|previous| {
                            last.boundary.kind == BoundaryKind::Continuation
                                && boundary_y(previous.to) == boundary_y(last.boundary)
                                && self.cells[previous.cell.0] == *out
                        }) {
                            previous.to = first.boundary;
                        } else {
                            let cell = CellId(self.cells.len());
                            self.cells.push(out.clone());
                            self.intervals.push(Interval {
                                from: last.boundary,
                                to: first.boundary,
                                cell,
                            });
                        }
                    }
                    (None, None)
                        if last.boundary.point.is_none() && first.boundary.point.is_none() => {}
                    (output, input) => {
                        let reason = match (output.is_some(), input.is_some()) {
                            (true, true) => "incoming and outgoing cells disagree",
                            (true, false) => "no incoming cell at the next boundary",
                            (false, true) => "no outgoing cell at the previous boundary",
                            (false, false) => "neither adjacent boundary has a cell for this side",
                        };
                        self.record_gap(leg, last.boundary, first.boundary, reason);
                    }
                }
            }
            previous = group.last();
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
                    let Event::Branch { split_point, merge_point, .. } = event else { continue };
                    let (row, rise) = fork_anchor(&arm.e_data, index);
                    let fork = Boundary::at(BoundaryKind::Fork, row, -rise);
                    let join = join_anchor(vd, column.resource_access_point.hash(), &arm.e_data, *split_point, *merge_point);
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
