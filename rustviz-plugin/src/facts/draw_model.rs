//! Single-source drawing model, built in shadow (round A1 of
//! `docs/rustviz3/single-source-drawing.md`).
//!
//! For each function, place and control-flow leg, the model lists the
//! maximal intervals of constant drawn state, the boundaries between them
//! (every fact effect on the place is a boundary, even one that leaves the
//! drawn state unchanged), where the place forks and joins, and the arrows
//! between places. It is computed from the facts alone: the MIR samples on
//! each leg (`LegMap::samples`), the cells at their points (`StateTable`),
//! and the fact effects (`Row::facts`). No walk mark filters it, unlike
//! `StateTable::transitions`, whose `marked` / `receipt` callbacks come
//! from walk events.
//!
//! Nothing draws from the model yet. `RV3_DRAW_MODEL_CENSUS` compares it
//! with the walk's dots (`census`), and reports the fact holes it finds.
use super::legs::{Boundary as LegBoundary, Sample};
use super::table::{DrawKey, FunctionStart, Init, RowCell, RowPlanColumn, StateTable};
use super::{BodyFacts, DropRoute, EndPlace, EndProjection, Ev, Fact, LoanInfo, Occurrence, SegmentPoint, SourceArm, TransientPlace};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{Body, Local, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// Pure rules (unit-tested below).
// ---------------------------------------------------------------------------

/// One maximal run of a constant state over consecutive points of one leg.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Interval<S> {
    /// Rows of the first and last point in the run.
    pub from: usize,
    pub to: usize,
    pub state: S,
}

/// The interval rule: consecutive points with equal states form one
/// interval; a point with no cell (`None`) ends the current interval and
/// starts none. Points must be in leg order.
pub(crate) fn intervals<S: Clone + PartialEq>(points: &[(usize, Option<S>)]) -> Vec<Interval<S>> {
    let mut out: Vec<Interval<S>> = Vec::new();
    let mut open = false;
    for (row, state) in points {
        match state {
            Some(state) if open && out.last().is_some_and(|last| last.state == *state) => {
                out.last_mut().expect("open interval").to = *row;
            }
            Some(state) => {
                out.push(Interval { from: *row, to: *row, state: state.clone() });
                open = true;
            }
            None => open = false,
        }
    }
    out
}

/// Points strictly between two intervals of one leg where the place has no
/// cell: a fact hole when both neighbours hold a value (the place can't
/// vanish mid-leg and come back without an effect).
pub(crate) fn holes<S: Clone + PartialEq>(points: &[(usize, Option<S>)], has_value: impl Fn(&S) -> bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut last_value = false;
    let mut pending = Vec::new();
    for (row, state) in points {
        match state {
            None => if last_value { pending.push(*row) },
            Some(state) => {
                if has_value(state) { out.append(&mut pending); } else { pending.clear(); }
                last_value = has_value(state);
            }
        }
    }
    out.dedup();
    out
}

/// The fork rule, per place: a place that exists when the branch is
/// entered forks there iff one of its boundaries lies strictly inside the
/// branch (on a leg through one of its arms), or its cells at the arms'
/// exits differ. A place bound inside an arm lives on that arm only and
/// never forks.
pub(crate) fn forks<B: PartialEq, S: PartialEq>(
    branch: &B, on_entry: bool, boundary_legs: &[Vec<B>], arm_exits: &[Option<S>],
) -> bool {
    on_entry && (boundary_legs.iter().any(|leg| leg.contains(branch))
        || arm_exits.windows(2).any(|pair| pair[0] != pair[1]))
}

/// What a student reads off a stroke: whether the place has a value (and
/// how surely), whether part of it is gone, which kinds of loan restrict
/// it, and whether the reference it holds is still in use. Loan ids are not
/// part of it: a new loan of the same kind keeps the same permissions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Permission {
    pub init: &'static str,
    pub partial: bool,
    pub shared: bool,
    pub mutable: bool,
    pub reference_live: Option<bool>,
}

/// How the boundary selection rule classifies one sample on one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Selection {
    /// A fact effect acts on the place here: always a dot.
    Effect,
    /// A MIR statement starts or ends the place's observed cell (a binding,
    /// a storage end): a dot.
    Lifetime,
    /// A MIR statement changes the permission with no fact effect on the
    /// place: a dot, and a fact gap the comparator reports.
    Unexplained,
    /// A change at a leg seam (an arm entry or exit, a join, an observation
    /// with no statement): the fork or join of the place carries it; no dot
    /// of its own.
    Seam,
    /// The DrawKey changes (loan ids, a temporary loan of the same kind)
    /// but the permission does not: no dot, the stroke continues.
    SamePermission,
    /// Nothing changes and nothing acts here.
    Unchanged,
}

impl Selection {
    pub(crate) fn is_dot(self) -> bool {
        matches!(self, Self::Effect | Self::Lifetime | Self::Unexplained)
    }
}

/// The boundary selection rule. `statement`: the sample is a MIR
/// statement's own effect (`Sample::effect`), not a leg seam. Structural
/// boundaries (forks, joins, function entry and exits, shared cleanups) are
/// added separately and are always dots.
pub(crate) fn select(
    input: Option<&Permission>, output: Option<&Permission>, effect: bool, statement: bool, key_changed: bool,
) -> Selection {
    if effect { return Selection::Effect; }
    let changed = match (input, output) {
        (Some(a), Some(b)) => a != b,
        (None, None) => false,
        _ => true,
    };
    match (changed, statement, input.zip(output).is_some()) {
        (true, true, true) => Selection::Unexplained,
        (true, true, false) => Selection::Lifetime,
        (true, false, _) => Selection::Seam,
        (false, _, _) if key_changed => Selection::SamePermission,
        _ => Selection::Unchanged,
    }
}

/// An arrow between two places, from one fact effect.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Arrow {
    Move { from: String, to: String, row: usize },
    Copy { from: String, to: String, row: usize },
    Borrow { lender: String, holder: String, kind: &'static str, row: usize },
    /// A loan's end: the holder that stops carrying it and, for a
    /// `BorrowEnd`, the place it restricted.
    Release { holder: Option<String>, lender: Option<Lender>, loan: usize, row: usize },
    /// A value handed to the caller (`_0`).
    Return { from: String, row: usize },
}

/// The arrow rule: which arrow a fact effect draws, with its holder and
/// lender resolved by `holder` / `lender` (the release rules below).
pub(crate) fn arrow(fact: &Fact, row: usize, holder: impl Fn() -> Option<String>, lender: impl Fn(usize) -> Option<Lender>) -> Option<Arrow> {
    Some(match fact {
        Fact::Move { path, to, .. } if is_return(to) => Arrow::Return { from: path.clone(), row },
        Fact::Move { path, to, .. } => Arrow::Move { from: path.clone(), to: to.clone(), row },
        Fact::Copy { path, to, .. } if is_return(to) => Arrow::Return { from: path.clone(), row },
        Fact::Copy { path, to, .. } => Arrow::Copy { from: path.clone(), to: to.clone(), row },
        Fact::Borrow { lender, holder, kind, .. } => Arrow::Borrow { lender: lender.clone(), holder: holder.clone(), kind, row },
        Fact::BorrowEnd { loan, .. } => Arrow::Release { holder: holder(), lender: lender(*loan), loan: *loan, row },
        Fact::HoldEnd { loan, .. } => Arrow::Release { holder: holder(), lender: None, loan: *loan, row },
        _ => return None,
    })
}

fn is_return(to: &str) -> bool {
    to == "_0" || to == "return" || to == "the caller"
}

/// What a released loan restricted, as the drawing names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Lender {
    /// A parameter's loan, from outside the drawing.
    Caller,
    /// The column of the borrowed place.
    Column(String),
    /// What the reference column points to (`*r`).
    Deref(String),
    /// A `let`-extended temporary, drawn as a `(temporary)` column.
    Temporary(usize),
}

/// The holder side of a release (moved from `end_placement::owner`): the
/// end place's own column, if the drawing has one. A projected end place
/// (`h.r`) is a column only when the facts list it under that name.
pub(crate) fn release_holder(facts: &BodyFacts, place: &EndPlace) -> Option<Local> {
    let holder = Local::from_usize(place.local);
    if !place.projection.is_empty() {
        let slot = TransientPlace { local: holder, projection: place.projection.clone() };
        return facts.projected_columns.get(&(holder, place.name.clone()))
            .is_some_and(|places| places.contains(&slot)).then_some(holder);
    }
    facts.bindings.locals.get(&holder)?;
    Some(holder)
}

/// A call that stores a reference into its mutable receiver
/// (`v.push(x.as_str())`) hands the loan to the receiver. When the loan
/// ends on that call's normal return, the receiver is the holder that stops
/// carrying it (moved from `end_placement::owner`).
pub(crate) fn stored_receiver<'f>(body: &Body<'_>, facts: &'f BodyFacts, loan: usize, occurrence: Occurrence)
    -> Option<&'f EndPlace>
{
    let at = occurrence.at;
    if at != body.terminator_loc(at.block) { return None; }
    let TerminatorKind::Call { target: Some(to), .. } = body[at.block].terminator().kind else { return None };
    if occurrence.successor != Some(to.start_location()) { return None; }
    let receiver = facts.call_relationships.call(at)?.holders.as_ref()?.receiver.as_ref()?;
    receiver.loans.iter().any(|operand| operand.loan == loan && operand.signature_tied
        && receiver.stored_arguments.contains(&operand.argument)).then_some(&receiver.place)
}

/// The MIR place a loan borrows, when its lender is a local (moved from
/// `end_placement::owner`).
pub(crate) fn borrowed_place<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, loan: &LoanInfo,
) -> Option<Place<'tcx>> {
    let local = loan.lender_local?;
    if let Some((_, borrow)) = bwf.borrow_set.location_map().get_index(loan.loan) {
        let place = borrow.borrowed_place();
        if place.local == local { return Some(place); }
    }
    let at = loan.issue?;
    let StatementKind::Assign(assign) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let Rvalue::Ref(_, _, place) = assign.1 else { return None };
    let place = super::resolve_temp_deref(tcx, body, place);
    (place.local == local).then_some(place)
}

/// The lender side of a release (the model's form of
/// `ExprVisitor::release_lender`, by column name rather than walk column):
/// the deepest projected column containing the borrowed place, else the
/// lender's own column, or `*r` for a reborrow through the reference `r`.
pub(crate) fn release_lender<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, loan: &LoanInfo,
) -> Option<Lender> {
    if loan.source == "caller" { return Some(Lender::Caller); }
    let local = loan.lender_local?;
    let borrowed = borrowed_place(tcx, body, bwf, loan);
    if let Some(slot) = borrowed.map(|place| TransientPlace::new(tcx, place)) {
        let mut projected: Vec<(usize, Lender)> = facts.projected_columns.iter().filter(|((root, _), _)| *root == local)
            .flat_map(|((_, column), places)| places.iter().filter_map(|place| {
                let suffix = slot.projection.strip_prefix(place.projection.as_slice())?;
                match suffix {
                    [] => Some((place.projection.len(), Lender::Column(column.clone()))),
                    _ => None,
                }
            })).collect();
        projected.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
        if let Some((_, to)) = projected.first().filter(|(len, _)| projected.get(1).is_none_or(|(next, _)| next != len)) {
            return Some(to.clone());
        }
    }
    let Some(name) = facts.bindings.locals.get(&local) else {
        facts.temporary(local)?.extension.as_ref()?.borrow?;
        return Some(Lender::Temporary(local.index()));
    };
    if body.local_decls[local].ty.is_ref() {
        let place = borrowed?;
        if place.projection.first() == Some(&ProjectionElem::Deref) {
            return Some(Lender::Deref(name.clone()));
        }
        if !place.projection.is_empty() { return None; }
    }
    Some(Lender::Column(name.clone()))
}

// ---------------------------------------------------------------------------
// The model.
// ---------------------------------------------------------------------------

/// A place's drawn state, as the row planner compares it (`DrawKey`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Drawn {
    pub init: &'static str,
    pub partial: bool,
    pub lent: Vec<(usize, &'static str)>,
    pub reference_live: Option<bool>,
}

impl Drawn {
    fn of(cell: RowCell<'_>) -> Self {
        let (init, partial, lent, reference_live) = match cell {
            Ok(cell) => (cell.init, cell.parts.is_some(), &cell.lent, cell.reference_live()),
            Err(cell) => (cell.init, !cell.absent.is_empty() || !cell.maybe_absent.is_empty(), &cell.lent,
                cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty())),
        };
        let init = match init {
            Init::Own => "own", Init::Moved => "moved", Init::Maybe => "maybe",
            Init::Partly => "partly", Init::Unassigned => "unassigned",
        };
        Self { init, partial, lent: lent.iter().map(|l| (l.loan, l.kind)).collect(), reference_live }
    }

    fn has_value(&self) -> bool {
        matches!(self.init, "own" | "maybe" | "partly")
    }

    pub(crate) fn permission(&self) -> Permission {
        Permission {
            init: self.init, partial: self.partial,
            shared: self.lent.iter().any(|(_, kind)| *kind != "mut"),
            mutable: self.lent.iter().any(|(_, kind)| *kind == "mut"),
            reference_live: self.reference_live,
        }
    }
}

impl Permission {
    fn has_value(&self) -> bool {
        matches!(self.init, "own" | "maybe" | "partly")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectKind { Init, Move, Copy, Borrow, BorrowEnd, HoldEnd, Repoint, Drop, ScopeEnd, StorageDead, TempDrop }

impl EffectKind {
    fn of(fact: &Fact) -> Self {
        match fact {
            Fact::Init { .. } => Self::Init,
            Fact::Move { .. } => Self::Move,
            Fact::Copy { .. } => Self::Copy,
            Fact::Borrow { .. } => Self::Borrow,
            Fact::BorrowEnd { .. } => Self::BorrowEnd,
            Fact::HoldEnd { .. } => Self::HoldEnd,
            Fact::Repoint { .. } => Self::Repoint,
            Fact::Drop { .. } => Self::Drop,
            Fact::ScopeEnd { .. } => Self::ScopeEnd,
            Fact::TempDrop { .. } => Self::TempDrop,
        }
    }
}

/// A point on one place's leg where a dot belongs: its drawn state changes,
/// or a fact effect acts on the place there.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelBoundary {
    pub row: usize,
    pub leg: String,
    pub changed: bool,
    pub selection: Selection,
    pub effects: BTreeSet<EffectKind>,
    /// The leg structure the MIR sample sits on (arm entry, exit route, …),
    /// or the structural boundary (fork, join, fn entry and exit, cleanup).
    pub structure: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct PlaceModel {
    pub name: String,
    /// Per leg (`leg_label`), its intervals in leg order.
    pub legs: BTreeMap<String, Vec<Interval<Permission>>>,
    /// How many samples the selection rule put in each class.
    pub selections: BTreeMap<Selection, usize>,
    pub boundaries: Vec<ModelBoundary>,
    /// Branches (by their join row, or `None` with no join) where this
    /// place's own timeline forks.
    pub forks: Vec<Option<usize>>,
    /// Rows where the place has no cell between two cells with a value.
    pub holes: Vec<usize>,
}

/// A fact effect the model does not place, and why.
#[derive(Debug, Serialize)]
pub(crate) struct Unplaced {
    pub kind: EffectKind,
    pub row: usize,
    pub place: String,
    pub reason: &'static str,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Coverage {
    pub effects: usize,
    pub placed: usize,
    /// Effects the drawing never shows by design (unwind routes).
    pub not_drawn: usize,
    pub unplaced: Vec<Unplaced>,
}

#[derive(Debug, Serialize)]
pub(crate) struct BodyModel {
    pub function: String,
    pub first_line: usize,
    pub last_line: usize,
    pub places: BTreeMap<String, PlaceModel>,
    pub arrows: Vec<Arrow>,
    pub coverage: Coverage,
}

pub(crate) fn leg_label(leg: &[SourceArm]) -> String {
    leg.iter().map(|arm| format!("{:?}.{}", arm.branch.local_id, arm.index)).collect::<Vec<_>>().join("/")
}

/// The sample point a fact effect occupies: its edge when it has a
/// successor, else just after its location (the leg census's rule).
fn effect_point(occurrence: Occurrence) -> SegmentPoint {
    occurrence.successor.map_or(SegmentPoint::After(occurrence.at), |to| SegmentPoint::Edge { from: occurrence.at, to })
}

fn structure(boundary: LegBoundary) -> &'static str {
    match boundary {
        LegBoundary::ArmEntry(_) => "arm_entry",
        LegBoundary::ExitRoute(_) => "exit_route",
        LegBoundary::LoopExit(_) => "loop_exit",
        LegBoundary::Row(_) => "row",
        LegBoundary::ArmExit(_) => "arm_exit",
        LegBoundary::Join(_) => "join",
        LegBoundary::Cleanup(_) => "cleanup",
    }
}

/// The places a fact effect acts on, by column name: both ends of a move,
/// copy or borrow, and a release's holder, its end places and its lender.
fn effect_places(facts: &BodyFacts, ev: &Ev) -> Vec<String> {
    let names: Vec<&str> = match &ev.fact {
        Fact::Move { path, to, .. } | Fact::Copy { path, to, .. } => vec![path, to],
        Fact::Init { path, .. } | Fact::Drop { path, .. } | Fact::ScopeEnd { path, .. } => vec![path],
        Fact::Borrow { holder, lender, .. } | Fact::BorrowEnd { holder, lender, .. } => {
            let mut names = vec![holder.as_str(), lender.as_str()];
            names.extend(ev.end_places.iter().map(|place| place.name.as_str()));
            names
        }
        Fact::HoldEnd { holder, .. } | Fact::Repoint { holder, .. } => {
            let mut names = vec![holder.as_str()];
            names.extend(ev.end_places.iter().map(|place| place.name.as_str()));
            names
        }
        Fact::TempDrop { place, .. } => return vec![synthetic_name(place)],
    };
    let mut out: Vec<String> = names.into_iter().filter_map(|name| column_of(facts, name.trim_start_matches('*'))).collect();
    out.sort();
    out.dedup();
    out
}

fn raw_names(ev: &Ev) -> String {
    match &ev.fact {
        Fact::Move { path, to, .. } | Fact::Copy { path, to, .. } => format!("{path}->{to}"),
        Fact::Init { path, .. } | Fact::Drop { path, .. } | Fact::ScopeEnd { path, .. } => path.clone(),
        Fact::Borrow { holder, lender, .. } | Fact::BorrowEnd { holder, lender, .. } => format!("{holder}<-{lender}"),
        Fact::HoldEnd { holder, .. } | Fact::Repoint { holder, .. } => holder.clone(),
        Fact::TempDrop { place, .. } => synthetic_name(place),
    }
}

/// The deepest drawn column containing `name` (`s.r` for `s.r`, `v` for
/// `v[_]`).
fn column_of(facts: &BodyFacts, name: &str) -> Option<String> {
    let mut candidate = name;
    loop {
        if facts.columns.iter().any(|c| c.name == candidate) { return Some(candidate.to_owned()); }
        let cut = candidate.rfind(['.', '['])?;
        candidate = &candidate[..cut];
    }
}

fn synthetic_name(place: &TransientPlace) -> String {
    let mut name = format!("_{}", place.local.index());
    for step in &place.projection {
        match step {
            EndProjection::Deref => name.insert(0, '*'),
            EndProjection::Field(f) => name.push_str(&format!(".{f}")),
            _ => name.push_str("[_]"),
        }
    }
    name
}

impl BodyModel {
    pub(crate) fn build<'tcx>(
        tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts,
        table: &StateTable, function: FunctionStart,
    ) -> Self {
        let samples = &facts.legs.samples;
        // Fact effects, with the samples they occupy.
        let mut by_sample: BTreeMap<usize, Vec<(String, EffectKind)>> = BTreeMap::new();
        // Effects with no sample of their own, at a row: a shared cleanup's
        // inputs (`LegMap::cleanup`, an early exit's drops and storage ends),
        // a parameter's value on entry, and every place still held at a
        // function exit.
        let mut extra: BTreeMap<String, Vec<(usize, EffectKind, &'static str)>> = BTreeMap::new();
        let cleanup_rows = |at: rustc_middle::mir::Location| -> Vec<usize> {
            let mut rows: Vec<usize> = facts.legs.cleanup.get(&at).into_iter().flatten().map(|c| c.row).collect();
            rows.sort_unstable();
            rows.dedup();
            rows
        };
        let mut coverage = Coverage::default();
        let mut arrows = Vec::new();
        let mut sample_of: BTreeMap<SegmentPoint, Vec<usize>> = BTreeMap::new();
        for (index, sample) in samples.iter().enumerate() {
            sample_of.entry(sample.output).or_default().push(index);
        }
        for row in &facts.rows {
            for ev in &row.facts {
                let kind = EffectKind::of(&ev.fact);
                coverage.effects += 1;
                let places = effect_places(facts, ev);
                if ev.drop_route == DropRoute::Unwind {
                    coverage.not_drawn += 1;
                    continue;
                }
                let point = effect_point(ev.occurrence);
                let found = sample_of.get(&point)
                    .or_else(|| sample_of.get(&SegmentPoint::After(ev.occurrence.at)))
                    .or_else(|| sample_of.get(&SegmentPoint::Before(ev.occurrence.at)));
                let cleanup = if found.is_none() { cleanup_rows(ev.occurrence.at) } else { Vec::new() };
                let reason = match (places.is_empty(), found) {
                    (true, _) => Some("no displayed compiler place"),
                    (_, None) if cleanup.is_empty() => Some("no MIR sample at the occurrence"),
                    _ => None,
                };
                if let Some(reason) = reason {
                    coverage.unplaced.push(Unplaced { kind, row: row.line, place: raw_names(ev), reason });
                    continue;
                }
                let Some(found) = found else {
                    coverage.placed += 1;
                    for place in &places {
                        extra.entry(place.clone()).or_default().extend(cleanup.iter().map(|&r| (r, kind, "cleanup")));
                    }
                    continue;
                };
                coverage.placed += 1;
                for &index in found {
                    for place in &places {
                        by_sample.entry(index).or_default().push((place.clone(), kind));
                    }
                }
                let row = samples[found[0]].row;
                let holder = || {
                    ev.end_places.iter().find_map(|place| release_holder(facts, place).map(|_| place.name.clone()))
                        .or_else(|| match ev.fact {
                            Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } =>
                                stored_receiver(body, facts, loan, ev.occurrence).map(|place| place.name.clone()),
                            _ => None,
                        })
                };
                let lender = |loan| facts.loans.iter().find(|info| info.loan == loan)
                    .and_then(|info| release_lender(tcx, body, bwf, facts, info));
                arrows.extend(arrow(&ev.fact, row, holder, lender));
            }
        }
        // A column's storage ending is an effect on it too (`StorageDead`,
        // which the facts list only when drop glue runs).
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::StorageDead(local) = stmt.kind else { continue };
                let Some(name) = facts.bindings.locals.get(&local) else { continue };
                let at = rustc_middle::mir::Location { block, statement_index };
                coverage.effects += 1;
                let cleanup = cleanup_rows(at);
                if sample_of.get(&SegmentPoint::Before(at)).is_none() && !cleanup.is_empty() {
                    coverage.placed += 1;
                    extra.entry(name.clone()).or_default().extend(cleanup.iter().map(|&r| (r, EffectKind::StorageDead, "cleanup")));
                    continue;
                }
                match sample_of.get(&SegmentPoint::Before(at)) {
                    Some(found) => {
                        coverage.placed += 1;
                        for &index in found {
                            by_sample.entry(index).or_default().push((name.clone(), EffectKind::StorageDead));
                        }
                    }
                    None => coverage.unplaced.push(Unplaced {
                        kind: EffectKind::StorageDead, row: 0, place: name.clone(), reason: "no MIR sample at the occurrence",
                    }),
                }
            }
        }
        // The row of each branch's first test: where a place that forks
        // there splits.
        let mut fork_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let span = body.source_info(switch.edge.switch).span.source_callsite();
            let line = tcx.sess.source_map().lookup_char_pos(span.lo()).line;
            match fork_rows.iter_mut().find(|(b, _)| *b == branch) {
                Some((_, row)) => *row = (*row).min(line),
                None => fork_rows.push((branch, line)),
            }
        }
        // Parameters hold their values from the function's first line.
        for arg in body.args_iter() {
            if let Some(name) = facts.bindings.locals.get(&arg) {
                extra.entry(name.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry"));
            }
        }
        // Per place: boundaries, intervals per leg, forks, holes.
        let locals: BTreeMap<&str, BTreeSet<Local>> = facts.columns.iter()
            .fold(BTreeMap::new(), |mut acc, c| { acc.entry(c.name.as_str()).or_insert_with(BTreeSet::new).insert(c.local); acc });
        let mut places = BTreeMap::new();
        for (&name, set) in &locals {
            let column = RowPlanColumn { name, local: None, locals: Some(set), synthetic: None };
            let name: &str = name;
            places.insert(name.to_owned(), Self::place(name, column, samples, &by_sample, &fork_rows, extra.get(name).map_or(&[][..], Vec::as_slice), &facts.legs.terminals, table, function));
        }
        let synthetic: BTreeSet<&TransientPlace> = facts.rows.iter().flat_map(|row| &row.facts)
            .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place), _ => None }).collect();
        for place in synthetic {
            let name = synthetic_name(place);
            let column = RowPlanColumn { name: &name, local: None, locals: None, synthetic: Some(place) };
            let model = Self::place(&name, column, samples, &by_sample, &fork_rows, extra.get(&name).map_or(&[][..], Vec::as_slice), &facts.legs.terminals, table, function);
            places.insert(name, model);
        }
        arrows.sort();
        let rows = facts.rows.iter().map(|row| row.line);
        Self {
            function: tcx.def_path_str(function.body),
            first_line: rows.clone().min().unwrap_or(function.line).min(function.line),
            last_line: rows.max().unwrap_or(function.line),
            places, arrows, coverage,
        }
    }

    fn place(
        name: &str, column: RowPlanColumn<'_>, samples: &[Sample], by_sample: &BTreeMap<usize, Vec<(String, EffectKind)>>,
        fork_rows: &[(rustc_hir::HirId, usize)], extra: &[(usize, EffectKind, &'static str)],
        terminals: &[(usize, Vec<SourceArm>, SegmentPoint)], table: &StateTable, function: FunctionStart,
    ) -> PlaceModel {
        let mut boundaries = Vec::new();
        let mut selections: BTreeMap<Selection, usize> = BTreeMap::new();
        let mut per_leg: BTreeMap<String, Vec<(usize, Option<Permission>)>> = BTreeMap::new();
        let mut boundary_legs: Vec<Vec<rustc_hir::HirId>> = Vec::new();
        // (Branches in first-seen order: `HirId` has no order.)
        let mut branches: Vec<(rustc_hir::HirId, Vec<SourceArm>)> = Vec::new();
        let mut order: Vec<usize> = (0..samples.len()).collect();
        order.sort_by_key(|&i| (samples[i].row, i));
        for index in order {
            let sample = &samples[index];
            for arm in &sample.leg {
                let at = branches.iter().position(|(b, _)| *b == arm.branch).unwrap_or_else(|| {
                    branches.push((arm.branch, Vec::new()));
                    branches.len() - 1
                });
                let arms = &mut branches[at].1;
                if !arms.contains(arm) { arms.push(*arm); }
            }
            let input = table.row_plan_cell(function, column, sample.input);
            let output = table.row_plan_cell(function, column, sample.output);
            let label = leg_label(&sample.leg);
            let (before, after) = (input.map(|i| Drawn::of(i.cell).permission()), output.map(|o| Drawn::of(o.cell).permission()));
            per_leg.entry(label.clone()).or_default().push((sample.row, after.clone()));
            let key_changed = match (input, output) {
                (Some(a), Some(b)) => DrawKey::of(a.cell) != DrawKey::of(b.cell),
                (None, None) => false,
                _ => true,
            };
            let effects: BTreeSet<EffectKind> = by_sample.get(&index).into_iter().flatten()
                .filter(|(place, _)| place == name).map(|(_, kind)| *kind).collect();
            let selection = select(before.as_ref(), after.as_ref(), !effects.is_empty(), sample.effect, key_changed);
            *selections.entry(selection).or_insert(0) += 1;
            if selection.is_dot() {
                boundary_legs.push(sample.leg.iter().map(|arm| arm.branch).collect());
                boundaries.push(ModelBoundary { row: sample.row, leg: label, changed: key_changed, selection, effects, structure: structure(sample.boundary) });
            }
        }
        for &(row, effect, structure) in extra {
            boundaries.push(ModelBoundary { row, leg: String::new(), changed: false, selection: Selection::Effect, effects: BTreeSet::from([effect]), structure });
        }
        // A function exit ends every place that still has a cell there.
        for (row, leg, point) in terminals {
            if let Some(cell) = table.row_plan_cell(function, column, *point) {
                per_leg.entry(leg_label(leg)).or_default().push((*row, Some(Drawn::of(cell.cell).permission())));
                boundaries.push(ModelBoundary { row: *row, leg: leg_label(leg), changed: false, selection: Selection::Effect, effects: BTreeSet::new(), structure: "fn_exit" });
            }
        }
        let mut joins = Vec::new();
        for (branch, arms) in &branches {
            let exits: Vec<Option<Permission>> = arms.iter()
                .map(|arm| table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).permission())).collect();
            // (A place no arm's cells mention isn't in this branch at all.)
            if exits.iter().all(Option::is_none) && !boundary_legs.iter().any(|leg| leg.contains(branch)) { continue; }
            let on_entry = arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
                .is_some_and(|cell| Drawn::of(cell.cell).has_value()));
            if forks(branch, on_entry, &boundary_legs, &exits) {
                let join = table.join_row(function.body, *branch);
                joins.push(join);
                // The fork and join are dots of this place's own.
                let fork = fork_rows.iter().find(|(b, _)| b == branch).map(|(_, row)| *row);
                for (row, structure) in [(fork, "fork"), (join, "join")] {
                    let Some(row) = row else { continue };
                    boundaries.push(ModelBoundary { row, leg: String::new(), changed: false, selection: Selection::Effect, effects: BTreeSet::new(), structure });
                }
            }
        }
        let mut holes = Vec::new();
        let mut legs = BTreeMap::new();
        for (label, points) in per_leg {
            holes.extend(self::holes(&points, Permission::has_value));
            legs.insert(label, intervals(&points));
        }
        holes.sort_unstable();
        holes.dedup();
        PlaceModel { name: name.to_owned(), legs, selections, boundaries, forks: joins, holes }
    }
}

// ---------------------------------------------------------------------------
// The shadow comparator (`RV3_DRAW_MODEL_CENSUS`).
// ---------------------------------------------------------------------------

pub(crate) fn census_enabled() -> bool {
    std::env::var_os("RV3_DRAW_MODEL_CENSUS").is_some()
}

#[derive(Default, Serialize)]
struct Census {
    /// Walk dots on a model place's row with no model boundary there, by
    /// the dot's kinds.
    walk_only: BTreeMap<String, usize>,
    /// Model boundaries with no walk dot, by the boundary's effects (or
    /// "state" for a state change with no effect).
    model_only: BTreeMap<String, usize>,
    matched: usize,
    /// Walk dots on a row where the place has no model cell at all.
    holes_under_walk_dots: usize,
    /// Rows where a place's cell vanishes between two cells with a value.
    fact_holes: usize,
    unplaced: BTreeMap<String, usize>,
    /// Samples per selection class, over every place.
    selections: BTreeMap<Selection, usize>,
    effects: usize,
    placed: usize,
    not_drawn: usize,
    items: Vec<(&'static str, String, usize, String)>,
}

/// Compare the models with the walk's dots in the rendered timeline and
/// print one JSON line to stderr. Rows are source lines; a dot's column is
/// its ID's name without the `#n` of a repeated column.
pub(crate) fn census(models: &[BodyModel], timeline_svg: &str) {
    let mut dots: BTreeMap<(String, usize), BTreeSet<String>> = BTreeMap::new();
    for id in timeline_svg.split("data-rv-id=\"").skip(1).filter_map(|rest| rest.split('"').next()) {
        let Some((column, rest)) = id.split_once("@L") else { continue };
        let Some((row, rest)) = rest.split_once(':') else { continue };
        let Some(kinds) = rest.strip_prefix("dot:") else { continue };
        let Ok(row) = row.parse::<usize>() else { continue };
        let column = column.split_once('#').map_or(column, |(name, _)| name);
        dots.entry((column.to_owned(), row)).or_default().insert(kinds.to_owned());
    }
    let mut out = Census::default();
    for model in models {
        out.effects += model.coverage.effects;
        out.placed += model.coverage.placed;
        out.not_drawn += model.coverage.not_drawn;
        for u in &model.coverage.unplaced {
            *out.unplaced.entry(format!("{:?}: {}", u.kind, u.reason)).or_default() += 1;
            out.items.push(("unplaced", u.place.clone(), u.row, format!("{:?}: {}", u.kind, u.reason)));
        }
        for (name, place) in &model.places {
            for (selection, n) in &place.selections { *out.selections.entry(*selection).or_insert(0) += n; }
            out.fact_holes += place.holes.len();
            for row in &place.holes {
                out.items.push(("fact_hole", name.clone(), *row, String::new()));
            }
            let boundary_rows: BTreeMap<usize, &ModelBoundary> = place.boundaries.iter().map(|b| (b.row, b)).collect();
            let cell_rows: BTreeSet<usize> = place.legs.values().flatten().flat_map(|i| i.from..=i.to)
                .chain(place.boundaries.iter().map(|b| b.row)).collect();
            for ((column, row), kinds) in dots.range((name.clone(), model.first_line)..=(name.clone(), model.last_line)) {
                debug_assert_eq!(column, name);
                let kinds = kinds.iter().cloned().collect::<Vec<_>>().join("|");
                if boundary_rows.contains_key(row) {
                    out.matched += 1;
                } else if !cell_rows.contains(row) {
                    out.holes_under_walk_dots += 1;
                    out.items.push(("hole_under_walk_dot", name.clone(), *row, kinds));
                } else {
                    *out.walk_only.entry(kinds.clone()).or_default() += 1;
                    out.items.push(("walk_only", name.clone(), *row, kinds));
                }
            }
            for (row, boundary) in boundary_rows {
                if dots.contains_key(&(name.clone(), row)) { continue; }
                let kind = if boundary.selection == Selection::Unexplained { "unexplained".to_owned() }
                    else if boundary.effects.is_empty() { boundary.structure.to_owned() }
                    else { boundary.effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>().join("+") };
                *out.model_only.entry(kind.clone()).or_default() += 1;
                out.items.push(("model_only", name.clone(), row, format!("{kind} ({})", boundary.structure)));
            }
        }
    }
    if let Ok(json) = serde_json::to_string(&out) {
        eprintln!("RV3_DRAW_MODEL_CENSUS {json}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_neighbours_form_one_interval() {
        let points = [(1, Some('a')), (2, Some('a')), (3, Some('b')), (5, Some('b'))];
        assert_eq!(intervals(&points), vec![
            Interval { from: 1, to: 2, state: 'a' },
            Interval { from: 3, to: 5, state: 'b' },
        ]);
    }

    #[test]
    fn a_missing_cell_ends_the_interval() {
        let points = [(1, Some('a')), (2, None), (3, Some('a'))];
        assert_eq!(intervals(&points), vec![
            Interval { from: 1, to: 1, state: 'a' },
            Interval { from: 3, to: 3, state: 'a' },
        ]);
    }

    #[test]
    fn a_gap_between_two_values_is_a_hole() {
        let value = |s: &char| *s != 'm';
        assert_eq!(holes(&[(1, Some('a')), (2, None), (3, Some('a'))], value), vec![2]);
        // After a move the place has nothing to lose: not a hole.
        assert_eq!(holes(&[(1, Some('m')), (2, None), (3, Some('a'))], value), Vec::<usize>::new());
        // A place that ends and never comes back: not a hole.
        assert_eq!(holes(&[(1, Some('a')), (2, None)], value), Vec::<usize>::new());
    }

    #[test]
    fn a_place_forks_only_where_its_own_state_differs() {
        // A boundary on a leg through the branch.
        assert!(forks(&7, true, &[vec![], vec![7]], &[Some('a'), Some('a')]));
        // The arms leave it in different states.
        assert!(forks(&7, true, &[vec![]], &[Some('a'), Some('b')]));
        // Same state on every arm, no boundary inside: no fork.
        assert!(!forks(&7, true, &[vec![], vec![8]], &[Some('a'), Some('a')]));
        // Bound inside an arm: it lives on that arm, no fork.
        assert!(!forks(&7, false, &[vec![7]], &[Some('a'), None]));
    }

    fn perm(init: &'static str, shared: bool, live: Option<bool>) -> Permission {
        Permission { init, partial: false, shared, mutable: false, reference_live: live }
    }

    #[test]
    fn the_selection_rule_keeps_dots_for_effects_and_statement_changes() {
        let (own, lent) = (perm("own", false, None), perm("own", true, None));
        // A fact effect is a dot even when nothing visible changes.
        assert_eq!(select(Some(&own), Some(&own), true, false, false), Selection::Effect);
        // Same permission, new loan ids: no dot.
        assert_eq!(select(Some(&lent), Some(&lent), false, true, true), Selection::SamePermission);
        // A statement binds or ends the place: a dot.
        assert_eq!(select(None, Some(&own), false, true, true), Selection::Lifetime);
        assert_eq!(select(Some(&own), None, false, true, true), Selection::Lifetime);
        // The same at a leg seam: the fork or join carries it.
        assert_eq!(select(None, Some(&own), false, false, true), Selection::Seam);
        assert_eq!(select(Some(&own), Some(&lent), false, false, true), Selection::Seam);
        // A permission change at a statement with no effect: a dot, reported as a fact gap.
        assert_eq!(select(Some(&own), Some(&lent), false, true, true), Selection::Unexplained);
        let (live, dead) = (perm("own", false, Some(true)), perm("own", false, Some(false)));
        assert_eq!(select(Some(&live), Some(&dead), false, true, true), Selection::Unexplained);
        assert_eq!(select(Some(&own), Some(&own), false, true, false), Selection::Unchanged);
        assert!([Selection::Effect, Selection::Lifetime, Selection::Unexplained].iter().all(|s| s.is_dot()));
        assert!([Selection::Seam, Selection::SamePermission, Selection::Unchanged].iter().all(|s| !s.is_dot()));
    }

    #[test]
    fn arrows_follow_the_fact_kind() {
        let mv = Fact::Move { path: "s".into(), to: "t".into(), in_macro: None };
        assert_eq!(arrow(&mv, 3, || None, |_| None), Some(Arrow::Move { from: "s".into(), to: "t".into(), row: 3 }));
        let ret = Fact::Move { path: "s".into(), to: "_0".into(), in_macro: None };
        assert_eq!(arrow(&ret, 4, || None, |_| None), Some(Arrow::Return { from: "s".into(), row: 4 }));
        let end = Fact::BorrowEnd { loan: 2, lender: "x".into(), holder: "r".into(), why: String::new(), to_line: 0, to_col: 0 };
        assert_eq!(arrow(&end, 5, || Some("r".into()), |_| Some(Lender::Column("x".into()))),
            Some(Arrow::Release { holder: Some("r".into()), lender: Some(Lender::Column("x".into())), loan: 2, row: 5 }));
        let hold = Fact::HoldEnd { loan: 2, holder: "q".into(), to_line: 0, to_col: 0 };
        assert_eq!(arrow(&hold, 6, || Some("q".into()), |_| Some(Lender::Caller)),
            Some(Arrow::Release { holder: Some("q".into()), lender: None, loan: 2, row: 6 }));
        let drop = Fact::ScopeEnd { path: "s".into(), note: "" };
        assert_eq!(arrow(&drop, 7, || None, |_| None), None);
    }
}
