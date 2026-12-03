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
use rustc_utils::BodyExt;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[path = "transfers.rs"]
pub(crate) mod transfers;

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

/// The unobserved ranges of one leg: from a point with no cell to the next
/// point with a value, when an earlier point had a value (the place exists
/// around the gap). Points must be in leg order.
pub(crate) fn unobserved<S>(points: &[(usize, Option<S>)], has_value: impl Fn(&S) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut seen_value, mut gap_from) = (false, None);
    for (row, state) in points {
        match state {
            None if seen_value => { gap_from.get_or_insert(*row); }
            None => {}
            Some(state) => {
                if has_value(state) {
                    if let Some(from) = gap_from.take() { if *row > from { out.push((from, *row)); } }
                    seen_value = true;
                } else { gap_from = None; seen_value = false; }
            }
        }
    }
    out
}

/// A field's end inherited from its struct's drop or storage end
/// (`inherited_ends`): a field moved out before the struct's drop isn't
/// dropped with it (its storage still ends with the struct's).
/// (Stating the end only on fields with dots of their own was tried: the
/// fields' lines then ended unstated, +173 column-ends keys.)
pub(crate) fn inherited_end(effects: BTreeSet<EffectKind>, had_value: Option<bool>) -> BTreeSet<EffectKind> {
    effects.into_iter().filter(|k| !matches!(k, EffectKind::Drop | EffectKind::Move) || had_value != Some(false)).collect()
}

/// The join-carry and fork-arrival rules for every arm. On with the cover-map
/// renderer (ssE5r: 0 false claims, kcls2 model defects 144 → 134);
/// `RV3_NO_ARM_CARRY` turns them off for comparison.
pub(crate) fn join_carry_enabled() -> bool {
    std::env::var_os("RV3_NO_ARM_CARRY").is_none()
}

/// Whether a span comes from a macro's expansion (not a desugaring such as
/// `for`, `?` or `.await`, whose branches are the code's own).
pub(crate) fn is_macro_expansion(span: rustc_span::Span) -> bool {
    matches!(span.ctxt().outer_expn_data().kind, rustc_span::hygiene::ExpnKind::Macro(..))
}

/// A leg's points without the states that hold only between two points of
/// the same row (a two-phase borrow's reservation before its activation,
/// `drained.drain(..)`): the line after the row shows the state the row
/// leaves, and the row's first state is where the line arrives.
/// (A state between two equal ones stays: `s = …` drops the old value and
/// takes the new one on one row, and the drop is the row's own event.)
pub(crate) fn without_row_transients<S: Clone + PartialEq>(points: &[(usize, Option<S>)]) -> Vec<(usize, Option<S>)> {
    // Runs of equal states within one row; an interior run whose
    // neighbours differ is dropped.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..points.len() {
        match runs.last_mut() {
            Some((_, end)) if points[*end].0 == points[i].0 && points[*end].1 == points[i].1 => *end = i,
            _ => runs.push((i, i)),
        }
    }
    let mut keep = vec![true; points.len()];
    for k in 1..runs.len().saturating_sub(1) {
        let (prev, run, next) = (runs[k - 1], runs[k], runs[k + 1]);
        let row = points[run.0].0;
        if points[prev.1].0 == row && points[next.0].0 == row && points[prev.1].1 != points[next.0].1 {
            for flag in &mut keep[run.0..=run.1] { *flag = false; }
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p.clone()).collect()
}

/// Whether a leg's path ends at `row`: no deeper leg (one through a further
/// arm, such as a `?`'s continuing arm) goes on from it at or after `row`.
pub(crate) fn path_ends<S>(per_leg: &BTreeMap<String, Vec<(usize, Option<S>)>>, label: &str, row: usize) -> bool {
    let deeper = format!("{label}/");
    !per_leg.iter().any(|(other, points)| other.starts_with(&deeper) && points.iter().any(|(r, _)| *r >= row))
}

/// The one arm whose entries reach a block (an arm's exit path before its
/// branch's join), if exactly one does.
pub(crate) fn only_reaching<A: Copy + PartialEq, B: Ord>(reached: &[(A, BTreeSet<B>)], block: &B) -> Option<A> {
    let mut arms: Vec<A> = Vec::new();
    for (arm, blocks) in reached { if blocks.contains(block) && !arms.contains(arm) { arms.push(*arm); } }
    match arms.as_slice() { [arm] => Some(*arm), _ => None }
}

/// Fills each run of `None` points that lies between two equal states with
/// a value (`unobserved`'s gaps whose two sides agree) with that state.
pub(crate) fn fill_unobserved<S: Clone + PartialEq>(points: &mut [(usize, Option<S>)], has_value: impl Fn(&S) -> bool, dead: &[usize]) {
    let mut last: Option<usize> = None;
    for i in 0..points.len() {
        let Some(state) = points[i].1.clone() else { continue };
        if let Some(from) = last.filter(|&from| from + 1 < i && points[from].1.as_ref() == Some(&state) && has_value(&state)
            && !points[from + 1..i].iter().any(|(row, _)| dead.contains(row)))
        {
            for point in &mut points[from + 1..i] { point.1 = Some(state.clone()); }
        }
        last = Some(i);
    }
}

/// The leg live at a row, and the place's state after the row on it (D11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LiveRow<S = Permission> {
    pub leg: String,
    pub state: Option<S>,
}

/// D11, the live-leg rule. At each row, the live leg is:
/// - on a row where a leg takes a joined state (`joins`: a branch's join,
///   a loop exit, a break target, a resumed arm's exit), that leg;
/// - otherwise the deepest leg with an observation on the row (the arm
///   whose path runs it, not the leg it left);
/// - on a row no leg observes (no MIR runs there), the previous row's.
/// The state is the leg's last observation on the row, in MIR order.
pub(crate) fn live_rows<S: Clone>(
    per_leg: &BTreeMap<String, Vec<(usize, Option<S>)>>, joins: &[(usize, String)],
) -> BTreeMap<usize, LiveRow<S>> {
    let depth = |leg: &str| if leg.is_empty() { 0 } else { leg.split('/').count() };
    let rows: BTreeSet<usize> = per_leg.values().flatten().map(|(row, _)| *row).collect();
    let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else { return BTreeMap::new() };
    // Whether a leg is observed again after `row` (its path goes on).
    let goes_on = |leg: &String, row: usize| per_leg[leg].iter().any(|(r, _)| *r > row);
    let mut out = BTreeMap::new();
    let mut previous: Option<LiveRow<S>> = None;
    for row in first..=last {
        let observed: Vec<(&String, &Option<S>)> = per_leg.iter()
            .filter_map(|(leg, points)| points.iter().rfind(|(r, _)| *r == row).map(|(_, state)| (leg, state))).collect();
        let joined = joins.iter().filter(|(r, _)| *r == row).find_map(|(_, leg)| observed.iter().find(|(l, _)| *l == leg));
        // The leg whose path goes on past the row first (an arm that ends
        // here hands over to the one that starts), then the deepest.
        let chosen = joined.or_else(|| observed.iter().max_by(|a, b| goes_on(a.0, row).cmp(&goes_on(b.0, row))
            .then(depth(a.0).cmp(&depth(b.0))).then_with(|| b.0.cmp(a.0))));
        let live = match chosen {
            Some((leg, state)) => LiveRow { leg: (*leg).clone(), state: (*state).clone() },
            None => {
                // No observation on the row (no MIR runs there): a leg that
                // spans it, the previous row's if it does.
                let spans = |leg: &String| per_leg[leg].iter().any(|(r, _)| *r < row) && goes_on(leg, row);
                let keep = previous.as_ref().filter(|p| per_leg.get(&p.leg).is_some_and(|_| spans(&p.leg)));
                let other = || per_leg.keys().filter(|l| spans(l)).max_by_key(|l| depth(l)).map(|leg| LiveRow {
                    leg: leg.clone(),
                    state: per_leg[leg].iter().filter(|(r, _)| *r < row).last().and_then(|(_, s)| s.clone()),
                });
                match keep.cloned().or_else(other).or_else(|| previous.clone()) { Some(l) => l, None => continue }
            }
        };
        previous = Some(live.clone());
        out.insert(row, live);
    }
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
    // (An arm that doesn't observe the place says nothing about it.)
    let observed: Vec<&S> = arm_exits.iter().flatten().collect();
    on_entry && (boundary_legs.iter().any(|leg| leg.contains(branch))
        || observed.windows(2).any(|pair| pair[0] != pair[1]))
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
    /// Neither side holds a value (a `StorageDead` of a moved-out or never
    /// assigned slot): no destructor runs and nothing is lost. No dot; the
    /// interval already ended at the move or cleanup.
    EmptyStorage,
    /// A loan's end on a holder whose value is no longer live here (its
    /// reference was last used earlier, or it was moved): no dot on the
    /// holder. The lender's own boundary states the release (D2/D9).
    DeadHolderRelease,
    /// Nothing changes and nothing acts here.
    Unchanged,
}

impl Selection {
    pub(crate) fn is_dot(self) -> bool {
        matches!(self, Self::Effect | Self::Lifetime | Self::Unexplained)
    }
}

/// Whether a place holds a value that is in use: it has a value, and if it
/// is a reference, the reference is still live.
pub(crate) fn live_value(p: &Permission) -> bool {
    p.has_value() && p.reference_live != Some(false)
}

/// The state where several edges meet with no join cell of their own (a
/// break target): a value present on some incoming paths only is "maybe";
/// a loan or a missing part on any path counts.
pub(crate) fn merge_permissions(incoming: &[Permission]) -> Option<Permission> {
    let first = incoming.first()?;
    let init = if incoming.iter().all(|p| p.init == first.init) { first.init }
        else if incoming.iter().any(Permission::has_value) && incoming.iter().any(|p| !p.has_value()) { "maybe" }
        else if incoming.iter().all(Permission::has_value) {
            // Present on every path, partly moved on some: not usable whole.
            if incoming.iter().any(|p| p.init == "maybe") { "maybe" } else { "partly" }
        } else { "moved" };
    Some(Permission {
        init,
        partial: incoming.iter().any(|p| p.partial),
        shared: incoming.iter().any(|p| p.shared),
        mutable: incoming.iter().any(|p| p.mutable),
        reference_live: incoming.iter().filter_map(|p| p.reference_live).reduce(|a, b| a || b),
    })
}

/// The boundary selection rule. `statement`: the sample is a MIR
/// statement's own effect (`Sample::effect`), not a leg seam. Structural
/// boundaries (forks, joins, function entry and exits, shared cleanups) are
/// added separately and are always dots.
pub(crate) fn select(
    input: Option<&Permission>, output: Option<&Permission>, effect: bool, statement: bool, key_changed: bool,
) -> Selection {
    if let (Some(a), Some(b)) = (input, output) {
        if !a.has_value() && !b.has_value() && a != b && !effect { return Selection::EmptyStorage; }
    }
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

/// One arrow's MIR occurrence (the arrow audit, arrj1): the body and
/// location it comes from, the place MIR actually transfers there (with its
/// projection: a field, a pointee, an element), the transfer kind, the
/// runtime edge, and the callee when the location is a real call. A
/// renderer labels the arrow from this: the projected place, the true kind,
/// and a function endpoint only where `call` names one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ArrowRecord {
    pub arrow: Arrow,
    pub body: String,
    /// The MIR location (`bb3[4]`).
    pub at: Option<String>,
    /// The transferred place as MIR names it (`(*_1)[_3]`).
    pub place: Option<String>,
    /// The same place in source terms (`*list[_]`, `pair.0`, `*b`).
    pub place_label: Option<String>,
    /// A typed enum projection in teaching language. The MIR spelling in
    /// `place_label` remains the identity used by the model.
    pub payload_label: Option<String>,
    /// The assignment which installs a call result in its destination.
    /// In a multiline literal this differs from the producer's location.
    pub result_store: Option<String>,
    /// A destination with no column, such as an aggregate literal.
    pub destination_label: Option<String>,
    /// Whether the transferred place is a projection of its local (a field,
    /// a pointee, an element), not the whole column.
    pub projected: bool,
    /// Drawn endpoint resolved from the transferred MIR place.
    pub from_columns: Vec<String>,
    /// "move" | "copy" | "shared" | "mut" | "unique" (a closure's unique
    /// capture) | "capture" (a closure aggregate's operand) | "release" |
    /// "return".
    pub transfer: &'static str,
    /// The edge out of the location when it has one (`bb3[5] -> bb4[0]`).
    pub edge: Option<String>,
    /// The callee, only when the location is a `Call` terminator.
    pub call: Option<String>,
    /// T1: the producer callee when this arrow's source is a call's return
    /// value (only set when that call has a normal return edge).
    pub from_call: Option<String>,
    /// The consuming call occurrence for a call-result argument. Two calls
    /// of the same function must not collapse to one invocation.
    pub consumer: Option<String>,
    /// The producer occurrence and the exact part of its return value.
    pub call_result: Option<CallResultOrigin>,
    /// A region constraint alone does not establish pointer provenance.
    pub provenance_known: bool,
    /// D13: the desugared protocol of `from_call`, when `from_call` is set.
    pub from_protocol: Option<&'static str>,
    /// D13: the desugared protocol this transfer belongs to, when the call is
    /// one the student didn't write: "for-loop" (`IntoIterator::into_iter`,
    /// `Iterator::next`), "closure-call" (`Fn*` dispatch), "try"
    /// (`Try::branch`, `FromResidual::from_residual`), "deref" (`Deref`/`DerefMut`),
    /// "index" (`Index`/`IndexMut`). Its clause folds into the written construct.
    pub protocol: Option<&'static str>,
    /// T4/T3: the call(s) whose signature ties a borrowed argument to the
    /// returned or stored holder (e.g., `"as_str"`, `"downgrade"`, `"Box::new"`).
    pub via: Option<String>,
    /// Borrowck loan id for `Borrow` and `Release` arrows.
    pub loan: Option<usize>,
    /// Whether the transferred MIR value's type is `Copy` (from MIR types,
    /// replacing source-text `Copy` heuristics).
    pub copy_value: Option<bool>,
    pub value_type: Option<super::semantics::ValueType>,
    /// D1: true when this arm transfer writes into a conditional's staging
    /// temporary and the visible destination receives the selected value only
    /// at the common MIR assignment after the branches join (`Join::changes`'s
    /// `result_store`).
    pub staged_branch_result: bool,
    /// Exact sampled CFG leg of a release, before any drawing folds.
    pub release_leg: Option<String>,
    pub release_condition: Option<String>,
    pub release_holder_proven: bool,
    /// Other restrictions on the lender at this exact end's successor.
    pub release_remaining: Vec<usize>,
    /// Holder liveness ends independently of the loan's NLL restriction.
    pub hold_end: bool,
    /// Samples of this exact occurrence, shared with ModelBoundary::sample.
    pub release_samples: Vec<usize>,
    pub release_columns: Vec<String>,
    /// Candidates proven at this occurrence, never pooled by display row.
    pub release_holders: Vec<String>,
    /// Named successor slots whose origins still contain this loan.
    pub continuing_holders: Vec<String>,
    pub continuing_iterator: bool,
}

impl ArrowRecord {
    pub(crate) fn transfer_kind(&self) -> super::semantics::TransferKind {
        use super::semantics::TransferKind;
        let kind = TransferKind::from_fact(self.transfer);
        match kind {
            TransferKind::Move | TransferKind::Capture | TransferKind::Unknown if self.value_type.map(|t| t.copy).or(self.copy_value) == Some(true) => TransferKind::Copy,
            _ => kind,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct CallResultOrigin {
    pub at: String,
    pub row: usize,
    pub projection: Vec<ResultProjection>,
    /// A reference formed to the projected value, rather than a value read.
    pub borrow: Option<&'static str>,
}

/// Typed MIR projections, with presentation names taken from type definitions.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ResultProjection {
    Deref,
    Field(String),
    Variant(String),
    Element { offset: Option<u64>, from_end: bool },
    Subslice { from: u64, to: u64, from_end: bool },
}

fn result_projection<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> Option<Vec<ResultProjection>> {
    place.iter_projections().map(|(base, elem)| Some(match elem {
        ProjectionElem::Deref => ResultProjection::Deref,
        ProjectionElem::Field(i, _) => {
            let ty = base.ty(body, tcx);
            let name = match ty.ty.kind() {
                rustc_middle::ty::TyKind::Adt(def, _) => def.variant(ty.variant_index.unwrap_or(rustc_abi::FIRST_VARIANT)).fields[i].name.to_string(),
                rustc_middle::ty::TyKind::Tuple(_) => i.index().to_string(),
                _ => return None,
            };
            ResultProjection::Field(name)
        }
        ProjectionElem::Downcast(Some(name), _) => ResultProjection::Variant(name.to_string()),
        ProjectionElem::ConstantIndex { offset, from_end, .. } => ResultProjection::Element { offset: Some(offset), from_end },
        ProjectionElem::Index(_) => ResultProjection::Element { offset: None, from_end: false },
        ProjectionElem::Subslice { from, to, from_end } => ResultProjection::Subslice { from, to, from_end },
        _ => return None,
    })).collect()
}

/// D13: the desugared protocol a call belongs to (see `ArrowRecord::protocol`).
pub(crate) fn call_protocol<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>) -> Option<&'static str> {
    use rustc_hir::LangItem;
    let (def_id, _) = func.const_fn_def()?;
    let def_id = tcx.trait_item_of(def_id).unwrap_or(def_id);
    if tcx.is_lang_item(def_id, LangItem::IntoIterIntoIter) || tcx.is_lang_item(def_id, LangItem::IteratorNext) {
        return Some("for-loop");
    }
    if tcx.is_lang_item(def_id, LangItem::TryTraitBranch) || tcx.is_lang_item(def_id, LangItem::TryTraitFromResidual)
        || tcx.is_lang_item(def_id, LangItem::TryTraitFromOutput)
    {
        return Some("try");
    }
    let trait_id = tcx.trait_of_assoc(def_id)?;
    if [LangItem::Fn, LangItem::FnMut, LangItem::FnOnce].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("closure-call");
    }
    if [LangItem::Deref, LangItem::DerefMut].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("deref");
    }
    if [LangItem::Index, LangItem::IndexMut].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("index");
    }
    None
}

/// Protocol folding is attached to the exact MIR call. A normal HIR call
/// whose typed callee and call span match MIR was written explicitly, including
/// UFCS and method calls with arbitrary whitespace.
fn occurrence_protocol<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<&'static str> {
    use rustc_hir::ExprKind;
    let TerminatorKind::Call { func, fn_span, call_source, .. } = &body[at.block].terminator().kind else { return None };
    let tag = call_protocol(tcx, func)?;
    if *call_source == rustc_middle::mir::CallSource::Normal && fn_span.desugaring_kind().is_none() {
        struct WrittenCall<'tcx> { tcx: TyCtxt<'tcx>, target: rustc_hir::def_id::DefId, span: rustc_span::Span, found: bool }
        impl<'v> rustc_hir::intravisit::Visitor<'v> for WrittenCall<'_> {
            fn visit_expr(&mut self, expr: &'v rustc_hir::Expr<'v>) {
                let typeck = self.tcx.typeck(expr.hir_id.owner.def_id);
                let written = match expr.kind {
                    ExprKind::Call(callee, _) if callee.span.source_equal(self.span) || expr.span.source_equal(self.span) =>
                        match typeck.expr_ty(callee).kind() { rustc_middle::ty::FnDef(def, _) => Some(*def), _ => None },
                    ExprKind::MethodCall(segment, ..) if segment.ident.span.source_equal(self.span)
                        || segment.ident.span.with_hi(expr.span.hi()).source_equal(self.span) => typeck.type_dependent_def_id(expr.hir_id),
                    _ => None,
                };
                self.found |= written.is_some_and(|def| self.tcx.trait_item_of(def).unwrap_or(def) == self.target);
                rustc_hir::intravisit::walk_expr(self, expr);
            }
        }
        let (target, _) = func.const_fn_def()?;
        let mut written = WrittenCall { tcx, target: tcx.trait_item_of(target).unwrap_or(target), span: *fn_span, found: false };
        if let Some(local) = body.source.def_id().as_local() {
            if let Some(hir_body) = tcx.hir_maybe_body_owned_by(local) {
                rustc_hir::intravisit::Visitor::visit_body(&mut written, hir_body);
            }
        }
        let explicit = written.found;
        if explicit { return None; }
    }
    Some(tag)
}

/// Select a fact's operand at a multi-operand instruction. Exact labels
/// identify a published fact path; no path is parsed to infer a place.
fn fact_transfer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, ev: &Ev) -> Option<(Place<'tcx>, &'static str)> {
    let at = ev.occurrence.at;
    let data = &body[at.block];
    if let Some(StatementKind::Assign(a)) = data.statements.get(at.statement_index).map(|s| &s.kind) {
        if let Rvalue::Aggregate(kind, operands) = &a.1 {
            if matches!(**kind, rustc_middle::mir::AggregateKind::Closure(..)) {
                let path = match &ev.fact { Fact::Move { path, .. } | Fact::Copy { path, .. } => path, _ => return None };
                let mut selected = operands.iter().filter_map(|op| op.place()).filter(|p|
                    ev.place_local.is_none_or(|local| p.local == local)
                    && resolved_place_label(tcx, body, facts, *p).map(|(l, _)| l).as_ref() == Some(path));
                let p = selected.next()?;
                return selected.next().is_none().then_some((p, "capture"));
            }
        }
    }
    transfer_at(body, at)
}

/// The place a MIR location transfers, and how: an assignment's operand or
/// borrowed place, or a call's first argument. Aggregate operands require
/// `fact_transfer` to identify the particular captured place.
pub(crate) fn transfer_at<'tcx>(body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::{BorrowKind, MutBorrowKind, Operand};
    let data = body.basic_blocks.get(at.block)?;
    let operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) => Some((*p, "move")),
        Operand::Copy(p) => Some((*p, "copy")),
        _ => None,
    };
    if let Some(stmt) = data.statements.get(at.statement_index) {
        let StatementKind::Assign(assign) = &stmt.kind else { return None };
        return match &assign.1 {
            Rvalue::Use(op) => operand(op),
            Rvalue::Ref(_, kind, p) => Some((*p, match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => "unique",
                BorrowKind::Mut { .. } => "mut",
                BorrowKind::Fake(_) => return None,
            })),
            _ => None,
        };
    }
    match &data.terminator().kind {
        TerminatorKind::Call { args, .. } => args.iter().find_map(|a| operand(&a.node)),
        _ => None,
    }
}

/// The blocks that run at runtime: reachable from the start without
/// borrowck's imaginary edges, taking only the matching target of a switch
/// whose operand its block sets to a constant (`if true`), no cleanup.
pub(crate) fn running_blocks<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    use rustc_middle::mir::{Operand, START_BLOCK};
    let constant_of = |data: &rustc_middle::mir::BasicBlockData<'tcx>, op: &Operand<'tcx>| -> Option<u128> {
        let c = match op {
            Operand::Constant(c) => c.clone(),
            Operand::Move(p) | Operand::Copy(p) if p.projection.is_empty() => data.statements.iter().rev().find_map(|st| match &st.kind {
                StatementKind::Assign(a) if a.0 == *p => match &a.1 { Rvalue::Use(Operand::Constant(c)) => Some(c.clone()), _ => None },
                _ => None,
            })?,
            _ => return None,
        };
        c.const_.try_eval_bits(tcx, body.typing_env(tcx))
    };
    let (mut seen, mut queue) = (BTreeSet::new(), vec![START_BLOCK]);
    while let Some(b) = queue.pop() {
        let data = &body.basic_blocks[b];
        if data.is_cleanup || !seen.insert(b) { continue; }
        match &data.terminator().kind {
            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => queue.push(*real_target),
            TerminatorKind::SwitchInt { discr, targets } => match constant_of(data, discr) {
                Some(value) => queue.push(targets.target_for_value(value)),
                None => queue.extend(targets.all_targets().iter().copied()),
            },
            TerminatorKind::Unreachable => {}
            other => queue.extend(other.successors()),
        }
    }
    seen
}

/// A MIR place in source terms: `*b`, `pair.0`, `list[_]`, `(*v)[_]`.
/// Resolves single-assignment temporary derefs (`**_4` -> `*gx`, `*_9` -> `*d2`)
/// and returns `None` when the root local is still an unnamed compiler temporary,
/// so MIR names (`_N`) never reach student tooltips.
pub(crate) fn resolved_place_label<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<(String, bool)> {
    let place = super::resolve_temp_deref(tcx, body, place);
    let mut out = facts.bindings.locals.get(&place.local)?.clone();
    let mut ty = rustc_middle::mir::PlaceTy::from_ty(body.local_decls[place.local].ty);
    for elem in place.projection.iter() {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        match elem {
            ProjectionElem::Deref => out = format!("*{out}"),
            ProjectionElem::Field(field, _) => {
                if out.starts_with('*') { out = format!("({out})"); }
                // (A struct's field by name, a tuple's by index.)
                let named = match base.ty.kind() {
                    rustc_middle::ty::Adt(adt, _) => {
                        let variant = base.variant_index.unwrap_or(rustc_abi::FIRST_VARIANT);
                        adt.variants().get(variant).and_then(|v| v.fields.get(field)).map(|f| f.name.to_string())
                    }
                    _ => None,
                };
                out = format!("{out}.{}", named.unwrap_or_else(|| field.index().to_string()));
            }
            ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. } => {
                if out.starts_with('*') { out = format!("({out})"); }
                out = format!("{out}[_]");
            }
            ProjectionElem::Downcast(Some(variant), _) => out = format!("({out} as {variant})"),
            _ => {}
        }
    }
    Some((out, !place.projection.is_empty()))
}

/// Name enum payloads from the typed projection, including nested and
/// multi-field variants. No parsing of a printed MIR place is involved.
fn payload_label<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<String> {
    let place = super::resolve_temp_deref(tcx, body, place);
    if !place.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..))) { return None; }
    let mut label = facts.bindings.locals.get(&place.local)?.clone();
    let mut ty = rustc_middle::mir::PlaceTy::from_ty(body.local_decls[place.local].ty);
    let mut prose = false;
    for elem in place.projection.iter() {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        match elem {
            ProjectionElem::Downcast(..) => {}
            ProjectionElem::Field(field, _) => {
                if let Some(variant) = base.variant_index {
                    let variant = base.ty.ty_adt_def()?.variant(variant);
                    let payload = format!("the {} payload of {label}", variant.name);
                    label = if variant.fields.len() == 1 { payload }
                        else { format!("field {} of {payload}", variant.fields[field].name) };
                    prose = true;
                } else {
                    let field = match base.ty.kind() {
                        rustc_middle::ty::Adt(adt, _) => adt.non_enum_variant().fields[field].name.to_string(),
                        _ => field.index().to_string(),
                    };
                    label = if prose { format!("field {field} of {label}") } else { format!("{label}.{field}") };
                }
            }
            ProjectionElem::Deref => label = if prose { format!("the value pointed to by {label}") } else { format!("*{label}") },
            // An unknown element is not an exact payload location.
            _ => return None,
        }
    }
    Some(label)
}

/// A literal is a real destination even when MIR stages it in an unnamed
/// local. Keep the aggregate's type and the caller destination when known.
fn aggregate_destination<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, at: rustc_middle::mir::Location) -> Option<String> {
    if is_macro_expansion(body.source_info(at).span) { return None; }
    let StatementKind::Assign(mut assign) = body[at.block].statements.get(at.statement_index)?.kind.clone() else { return None };
    let mut seen = BTreeSet::new();
    // MIR evaluates aggregate operands into temporaries before assembling
    // them. Follow only a single-definition temporary and its unique value
    // consumer, stopping at any named binding or ambiguous use.
    while !matches!(assign.1, Rvalue::Aggregate(..)) {
        let local = assign.0.as_local()?;
        if facts.bindings.locals.contains_key(&local) || !seen.insert(local) || single_temp_def(body, local).is_none() { return None; }
        let mut consumers = body.basic_blocks.iter().filter(|data| !data.is_cleanup)
            .flat_map(|data| &data.statements).filter_map(|stmt| match &stmt.kind {
                StatementKind::Assign(a) if match &a.1 {
                    Rvalue::Use(op) => op.place() == Some(Place::from(local)),
                    Rvalue::Aggregate(_, ops) => ops.iter().any(|op| op.place() == Some(Place::from(local))),
                    _ => false,
                } => Some(a),
                _ => None,
            });
        let next = consumers.next()?;
        if consumers.next().is_some() { return None; }
        assign = next.clone();
    }
    let Rvalue::Aggregate(kind, _) = &assign.1 else { unreachable!() };
    // Fn* dispatch packages written arguments in a compiler-created tuple.
    // D13 folds that protocol; it is not a tuple literal the student wrote.
    if matches!(**kind, rustc_middle::mir::AggregateKind::Tuple)
        && body.basic_blocks.iter_enumerated().any(|(bb, data)| match &data.terminator().kind {
            TerminatorKind::Call { args, .. } => args.iter().any(|a| a.node.place() == Some(assign.0))
                && occurrence_protocol(tcx, body, body.terminator_loc(bb)) == Some("closure-call"),
            _ => false,
        }) { return None; }
    let what = match **kind {
        rustc_middle::mir::AggregateKind::Tuple => "a tuple".to_owned(),
        rustc_middle::mir::AggregateKind::Array(_) => "an array".to_owned(),
        rustc_middle::mir::AggregateKind::Adt(def, variant, ..) => format!("a {} value", tcx.adt_def(def).variant(variant).name),
        _ => return None,
    };
    Some(if assign.0.local == rustc_middle::mir::RETURN_PLACE { format!("{what} returned to the caller") } else { what })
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
        Fact::Borrow { lender, holder, .. } if is_return(holder) => Arrow::Return { from: lender.clone(), row },
        Fact::Borrow { lender, holder, kind, .. } => Arrow::Borrow { lender: lender.clone(), holder: holder.clone(), kind, row },
        Fact::BorrowEnd { loan, .. } => Arrow::Release { holder: holder(), lender: lender(*loan), loan: *loan, row },
        Fact::HoldEnd { loan, .. } => Arrow::Release { holder: holder(), lender: None, loan: *loan, row },
        _ => return None,
    })
}

fn set_arrow_row(arrow: &mut Arrow, to: usize) {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. }
        | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row = to,
    }
}

fn is_return(to: &str) -> bool {
    matches!(to, "_0" | "return" | "<return>" | "the caller")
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
    released_at: rustc_middle::mir::Location,
) -> Option<Lender> {
    if loan.source == "caller" { return Some(Lender::Caller); }
    let local = loan.lender_local?;
    let borrowed = borrowed_place(tcx, body, bwf, loan);
    // (arrj1) A loan of what a reference points to, released after that
    // reference was given another one: the reference no longer names the
    // borrowed data, so "the data behind r" would name the wrong thing.
    // The release is stated without a lender.
    let deref_at = borrowed.and_then(|p| p.projection.iter().position(|e| e == ProjectionElem::Deref));
    if deref_at.is_some() {
        let prefix_local = local;
        let repointed = loan.issue.is_some_and(|issue| assigned_between(body, prefix_local, issue, released_at));
        if repointed { return None; }
    }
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

/// Whether `local` is assigned (as a whole) somewhere on a path from `from`
/// to `to`.
pub(crate) fn assigned_between(body: &Body<'_>, local: Local, from: rustc_middle::mir::Location, to: rustc_middle::mir::Location) -> bool {
    let reaches = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location| {
        if a.block == b.block && a.statement_index <= b.statement_index { return true; }
        let (mut seen, mut queue) = (BTreeSet::new(), body.basic_blocks[a.block].terminator().successors().collect::<Vec<_>>());
        while let Some(x) = queue.pop() {
            if x == b.block { return true; }
            if body.basic_blocks[x].is_cleanup || !seen.insert(x) { continue; }
            queue.extend(body.basic_blocks[x].terminator().successors());
        }
        false
    };
    // (A new reference derived from the old one, `r = &mut *r` or
    // `r = r`, points to the same data: no repoint.)
    let derived = |rvalue: &Rvalue<'_>| {
        let from_local = |op: &rustc_middle::mir::Operand<'_>| match op {
            rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) => Some(p.local),
            _ => None,
        };
        let refers = |l: Local| l == local || body.basic_blocks.iter().flat_map(|d| d.statements.iter()).any(|st| matches!(&st.kind,
            StatementKind::Assign(a) if a.0.local == l && a.0.projection.is_empty() && match &a.1 {
                Rvalue::Ref(_, _, p) => p.local == local,
                Rvalue::Use(op) => from_local(op) == Some(local),
                _ => false,
            }));
        match rvalue {
            Rvalue::Ref(_, _, p) => p.local == local,
            Rvalue::Use(op) => from_local(op).is_some_and(refers),
            _ => false,
        }
    };
    body.basic_blocks.iter_enumerated().any(|(block, data)| data.statements.iter().enumerate().any(|(i, st)| {
        let at = rustc_middle::mir::Location { block, statement_index: i };
        matches!(&st.kind, StatementKind::Assign(a) if a.0.local == local && a.0.projection.is_empty() && !derived(&a.1))
            && at != from && reaches(from, at) && reaches(at, to)
    }))
}

/// Why a changed sample counts as a fact effect on a place it isn't
/// directly attached to (round B1's attachment rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Attachment {
    /// A fact at the same MIR occurrence acts on this place, an ancestor or
    /// a descendant (a field move changes its struct, a struct's drop its
    /// fields).
    Place,
    /// A fact at the same MIR occurrence issues or ends a loan this place's
    /// cell gains or loses (the lender's restriction, a holder's hold).
    Loan,
    /// A two-phase borrow activates: the same loan changes kind.
    Activation,
    /// A MIR statement at this point stores into the place, or a call
    /// returns into it.
    Receipt,
    /// D9: a reference's (or Copy value's) line ends at its last use, as
    /// rustc's liveness says: `reference_live` turns false and nothing else
    /// changes.
    LivenessEnd,
}

/// The MIR locations a sample point touches: one for a point before or
/// after a location, both ends of an edge. A fact occurs at a sample when
/// they share a location (its own instruction, its canonical successor
/// edge, or a call's normal return edge).
pub(crate) fn point_locations(point: SegmentPoint) -> Vec<rustc_middle::mir::Location> {
    match point {
        SegmentPoint::Before(l) | SegmentPoint::After(l) => vec![l],
        SegmentPoint::Edge { from, to } => vec![from, to],
    }
}

/// Places in one place tree: equal, or one a field, index or deref path of
/// the other (`s`, `s.a`, `s.a.b`, `v[_]`).
pub(crate) fn related_places(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_start_matches('*'), b.trim_start_matches('*'));
    let below = |child: &str, parent: &str| child.strip_prefix(parent)
        .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['));
    a == b || below(a, b) || below(b, a)
}

/// The loans a sample gains or loses on a place: lent or held on one side
/// only, or lent with another kind.
pub(crate) fn loan_changes(before: &Drawn, after: &Drawn) -> BTreeSet<usize> {
    let set = |d: &Drawn| -> BTreeSet<(usize, &'static str)> {
        d.lent.iter().copied().chain(d.holds.iter().map(|&l| (l, "hold"))).collect()
    };
    let (a, b) = (set(before), set(after));
    a.symmetric_difference(&b).map(|(loan, _)| *loan).collect()
}

/// A two-phase activation: a loan lent on both sides with another kind.
pub(crate) fn activates(before: &Drawn, after: &Drawn) -> bool {
    before.lent.iter().any(|(loan, kind)| after.lent.iter().any(|(other, k)| other == loan && k != kind))
}

/// D9: only the reference's liveness changes, from live to not live.
pub(crate) fn liveness_end(before: &Drawn, after: &Drawn) -> bool {
    before.reference_live == Some(true) && after.reference_live == Some(false)
        && Drawn { reference_live: None, holds: Vec::new(), ..before.clone() }
            == Drawn { reference_live: None, holds: Vec::new(), ..after.clone() }
}

/// A fact effect as the attachment rules see it.
#[derive(Clone, Debug)]
pub(crate) struct EffectRec {
    pub kind: EffectKind,
    pub places: Vec<String>,
    pub loan: Option<usize>,
}

/// The attachment rule: which fact at the sample's locations explains the
/// change on `place`, if any.
pub(crate) fn attach_rule<'r>(
    place: &str, before: &Drawn, after: &Drawn, at_sample: impl Iterator<Item = &'r EffectRec>, receipt: bool,
) -> Option<Attachment> {
    let changed = loan_changes(before, after);
    let mut found = None;
    for rec in at_sample {
        if rec.places.iter().any(|p| related_places(p, place)) { return Some(Attachment::Place); }
        if rec.loan.is_some_and(|loan| changed.contains(&loan)) { found = Some(Attachment::Loan); }
    }
    if found.is_some() { return found; }
    if receipt && after.has_value() { return Some(Attachment::Receipt); }
    if activates(before, after) { return Some(Attachment::Activation); }
    if liveness_end(before, after) { return Some(Attachment::LivenessEnd); }
    None
}

/// The name an arrow endpoint at a call gives a MIR operand, as the code
/// is written: a user variable's column, the place a temporary reference
/// borrows (`&s` passed as `s`), the variable a temporary copies or moves,
/// or the function whose result a temporary holds (`iter` in
/// `iter().zip(..)`). `None` for an operand the program never names.
pub(crate) fn operand_name<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, operand: &rustc_middle::mir::Operand<'tcx>,
) -> Option<(String, &'static str)> {
    use rustc_middle::mir::Operand;
    let (place, kind) = match operand {
        Operand::Move(p) => (*p, "Move"),
        Operand::Copy(p) => (*p, "Copy"),
        Operand::Constant(_) => return None,
        _ => return None,
    };
    if let Some(name) = facts.bindings.locals.get(&place.local) {
        return Some((name.clone(), kind));
    }
    // A temporary: its one defining store in this body.
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for stmt in &data.statements {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if assign.0.local != place.local || !assign.0.projection.is_empty() { continue; }
            return match &assign.1 {
                Rvalue::Ref(_, borrow, lent) => facts.bindings.locals.get(&lent.local)
                    .map(|name| (name.clone(), if matches!(borrow, rustc_middle::mir::BorrowKind::Mut { .. }) { "LendMut" } else { "Lend" })),
                Rvalue::Use(Operand::Move(p)) => facts.bindings.locals.get(&p.local).map(|n| (n.clone(), "Move")),
                Rvalue::Use(Operand::Copy(p)) => facts.bindings.locals.get(&p.local).map(|n| (n.clone(), "Copy")),
                _ => None,
            };
        }
        if let TerminatorKind::Call { func, destination, fn_span, .. } = &data.terminator().kind {
            if destination.local == place.local && destination.projection.is_empty() {
                let _ = block;
                return callee_name(tcx, func, *fn_span).map(|name| (name, kind));
            }
        }
    }
    None
}

/// The callee of a call as the code writes it: the path before the
/// argument list (`String::from`, `Box::new`), or a method's name (`zip` in
/// `a.iter().zip(b)`), from the call's own span. Falls back to the item
/// name for a call from a macro expansion.
pub(crate) fn callee_name<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>, fn_span: rustc_span::Span) -> Option<String> {
    let (def, _) = func.const_fn_def()?;
    let item = tcx.item_name(def).to_string();
    if fn_span.from_expansion() {
        // A call a macro makes (`vec![..]`) is the macro's, as written.
        let data = fn_span.ctxt().outer_expn_data();
        if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind {
            return Some(format!("{name}!"));
        }
        return Some(item);
    }
    let snippet = tcx.sess.source_map().span_to_snippet(fn_span).ok()?;
    if let Some(symbol) = operator_symbol(&item).filter(|_| !snippet.contains(&format!("{item}("))) {
        return Some(symbol.to_owned());
    }
    Some(written_callee(&snippet).filter(|w| w.ends_with(item.as_str())).unwrap_or(item))
}

/// An overloaded operator's method as written in operator syntax
/// (`s1 + &s2` calls `Add::add`).
pub(crate) fn operator_symbol(method: &str) -> Option<&'static str> {
    Some(match method {
        "add" => "+", "sub" => "-", "mul" => "*", "div" => "/", "rem" => "%",
        "bitand" => "&", "bitor" => "|", "bitxor" => "^", "shl" => "<<", "shr" => ">>",
        "add_assign" => "+=", "sub_assign" => "-=", "mul_assign" => "*=", "div_assign" => "/=",
        "rem_assign" => "%=", "neg" => "-", "not" => "!", "index" | "index_mut" => "[]",
        _ => return None,
    })
}

/// The callee text of a written call: everything before its argument list,
/// minus a method call's receiver and any turbofish.
pub(crate) fn written_callee(call: &str) -> Option<String> {
    let head = call.split('(').next()?.trim();
    let head = head.split("::<").next()?;
    let name = match head.rfind('.') { Some(dot) => &head[dot + 1..], None => head };
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')).then(|| name.to_owned())
}

/// A model effect as the clause-coverage census keys it (the same kind
/// names as `annotations::EffectKind`, without mutability).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelEffect {
    pub place: String,
    pub kind: &'static str,
    pub row: usize,
    pub hir: String,
    pub ancestors: Vec<String>,
}

/// The places a statement's right-hand side uses, with how: moved,
/// copied, or lent by a borrow.
pub(crate) fn statement_effects<'tcx>(rvalue: &Rvalue<'tcx>) -> Vec<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::Operand;
    let mut out = Vec::new();
    let mut operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) => out.push((*p, "Move")),
        Operand::Copy(p) => out.push((*p, "Copy")),
        _ => {}
    };
    match rvalue {
        Rvalue::Use(op) | Rvalue::Cast(_, op, _) | Rvalue::UnaryOp(_, op) | Rvalue::Repeat(op, _) => operand(op),
        Rvalue::BinaryOp(_, ops) => { operand(&ops.0); operand(&ops.1); }
        Rvalue::Aggregate(_, ops) => ops.iter().for_each(operand),
        Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => out.push((*p, "Lend")),
        _ => {}
    }
    out
}

/// The drawn columns a MIR place is part of: the deepest projected column
/// containing it (`t.a`) and its variable (`t`), or a synthetic
/// temporary's column. A place behind a reference (`*r`) is drawn on the
/// reference's column, as the walk draws it.
pub(crate) fn place_columns<'tcx>(
    tcx: TyCtxt<'tcx>, facts: &BodyFacts, synthetic: &BTreeSet<Local>, statics: &BTreeMap<Local, String>, place: Place<'tcx>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(name) = statics.get(&place.local).filter(|_| !place.projection.is_empty()) {
        out.push(name.clone());
    } else if let Some(root) = facts.bindings.locals.get(&place.local) {
        let slot = TransientPlace::new(tcx, place);
        let deepest = facts.projected_columns.iter().filter(|((local, _), _)| *local == place.local)
            .flat_map(|((_, column), places)| places.iter().filter(|p| slot.projection.starts_with(&p.projection))
                .map(move |p| (p.projection.len(), column)))
            .max_by_key(|(len, _)| *len);
        if let Some((_, column)) = deepest { out.push(column.clone()); }
        out.push(root.clone());
    } else if synthetic.contains(&place.local) {
        out.push(synthetic_name(&TransientPlace::new(tcx, place)));
    }
    out.dedup();
    out
}

/// What a store through the reference `local` changes: the places its
/// loans borrow, on their drawn columns (the deepest one and its variable).
pub(crate) fn written_through(facts: &BodyFacts, local: Local) -> Vec<String> {
    let Some(name) = facts.bindings.locals.get(&local) else { return Vec::new() };
    let lenders = facts.loans.iter().filter(|l| l.kind == "mut" && (l.holders.contains(name) || l.direct_holder.as_ref() == Some(name)))
        .map(|l| l.lender.as_str());
    lender_columns(lenders, |path| column_of(facts, path))
}

/// The columns that draw what a set of mutable loans borrow: each
/// lender's own column and its variable's (`self.a` and `self` for
/// `*self.a`).
pub(crate) fn lender_columns<'l>(lenders: impl Iterator<Item = &'l str>, column_of: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for lender in lenders {
        let lender = lender.trim_start_matches('*');
        out.extend(column_of(lender));
        out.extend(column_of(lender.split(['.', '[']).next().unwrap_or(lender)));
    }
    out.sort();
    out.dedup();
    out
}

/// One body's indexes for the attachment rules.
#[derive(Default)]
pub(crate) struct AttachCtx {
    pub records: Vec<EffectRec>,
    pub by_location: BTreeMap<rustc_middle::mir::Location, Vec<usize>>,
    drops: BTreeMap<usize, Vec<(String, Option<Local>, DropEffect)>>,
    loan_ends: BTreeMap<usize, BTreeMap<String, LoanEnds>>,
    reassignments: BTreeMap<usize, BTreeSet<String>>,
    /// Stores into a part of a column's local (`grid[1][0] = 7`, `*p = 2`,
    /// `b.f = 1.5`): per sample, the column and the part as written.
    part_assignments: BTreeMap<usize, BTreeMap<String, String>>,
    /// Locals each location stores into (an assignment, a call's return).
    pub writes: BTreeMap<rustc_middle::mir::Location, BTreeSet<Local>>,
}

/// One effect per place, kind and row: the coverage census keys an
/// annotation to the effects on a row, and two copies of one would make
/// its key ambiguous.
fn push_effect(effects: &mut Vec<ModelEffect>, effect: ModelEffect) {
    if !effects.iter().any(|e| e.place == effect.place && e.kind == effect.kind && e.row == effect.row) {
        effects.push(effect);
    }
}

fn hir_label(hir: rustc_hir::HirId) -> String {
    format!("{}:{}", hir.owner.def_id.local_def_index.as_u32(), hir.local_id.as_u32())
}

/// The roles a fact gives its places, in the coverage census's kinds, on
/// the columns that draw them (`items` for `items[_]`, `r` for `*r`).
fn roles(facts: &BodyFacts, ev: &Ev) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = match &ev.fact {
        Fact::Init { path, .. } => vec![(path.clone(), "Init")],
        Fact::Move { path, to, .. } => vec![(path.clone(), "Move"), (to.clone(), "Init")],
        Fact::Copy { path, to, .. } => vec![(path.clone(), "Copy"), (to.clone(), "Init")],
        Fact::Borrow { lender, holder, .. } => vec![(lender.clone(), "Lend"), (holder.clone(), "Borrow")],
        Fact::BorrowEnd { lender, holder, .. } => vec![(lender.clone(), "Release"), (holder.clone(), "HolderEnd")],
        Fact::HoldEnd { holder, .. } => vec![(holder.clone(), "HolderEnd")],
        Fact::Repoint { holder, .. } => vec![(holder.clone(), "Borrow")],
        Fact::Drop { path, .. } => vec![(path.clone(), "Drop")],
        Fact::ScopeEnd { path, .. } => vec![(path.clone(), "ScopeEnd")],
        Fact::TempDrop { .. } => vec![("(temporary)".to_owned(), "TempDrop")],
    };
    if matches!(ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) {
        out.extend(ev.end_places.iter().map(|p| (p.name.clone(), "HolderEnd")));
    }
    let mut extra = Vec::new();
    for (place, role) in &mut out {
        let bare = place.trim_start_matches('*');
        // A holder behind a reference (`*z` after `*z = &c`) is the place
        // that reference borrows (`y` in `let z = &mut y`): the reference
        // stored there holds the loan.
        if place.starts_with('*') && matches!(*role, "Borrow" | "HolderEnd") {
            let reference = bare.split(['.', '[']).next().unwrap_or(bare);
            if let Some((&local, _)) = facts.bindings.locals.iter().find(|(_, name)| name.as_str() == reference) {
                extra.extend(written_through(facts, local).into_iter().map(|c| (c, *role)));
            }
        }
        let column = column_of(facts, bare).unwrap_or_else(|| bare.to_owned());
        // A field's effect is also its variable's (`c.x` lent by println!
        // lends part of `c`).
        let root = column.split(['.', '[']).next().unwrap_or(&column).to_owned();
        if root != column && column_of(facts, &root).is_some() { extra.push((root, *role)); }
        *place = column;
    }
    out.extend(extra);
    out.retain(|(place, _)| !place.is_empty());
    out.sort();
    out.dedup();
    out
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
    /// The loans its value keeps borrowed (`Cell::holds`).
    pub holds: Vec<usize>,
}

impl Drawn {
    pub(crate) fn of(cell: RowCell<'_>) -> Self {
        let (init, partial, lent, reference_live, holds) = match cell {
            Ok(cell) => (cell.init, cell.parts.is_some(), &cell.lent, cell.reference_live(), cell.holds.clone()),
            Err(cell) => (cell.init, !cell.absent.is_empty() || !cell.maybe_absent.is_empty(), &cell.lent,
                cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()), cell.holds.iter().copied().collect()),
        };
        let init = match init {
            Init::Own => "own", Init::Moved => "moved", Init::Maybe => "maybe",
            Init::Partly => "partly", Init::Unassigned => "unassigned",
        };
        Self { init, partial, lent: lent.iter().map(|l| (l.loan, l.kind)).collect(), reference_live, holds }
    }

    fn has_value(&self) -> bool {
        matches!(self.init, "own" | "maybe" | "partly")
    }

    pub(crate) fn permission(&self) -> Permission {
        Permission {
            init: self.init, partial: self.partial,
            // (A closure's unique capture, `kind == "unique"`, excludes every
            // other use as a mutable loan does: rustc's E0501.)
            shared: self.lent.iter().any(|(_, kind)| super::semantics::LoanKind::from_fact(kind) == super::semantics::LoanKind::Shared),
            mutable: self.lent.iter().any(|(_, kind)| super::semantics::LoanKind::from_fact(kind).exclusive()),
            reference_live: self.reference_live,
        }
    }
}

impl Permission {
    pub(crate) fn has_value(&self) -> bool {
        matches!(self.init, "own" | "maybe" | "partly")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectKind { Init, Move, Copy, Borrow, BorrowEnd, HoldEnd, Repoint, Drop, ScopeEnd, StorageDead, TempDrop, ValueTransfer }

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

/// The drop attached to this exact MIR sample. Permission changes cannot
/// distinguish a replacement from cleanup on an exit edge.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DropEffect {
    pub how: &'static str,
    pub at_reassign: bool,
    /// Drop elaboration guards this whole value or this particular field.
    pub flag: bool,
    pub occurrence: Occurrence,
}

/// Ended loan identities and the place's role in each end.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct LoanEnds {
    pub held: BTreeSet<usize>,
    pub lent: BTreeSet<usize>,
    /// This holder stops carrying the loan; another holder keeps it live.
    pub stopped: BTreeSet<usize>,
    /// The end is on a SwitchInt successor, not unconditional at the fork.
    pub conditional: BTreeSet<usize>,
}

/// A point on one place's leg where a dot belongs: its drawn state changes,
/// or a fact effect acts on the place there.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelBoundary {
    /// Exact MIR sample, including its CFG edge; None for structural marks.
    pub sample: Option<usize>,
    #[serde(skip)]
    pub branch: Option<rustc_hir::HirId>,
    pub row: usize,
    pub leg: String,
    pub changed: bool,
    pub selection: Selection,
    /// The attachment rule that made a changed sample an effect, if no fact
    /// sits on it directly.
    pub attachment: Option<Attachment>,
    /// The MIR location of the sample's effect, when it has one.
    #[serde(skip)]
    pub at: Option<rustc_middle::mir::Location>,
    pub effects: BTreeSet<EffectKind>,
    pub drops: Vec<DropEffect>,
    /// Ended loans attached to this compiler sample, including ends with no arrow.
    pub loan_ends: LoanEnds,
    /// An actual Init(reassign) fact for this column at this compiler sample.
    pub reassigned_value: bool,
    /// The part of the place an Init(reassign) fact at this compiler sample
    /// stores into (`grid[_][_]`, `*p`, `b.f`), when it isn't the whole place.
    pub assigned_part: Option<String>,
    /// An exit (or a storage end) on a path where the place's `let` hasn't
    /// finished (no read of the completed binding reaches it): the leg ends
    /// here, but the binding doesn't exist on this path, so it has no scope
    /// to leave.
    pub unbound: bool,
    /// The leg structure the MIR sample sits on (arm entry, exit route, …),
    /// or the structural boundary (fork, join, fn entry and exit, cleanup).
    pub structure: &'static str,
}

/// Where a model observation's full `StateTable` cell lives (an observed
/// `SegmentPoint`, or a branch's `Join` snapshot).
#[derive(Clone, Copy, Debug)]
pub(crate) enum CellRef {
    Point(SegmentPoint),
    Join(rustc_hir::HirId),
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlaceModel {
    pub name: String,
    /// The MIR local the place is (its root, for a field column), when the
    /// place is one binding's: same-name bindings are different places.
    pub local: Option<usize>,
    /// The MIR locals represented by this place (used to query `StateTable`).
    #[serde(skip)]
    pub locals: BTreeSet<Local>,
    /// Last observed `CellRef` per `(leg, row)` (the state after `row`).
    #[serde(skip)]
    pub cell_after: BTreeMap<(String, usize), CellRef>,
    /// Compiler joins at each drawn seam, including undivided places.
    /// Several nested joins may share a row; retain every identity.
    #[serde(skip)]
    pub join_cells: BTreeMap<(String, usize), Vec<rustc_hir::HirId>>,
    /// First observed input `SegmentPoint` per `(leg, row)` (the state before `row`).
    #[serde(skip)]
    pub cell_before: BTreeMap<(String, usize), SegmentPoint>,
    /// Per leg (`leg_label`), its intervals in leg order.
    pub legs: BTreeMap<String, Vec<Interval<Permission>>>,
    /// How many samples the selection rule put in each class.
    pub selections: BTreeMap<Selection, usize>,
    /// Changed samples counted as effects by an attachment rule, per rule.
    pub attachments: BTreeMap<Attachment, usize>,
    /// Rows of the `Unexplained` samples (each one listed by the census).
    pub unexplained: Vec<usize>,
    /// Rows where the place starts holding a loan (it receives a borrow),
    /// with the MIR location of that sample.
    #[serde(skip)]
    pub borrow_receipts: Vec<(usize, rustc_middle::mir::Location)>,
    pub boundaries: Vec<ModelBoundary>,
    /// Branches (by their join row, or `None` with no join) where this
    /// place's own timeline forks.
    pub forks: Vec<Option<usize>>,
    /// Rows where the place has no cell between two cells with a value.
    pub holes: Vec<usize>,
    /// Per leg, the row ranges inside the place's extent where it has no
    /// observed cell (`[from, to)`, from the first point without a cell to
    /// the next point with a value): never stroke through these.
    pub unobserved: BTreeMap<String, Vec<(usize, usize)>>,
    /// D11: per row, the leg that is live for this place and its state after
    /// the row (`live_rows`). The renderer reads this instead of ranking legs.
    pub live: BTreeMap<usize, LiveRow>,
    /// `forks`, with the join rows of `BodyModel::branch_rows` where the
    /// table has none (loops, branches whose other arms leave), for a
    /// renderer that takes its branch rows from the model.
    pub arm_forks: Vec<Option<usize>>,
    /// Display rows carried along a leg with no MIR cell of their own (the
    /// same-leg propagation rule): per leg, each carried row and the row of
    /// the MIR cell (on that leg) whose state it carries.
    pub carried: BTreeMap<String, Vec<Carried>>,
    /// Per row, the `Cell::holder_sources` map (`holder_name -> loan_ids`)
    /// carried from the state table so renderers can state holder sources.
    pub holder_sources: BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>,
}

/// A row a leg's state is carried to: from the MIR cell at `from` on the
/// same leg (`at`, its location), to the next effect, join or fork row.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Carried {
    pub row: usize,
    pub from: usize,
    pub at: Option<String>,
    pub to: &'static str,
}

/// An explicit or indirect write carried into the `DrawModel` (from
/// `BodyFacts::writes` and MIR writes through `&mut` references).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ModelWrite {
    pub row: usize,
    pub at: String,
    /// The written column (`x`, `p.a`), when the write targets a column directly.
    pub dest: Option<String>,
    /// The `&mut` reference column written through (`*r = ...`, `self.n = ...`).
    pub through_ref: Option<String>,
    /// Columns whose values are mutated through `through_ref`.
    pub written_targets: Vec<String>,
    pub copy: bool,
    pub direct: bool,
    pub replacing_how: Option<&'static str>,
}

/// A pattern binding borrows a projected payload at this assignment. Its
/// parent loan may have started at the match head; that is a different effect.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PayloadBorrow {
    pub at: String,
    pub column: String,
    pub label: String,
    pub mutable: bool,
}

/// A compiler temporary tracked as a model place (`BodyFacts::temps` and
/// `Fact::TempDrop`), linking `Lender::Temporary(local)` to its synthetic place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TempPlaceModel {
    pub local: usize,
    pub name: String,
    pub row: usize,
    pub extended: bool,
    pub held_by: Vec<String>,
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
pub(crate) struct ReleaseNote {
    pub body: String,
    pub at: Option<String>,
    pub edge: Option<String>,
    pub arrow: Arrow,
    pub leg: String,
    pub condition: String,
    pub holder_proven: bool,
    pub samples: Vec<usize>,
}

#[derive(Debug, Serialize)]
pub(crate) struct BodyModel {
    pub function: String,
    pub call_kinds: BTreeMap<String, super::semantics::CallKind>,
    pub first_line: usize,
    pub last_line: usize,
    pub places: BTreeMap<String, PlaceModel>,
    /// The places by MIR local (`place_key(name, local)`): one per binding,
    /// so same-name bindings stay apart. A field column is keyed by its
    /// root local. `places` keeps a by-name entry for each name (merged
    /// when several bindings share it).
    pub places_by_local: BTreeMap<String, PlaceModel>,
    pub arrows: Vec<Arrow>,
    /// One occurrence record per arrow emitted (`ArrowRecord`).
    pub arrow_records: Vec<ArrowRecord>,
    /// Ends on a different path from the holder's drawn continuation (D10/D12).
    pub release_notes: Vec<ReleaseNote>,
    /// Exact source/receiver clauses keyed by MIR local and occurrence.
    pub transfers: Vec<transfers::Transfer>,
    pub coverage: Coverage,
    /// The function's first line, as the annotation census names it.
    pub fn_line: usize,
    /// Every effect with the row the model draws it on, for the clause
    /// coverage census (`RV3_DRAW_MODEL_EFF`).
    pub effects: Vec<ModelEffect>,
    /// Each branch's fork and join rows, keyed as leg labels key branches
    /// (`{:?}` of the branch's local id). The join row is the table's, or
    /// where the branch's arms actually end when the table has none: a
    /// loop's last row, or the exit row of the arm that goes on when its
    /// siblings leave (`break`, `return`, `let … else`).
    pub branch_rows: BTreeMap<String, (Option<usize>, Option<usize>)>,
    /// Parameter columns and their whole MIR argument's Copy classification.
    /// Fields arrive with that argument, never as separate caller transfers.
    pub params: BTreeMap<String, ParamPart>,
    /// Whether the body's MIR return type is `()`.
    pub return_is_unit: bool,
    /// Whether the body's MIR return type is `Copy`.
    pub return_is_copy: bool,
    pub return_is_ref: bool,
    /// Explicit and write-through-reference writes in this body.
    pub writes: Vec<ModelWrite>,
    pub payload_borrows: Vec<PayloadBorrow>,
    /// Tracked temporaries keyed by MIR local index (`Lender::Temporary`).
    pub temporaries: BTreeMap<usize, TempPlaceModel>,
}

/// A column belonging to a MIR argument, either the whole or a field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ParamPart {
    pub arg: String,
    pub whole: bool,
    /// Copy-ness of the whole argument, not the field's type.
    pub copy: bool,
}

pub(crate) fn leg_label(leg: &[SourceArm]) -> String {
    leg.iter().map(|arm| format!("{:?}.{}", arm.branch.local_id, arm.index)).collect::<Vec<_>>().join("/")
}

/// Qualify an edge using compiler control identity, never source text.
fn release_condition(tcx: TyCtxt<'_>, body: &Body<'_>, at: rustc_middle::mir::Location, leg: &[SourceArm]) -> String {
    let hir = body.location_to_hir_id(at);
    let mut child = hir;
    let mut guard = None;
    for (parent, node) in tcx.hir_parent_iter(hir) {
        match node {
            rustc_hir::Node::Arm(arm) if arm.guard.is_some_and(|g| g.hir_id == child) => guard = Some(parent),
            rustc_hir::Node::Expr(expr) => {
                if let rustc_hir::ExprKind::Match(_, arms, _) = expr.kind {
                    if let Some(index) = arms.iter().position(|arm| Some(arm.hir_id) == guard) {
                        if leg.iter().any(|selected| selected.branch == parent && selected.index != index) {
                            return "If this match guard fails".to_owned();
                        }
                    }
                }
            }
            _ => {}
        }
        child = parent;
    }
    if is_macro_expansion(body.source_info(at).span) {
        "On an alternative path inside this macro invocation".to_owned()
    } else {
        "On an alternative control-flow path from this row".to_owned()
    }
}

/// Use the same model leg for a boundary and the release that explains it.
fn canonical_sample_leg(
    sample: &Sample, index: usize, continuations: &[SourceArm],
    resumes: &[(SourceArm, rustc_middle::mir::Location)], exit_paths: &BTreeMap<usize, SourceArm>,
    nesting: &[(rustc_hir::HirId, usize)],
    after_join: &dyn Fn(rustc_middle::mir::Location, rustc_middle::mir::Location) -> bool,
) -> Vec<SourceArm> {
    let at = point_locations(sample.output).first().copied();
    let mut leg: Vec<_> = sample.leg.iter().copied().filter(|arm| !continuations.contains(arm)
        && !resumes.iter().any(|(r, to)| r == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
    if let Some(arm) = exit_paths.get(&index).filter(|arm| !continuations.contains(arm)) { leg.push(*arm); }
    leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
        arm.branch.local_id.as_usize(), arm.index));
    leg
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
fn effect_places<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, ev: &Ev,
) -> Vec<String> {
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
    // T2 + projected loans through `&mut`: resolve MIR places directly so
    // enum payloads `(opt as Some).0`, slice elements `br[_]` and deref fields
    // `(*self).other` / `(*r).items` attach to their base column.
    match &ev.fact {
        Fact::Move { .. } | Fact::Copy { .. } => {
            if let Some((place, _)) = fact_transfer(tcx, body, facts, ev) {
                if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
            }
            if let Some(local) = ev.place_local {
                if let Some(name) = facts.bindings.locals.get(&local) {
                    if !out.iter().any(|c| c == name || c.starts_with(&format!("{name}."))) {
                        out.push(name.clone());
                    }
                }
            }
        }
        Fact::Borrow { loan, holder, .. } if holder != "<temp>" => {
            if let Some(info) = facts.loans.iter().find(|info| info.loan == *loan) {
                if let Some(place) = borrowed_place(tcx, body, bwf, info) {
                    if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
                } else if let Some(local) = info.lender_local {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        Fact::BorrowEnd { loan, .. } => {
            if let Some(info) = facts.loans.iter().find(|info| info.loan == *loan) {
                if let Some(place) = borrowed_place(tcx, body, bwf, info) {
                    if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
                } else if let Some(local) = info.lender_local {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        Fact::Init { .. } | Fact::Drop { .. } | Fact::ScopeEnd { .. } => {
            if out.is_empty() {
                if let Some(local) = ev.place_local {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        _ => {}
    }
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

/// The source row where an arm begins: its `then` or `else` block (`} else
/// {`), its match arm's pattern, its `let … else`'s `else`. A switch edge's
/// effects (a loan that dies entering the arm) are drawn there, never on
/// the arm's first statement.
pub(crate) fn arm_entry_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<usize> {
    use rustc_hir::{ExprKind, Node};
    let span = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then.span) } else { els.map(|e| e.span) },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.pat.span),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|e| e.span) } else { Some(stmt.pat.span) },
        _ => None,
    }?;
    (!span.from_expansion()).then(|| tcx.sess.source_map().lookup_char_pos(span.lo()).line)
}

/// An arm's last source row: its block's closing brace (`} else {` for an
/// `if`'s first arm), a match arm's body end, a `let … else` block's end.
/// (An `if` with no `else`: its implicit `else` ends with the `if`.)
pub(crate) fn arm_end_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<usize> {
    use rustc_hir::{ExprKind, Node};
    let span = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then.span) } else { Some(els.map_or(expr.span, |e| e.span)) },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.body.span),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|e| e.span) } else { None },
        _ => None,
    }?;
    (!span.from_expansion()).then(|| tcx.sess.source_map().lookup_char_pos(span.hi()).line)
}

/// The row of the `break` or `continue` an arm ends with (its block's
/// last expression, through nested blocks), when it has one, and the span
/// of the loop or block it leaves. MIR keeps no location for a
/// `continue`'s jump (its goto has no span), and the drops on a `break`'s
/// or `continue`'s way out carry their scopes' closing braces: on the
/// arm's leg they run on this row, as the path leaves.
pub(crate) fn arm_jump_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<(usize, rustc_span::Span)> {
    use rustc_hir::{Block, Expr, ExprKind, Node, StmtKind};
    fn tail<'a>(block: &'a Block<'a>) -> Option<&'a Expr<'a>> {
        block.expr.or_else(|| match block.stmts.last()?.kind {
            StmtKind::Expr(e) | StmtKind::Semi(e) => Some(e),
            _ => None,
        })
    }
    let mut expr = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then) } else { els },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.body),
            _ => None,
        },
        _ => None,
    }?;
    while let ExprKind::Block(b, _) = expr.kind {
        expr = tail(b)?;
    }
    let target = match expr.kind {
        ExprKind::Continue(dest) => dest.target_id.ok(),
        ExprKind::Break(dest, _) if !matches!(expr.span.desugaring_kind(),
            Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop)) => dest.target_id.ok(),
        _ => None,
    }?;
    (!expr.span.from_expansion()).then(|| (tcx.sess.source_map().lookup_char_pos(expr.span.lo()).line, tcx.hir_span(target)))
}

/// The key of a place in `BodyModel::places_by_local`: its column name and
/// its MIR local.
pub(crate) fn place_key(name: &str, local: Local) -> String {
    format!("{name}@{}", local.index())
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

/// The deepest drawn column containing a MIR `Place`: exact lookup by MIR
/// `Local` and `facts.projected_columns` prefix, falling back to the local's
/// root binding column. Never parses source strings.
pub(crate) fn column_of_place<'tcx>(tcx: TyCtxt<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<String> {
    let root = facts.bindings.locals.get(&place.local)?;
    let slot = TransientPlace::new(tcx, place);
    let deepest = facts.projected_columns.iter().filter(|((local, _), _)| *local == place.local)
        .flat_map(|((_, column), places)| places.iter().filter(|p| slot.projection.starts_with(&p.projection))
            .map(move |p| (p.projection.len(), column)))
        .max_by_key(|(len, _)| *len);
    Some(deepest.map_or_else(|| root.clone(), |(_, column)| column.clone()))
}

/// Maps a `ValueFlow` `(Local, &[ReturnPart])` binding destination to the
/// deepest drawn column (e.g., `t.1` for `(a, b)`, `opt` for `Some(x)`).
pub(crate) fn column_of_return_path(facts: &BodyFacts, local: Local, path: &[super::value_flow::ReturnPart]) -> Option<String> {
    use super::value_flow::ReturnPart;
    let root = facts.bindings.locals.get(&local)?.clone();
    let mut best = root.clone();
    let mut current = root;
    for part in path {
        match part {
            ReturnPart::Tuple(i) => current = format!("{current}.{i}"),
            ReturnPart::Field(_, field) => current = format!("{current}.{field}"),
            ReturnPart::Variant(..) | ReturnPart::Array(_) => break,
        }
        if facts.columns.iter().any(|c| c.local == local && c.name == current) {
            best = current.clone();
        }
    }
    Some(best)
}

/// Whether a MIR type carries any non-`'static` lifetime (a reference or a
/// carrier holding one).
fn has_non_static_region<'tcx>(ty: rustc_middle::ty::Ty<'tcx>) -> bool {
    ty.walk().any(|arg| matches!(arg.kind(), rustc_middle::ty::GenericArgKind::Lifetime(r) if !r.is_static()))
}

/// Finds the unique non-cleanup MIR definition (assignment or returning call)
/// of a temporary local.
enum SingleDef<'a, 'tcx> {
    Assign(&'a Rvalue<'tcx>),
    Call {
        at: rustc_middle::mir::Location,
        func: &'a rustc_middle::mir::Operand<'tcx>,
        args: &'a [rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
        destination: Place<'tcx>,
        fn_span: rustc_span::Span,
        target: rustc_middle::mir::BasicBlock,
    },
}

fn single_temp_def<'a, 'tcx>(body: &'a Body<'tcx>, local: Local) -> Option<SingleDef<'a, 'tcx>> {
    let mut found: Option<SingleDef<'a, 'tcx>> = None;
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        for stmt in &data.statements {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if assign.0.local != local { continue; }
            if !assign.0.projection.is_empty() || found.is_some() { return None; }
            found = Some(SingleDef::Assign(&assign.1));
        }
        if let TerminatorKind::Call { func, args, destination, fn_span, target, .. } = &data.terminator().kind {
            if destination.local != local { continue; }
            if !destination.projection.is_empty() || found.is_some() { return None; }
            let target = (*target)?;
            found = Some(SingleDef::Call { at: body.terminator_loc(block), func, args, destination: *destination, fn_span: *fn_span, target });
        }
    }
    found
}

/// A projected fact column may have no separate layout column (for
/// example a field behind a reference). Supply its typed root as well;
/// the renderer selects an existing endpoint without parsing a path name.
fn source_columns<'tcx>(tcx: TyCtxt<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Vec<String> {
    let mut columns: Vec<_> = column_of_place(tcx, facts, place).into_iter().collect();
    if let Some(root) = facts.bindings.locals.get(&place.local) {
        if !columns.contains(root) { columns.push(root.clone()); }
    }
    columns
}

/// The referent of an argument, through single-definition reborrows and
/// standard deref coercions. Preserve Box's typed pointee; a String's str
/// view remains a borrow of its contents. Unknown/custom calls stop tracing.
fn standard_deref_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, base: Place<'tcx>) -> Option<Place<'tcx>> {
    let ty = base.ty(body, tcx).ty;
    if ty.is_box() { Some(tcx.mk_place_deref(base)) }
    else if ty.ty_adt_def().is_some_and(|def| tcx.is_lang_item(def.did(), rustc_hir::LangItem::String)) { Some(base) }
    else { None }
}

fn argument_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, argument: Place<'tcx>) -> Option<Place<'tcx>> {
    fn resolve<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
        p: Place<'tcx>, seen: &mut BTreeSet<Local>) -> Option<Place<'tcx>> {
        if facts.bindings.locals.contains_key(&p.local) { return Some(p); }
        if !seen.insert(p.local) { return None; }
        match single_temp_def(body, p.local)? {
            SingleDef::Assign(rv) => {
                let (source, borrow) = projected_source(tcx, rv, &p.projection)?;
                if borrow.is_some() { return None; }
                resolve(tcx, body, facts, source, seen)
            }
            SingleDef::Call { func, args, .. } if p.projection.as_slice() == [ProjectionElem::Deref]
                && call_protocol(tcx, func) == Some("deref") => {
                let arg = args.first()?.node.place()?;
                let base = resolve(tcx, body, facts, tcx.mk_place_deref(arg), seen)?;
                standard_deref_referent(tcx, body, base)
            }
            _ => None,
        }
    }
    if !argument.ty(body, tcx).ty.is_ref() { return None; }
    resolve(tcx, body, facts, tcx.mk_place_deref(argument), &mut BTreeSet::new())
}

/// A uniquely identified argument referent for one loan. This is useful
/// when an opaque callee has a single region origin, but the argument has
/// undergone a deref coercion since that loan's original issuance.
fn loan_argument_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    at: rustc_middle::mir::Location, info: &LoanInfo) -> Option<Place<'tcx>> {
    let TerminatorKind::Call { args, .. } = &body[at.block].terminator().kind else { return None };
    let mut candidates = Vec::new();
    for arg in args {
        if let Some(p) = arg.node.place().and_then(|p| argument_referent(tcx, body, facts, p))
            .filter(|p| Some(p.local) == info.lender_local) {
            if !candidates.contains(&p) { candidates.push(p); }
        }
    }
    (candidates.len() == 1).then(|| candidates[0])
}

/// Identify a result slot's one actual input, not every input constrained by
/// its region. Ambiguous or unknown local bodies do not prove a transfer.
fn slot_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    func: &rustc_middle::mir::Operand<'tcx>, args: &[rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
    result: &super::CallHolderResult, slot: &super::CallHolderSlot,
    summary: Option<&BTreeSet<super::call_relationships::ReturnSource>>) -> Option<Place<'tcx>> {
    use super::call_relationships::Projection;
    if slot.place.local != result.destination.local || !result.destination.projection.is_empty() { return None; }
    let suffix = slot.place.projection.strip_prefix(result.destination.projection.as_slice())?;
    let path: Option<Vec<_>> = suffix.iter().map(|p| match p {
        EndProjection::Field(i) => Some(Projection::Field(*i)),
        EndProjection::Downcast(i) => Some(Projection::Variant(*i)),
        EndProjection::Deref => Some(Projection::Deref),
        _ => None,
    }).collect();
    let path = path?;
    let result = super::call_relationships::project(tcx, body, Place::from(Local::from_usize(result.destination.local)), &path)?;
    call_result_referent(tcx, body, facts, func, args, result, &path, summary)
}

/// The same exact summary applies when a returned reference is forwarded
/// into another call or holder rather than assigned directly to a slot.
fn call_result_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    func: &rustc_middle::mir::Operand<'tcx>, args: &[rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
    result: Place<'tcx>, path: &[super::call_relationships::Projection],
    summary: Option<&BTreeSet<super::call_relationships::ReturnSource>>) -> Option<Place<'tcx>> {
    use super::call_relationships::ReturnSource;
    if path.is_empty() && call_protocol(tcx, func) == Some("deref") {
        let base = args.first()?.node.place().and_then(|p| argument_referent(tcx, body, facts, p))?;
        return standard_deref_referent(tcx, body, base);
    }
    let sources = if path.is_empty() { summary.cloned().or_else(|| super::call_relationships::result_slot_sources(tcx, func, &path)) }
        else { super::call_relationships::result_slot_sources(tcx, func, &path) }?;
    if sources.len() != 1 { return None; }
    let ReturnSource::Input { index, projection, string_contents } = sources.first()? else { return None };
    let argument = args.get(*index)?.node.place()?;
    let source = super::call_relationships::project(tcx, body, argument, projection)?;
    let source_ty = tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty);
    let result_ty = tcx.erase_and_anonymize_regions(result.ty(body, tcx).ty);
    if source_ty == result_ty || *string_contents && source_ty.is_ref() {
        argument_referent(tcx, body, facts, source)
    } else if *string_contents || result_ty.is_ref() && result_ty.builtin_deref(true) == Some(source_ty) {
        // The summary names the borrowed place itself, not a reference load.
        let reference = tcx.mk_place_deref(argument);
        let suffix = source.projection.strip_prefix(reference.projection.as_slice())?;
        argument_referent(tcx, body, facts, argument).map(|p| p.project_deeper(suffix, tcx))
    } else { None }
}

/// Whether a call's return local flows **by value** (never through a fresh
/// `&temp` / `&mut temp` borrow of an owned temporary) to a target store
/// statement (`target_store`), a target consumer call (`target_call`), or
/// `RETURN_PLACE` (`target_store.is_none() && target_call.is_none()`).
///
/// Reborrows of a reference-typed return value (`_2 = &(*_3)` where `_3: &str`)
/// are allowed because `_3` is already a reference; fresh borrows of an owned
/// temporary (`_1 = &_2` for `let r = &String::from("e")` or `label().is_empty()`)
/// are NOT by-value transfers of the temporary's value.
fn call_result_flows_by_value<'tcx>(
    body: &Body<'tcx>,
    runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    call_local: Local,
    target_store: Option<rustc_middle::mir::Location>,
    target_call: Option<rustc_middle::mir::Location>,
) -> bool {
    let mut locals = BTreeSet::from([call_local]);
    for _ in 0..8 {
        let before = locals.len();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup || !runs.contains(&bb) { continue; }
            for (i, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                let at = rustc_middle::mir::Location { block: bb, statement_index: i };
                let uses_by_value = match &a.1 {
                    Rvalue::Use(op) | Rvalue::Cast(_, op, _) => op.place().is_some_and(|p| locals.contains(&p.local)),
                    Rvalue::Aggregate(_, ops) => ops.iter().any(|op| op.place().is_some_and(|p| locals.contains(&p.local))),
                    Rvalue::Ref(_, _, p) => p.projection.first() == Some(&ProjectionElem::Deref)
                        && body.local_decls[p.local].ty.is_ref()
                        && locals.contains(&p.local),
                    _ => false,
                };
                if !uses_by_value { continue; }
                if target_store == Some(at) { return true; }
                if target_store.is_none() && target_call.is_none() && a.0.local == rustc_middle::mir::RETURN_PLACE {
                    return true;
                }
                locals.insert(a.0.local);
            }
            if let Some(call_at) = target_call {
                if body.terminator_loc(bb) == call_at {
                    if let TerminatorKind::Call { args, .. } = &data.terminator().kind {
                        if args.iter().any(|a| a.node.place().is_some_and(|p| locals.contains(&p.local))) {
                            return true;
                        }
                    }
                }
            }
        }
        if locals.len() == before { break; }
    }
    false
}

/// Follow a projected value through a MIR assignment. Shared by call-result
/// and return-provenance tracing so neither walk can discard the suffix.
fn projected_source<'tcx>(tcx: TyCtxt<'tcx>, rv: &Rvalue<'tcx>, suffix: &[rustc_middle::mir::PlaceElem<'tcx>])
    -> Option<(Place<'tcx>, Option<&'static str>)>
{
    use rustc_middle::mir::{AggregateKind, BorrowKind, Operand};
    match rv {
        Rvalue::Use(op) => Some((op.place()?.project_deeper(suffix, tcx), None)),
        Rvalue::Ref(_, kind, p) if !matches!(kind, BorrowKind::Fake(_)) => {
            if let Some(rest) = suffix.strip_prefix(&[ProjectionElem::Deref]) {
                Some((p.project_deeper(rest, tcx), None))
            } else if suffix.is_empty() {
                Some((*p, Some(if matches!(kind, BorrowKind::Mut { .. }) { "mut" } else { "shared" })))
            } else { None }
        }
        Rvalue::Aggregate(kind, ops) => {
            let suffix = match (&**kind, suffix) {
                (AggregateKind::Adt(_, actual, ..), [ProjectionElem::Downcast(_, variant), rest @ ..]) if actual == variant => rest,
                (AggregateKind::Tuple | AggregateKind::Array(_), rest) => rest,
                (AggregateKind::Adt(def, ..), rest) if tcx.adt_def(*def).is_struct() => rest,
                _ => return None,
            };
            let (index, rest) = match suffix {
                [ProjectionElem::Field(field, _), rest @ ..] => (field.index(), rest),
                [ProjectionElem::ConstantIndex { offset, from_end, .. }, rest @ ..] =>
                    (if *from_end { ops.len().checked_sub(*offset as usize)? } else { *offset as usize }, rest),
                _ => return None,
            };
            let op = ops.iter().nth(index)?;
            let (Operand::Move(p) | Operand::Copy(p)) = op else { return None };
            Some((p.project_deeper(rest, tcx), None))
        }
        _ => None,
    }
}

struct TracedCall {
    at: rustc_middle::mir::Location,
    callee: String,
    protocol: Option<&'static str>,
    target: rustc_middle::mir::BasicBlock,
    from_expansion: bool,
    origin: CallResultOrigin,
}

/// Trace a temporary's exact value, retaining every typed projection and
/// distinguishing a fresh reference from a copied or moved result.
fn trace_temp_call<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, mut place: Place<'tcx>,
) -> Option<TracedCall> {
    let mut seen = BTreeSet::new();
    let mut borrow = None;
    loop {
        if facts.bindings.locals.contains_key(&place.local) || place.local == rustc_middle::mir::RETURN_PLACE || !seen.insert(place.local) {
            return None;
        }
        match single_temp_def(body, place.local)? {
            SingleDef::Call { at, func, fn_span, target, .. } => {
                return Some(TracedCall {
                    at, callee: callee_name(tcx, func, fn_span)?, protocol: occurrence_protocol(tcx, body, at),
                    target, from_expansion: fn_span.from_expansion(),
                    origin: CallResultOrigin { at: format!("{at:?}"), row: facts.call_relationships.call(at)?.row,
                        projection: result_projection(tcx, body, place)?, borrow },
                });
            }
            SingleDef::Assign(rv) => {
                let (source, reference) = projected_source(tcx, rv, &place.projection)?;
                place = source;
                borrow = borrow.or(reference);
            }
        }
    }
}

/// One traced origin of a value assigned to `RETURN_PLACE` (`_0`) (T3).
struct ReturnOrigin<'tcx> {
    from_col: String,
    place: Option<Place<'tcx>>,
    place_label: Option<String>,
    projected: bool,
    transfer: &'static str,
    via: Option<String>,
    copy_value: Option<bool>,
}

/// T3: traces an assignment to `_0` (`RETURN_PLACE`) back through single-def
/// reborrow temporaries, aggregates and exact callee summaries to the source column(s).
fn trace_return_sources<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, rhs: &Rvalue<'tcx>,
) -> Vec<ReturnOrigin<'tcx>> {
    use rustc_middle::mir::{BorrowKind, Operand};
    let typing_env = body.typing_env(tcx);
    let mut work: Vec<(Place<'tcx>, &'static str, Option<String>, BTreeSet<Local>, usize)> = Vec::new();
    match rhs {
        Rvalue::Use(Operand::Move(p)) => work.push((*p, "move", None, BTreeSet::new(), 0)),
        Rvalue::Use(Operand::Copy(p)) => work.push((*p, "copy", None, BTreeSet::new(), 0)),
        Rvalue::Ref(_, kind, p) if !matches!(kind, BorrowKind::Fake(_)) => {
            let how = if matches!(kind, BorrowKind::Mut { .. }) { "mut" } else { "shared" };
            work.push((*p, how, None, BTreeSet::new(), 0));
        }
        Rvalue::Aggregate(_, ops) => {
            for op in ops.iter() {
                match op {
                    Operand::Move(p) => work.push((*p, "move", None, BTreeSet::new(), 0)),
                    Operand::Copy(p) => work.push((*p, "copy", None, BTreeSet::new(), 0)),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    let mut out = Vec::new();
    while let Some((place, how, via, mut seen, depth)) = work.pop() {
        if depth > 8 || place.local == rustc_middle::mir::RETURN_PLACE { continue; }
        if let Some(col) = column_of_place(tcx, facts, place) {
            let ty = tcx.erase_and_anonymize_regions(place.ty(body, tcx).ty);
            let is_copy = matches!(how, "shared" | "mut") || tcx.type_is_copy_modulo_regions(typing_env, ty);
            let resolved = resolved_place_label(tcx, body, facts, place);
            out.push(ReturnOrigin {
                from_col: col,
                place: Some(place),
                place_label: resolved.as_ref().map(|(l, _)| l.clone()),
                projected: resolved.is_some_and(|(_, proj)| proj),
                transfer: how,
                via,
                copy_value: Some(is_copy),
            });
            continue;
        }
        if !seen.insert(place.local) { continue; }
        let Some(def) = single_temp_def(body, place.local) else { continue };
        match def {
            SingleDef::Assign(rv) => {
                if let Some((source, borrow)) = projected_source(tcx, rv, &place.projection) {
                    let how = borrow.unwrap_or(if how == "move" && matches!(rv, Rvalue::Use(Operand::Copy(_))) { "copy" } else { how });
                    work.push((source, how, via, seen, depth + 1));
                } else if let Rvalue::Aggregate(_, ops) = rv {
                    if place.projection.is_empty() {
                        for op in ops.iter() {
                            let Some(p) = op.place() else { continue };
                            work.push((p, if matches!(op, Operand::Copy(_)) { "copy" } else { "move" }, via.clone(), seen.clone(), depth + 1));
                        }
                    }
                }
            }
            SingleDef::Call { at, func, args, destination, fn_span, .. } => {
                // Only trace through a call back to a borrowed user column when
                // the body returns a non-'static borrow AND this call's output
                // carries a non-'static lifetime.
                if !facts.borrowed_result || fn_span.from_expansion() { continue; }
                let proto = call_protocol(tcx, func);
                if matches!(proto, Some("for-loop" | "try" | "closure-call")) { continue; }
                let out_ty = destination.ty(body, tcx).ty;
                if !has_non_static_region(out_ty) { continue; }
                let callee = callee_name(tcx, func, fn_span);
                let next_via = if matches!(proto, Some("deref")) {
                    via.clone()
                } else {
                    via.clone().or(callee)
                };
                // The typed standard Box/String deref operation is exact;
                // argument_referent rejects custom implementations.
                if proto == Some("deref") && (place.projection.is_empty()
                    || place.projection.as_slice() == [ProjectionElem::Deref] && matches!(how, "shared" | "mut")) {
                    if let Some(source) = argument_referent(tcx, body, facts, destination) {
                        let how = if out_ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" };
                        work.push((source, how, next_via, seen, depth + 1));
                        continue;
                    }
                }
                // 1) Exact callee-summarized return_lender (e.g., `String::as_str`).
                if let Some(end) = facts.call_relationships.call(at).and_then(|c| c.return_lender.as_ref()).filter(|_| place.projection.is_empty()
                    || place.projection.as_slice() == [ProjectionElem::Deref] && matches!(how, "shared" | "mut")) {
                    let local = Local::from_usize(end.local);
                    if let Some(col) = facts.bindings.locals.get(&local) {
                        let how = if matches!(how, "shared" | "mut") { how } else if out_ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" };
                        out.push(ReturnOrigin {
                            from_col: col.clone(),
                            place: None,
                            place_label: Some(end.name.clone()),
                            projected: !end.projection.is_empty(),
                            transfer: how,
                            via: next_via,
                            copy_value: Some(true),
                        });
                        continue;
                    }
                }
                // A lifetime restriction never proves an origin. Follow only
                // an exact, unambiguous callee result-place summary.
                use super::call_relationships::{Projection, ReturnSource};
                // The relationship layer also supplies exact standard String
                // view summaries. Their referent has a different type (str),
                // but is still the argument's contents, including for a
                // caller-owned String or a projected field behind &self.
                if place.projection.is_empty()
                    || place.projection.as_slice() == [ProjectionElem::Deref] && matches!(how, "shared" | "mut") {
                    if let Some(sources) = facts.call_relationships.call(at).and_then(|c| c.return_sources.as_ref()) {
                        if sources.len() == 1 {
                            if let Some(ReturnSource::Input { index, projection, string_contents: true }) = sources.first() {
                                if let Some(source) = args.get(*index).and_then(|a| a.node.place())
                                    .and_then(|p| super::call_relationships::project(tcx, body, p, projection)) {
                                    let source = if source.ty(body, tcx).ty.is_ref() { tcx.mk_place_deref(source) } else { source };
                                    work.push((source, "shared", next_via, seen, depth + 1));
                                    continue;
                                }
                            }
                        }
                    }
                }
                let path: Option<Vec<_>> = place.projection.iter().map(|p| match p {
                    ProjectionElem::Deref => Some(Projection::Deref),
                    ProjectionElem::Field(i, _) => Some(Projection::Field(i.index())),
                    ProjectionElem::Downcast(_, i) => Some(Projection::Variant(i.index())),
                    _ => None,
                }).collect();
                let Some(sources) = path.and_then(|path| super::call_relationships::result_slot_sources(tcx, func, &path)) else { continue };
                if sources.len() != 1 { continue; }
                let Some(ReturnSource::Input { index, projection, string_contents: false }) = sources.first() else { continue };
                let Some(arg) = args.get(*index).and_then(|a| a.node.place()) else { continue };
                let Some(source) = super::call_relationships::project(tcx, body, arg, projection) else { continue };
                let source_ty = tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty);
                let result_ty = tcx.erase_and_anonymize_regions(place.ty(body, tcx).ty);
                let next_how = if source_ty == result_ty { how }
                    else if result_ty.builtin_deref(true) == Some(source_ty) {
                        if result_ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" }
                    } else { continue };
                work.push((source, next_how, next_via, seen, depth + 1));
            }
        }
    }
    out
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
        // (Each effect's place name, kind, and MIR local when the fact names it.)
        let mut by_sample: BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>> = BTreeMap::new();
        let transfers = transfers::collect(tcx, body, facts);
        // Each drawn arm's executable edge into its conditional's join, with
        // the init state of every column on it (`Join::incoming`).
        let mut arm_ends: Vec<(SourceArm, usize)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if arm_ends.iter().any(|(a, _)| a == arm) { continue; }
                if let Some(end) = arm_end_row(tcx, *arm) { arm_ends.push((*arm, end)); }
            }
        }
        // Where each `let` binding with an initializer exists: from rustc's
        // ForLet read of the new binding (after its initializer has run) on,
        // until its storage ends. Per local, the reachable statement ranges
        // of each block (first, last).
        let mut binding_reads: BTreeMap<Local, Vec<(rustc_middle::mir::BasicBlock, usize, usize)>> = BTreeMap::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, statement) in data.statements.iter().enumerate() {
                let StatementKind::FakeRead(read) = &statement.kind else { continue };
                let (rustc_middle::mir::FakeReadCause::ForLet(_), place) = &**read else { continue };
                let Some(local) = place.as_local() else { continue };
                let ranges = binding_reads.entry(local).or_default();
                let mut work = vec![(block, statement_index)];
                while let Some((bb, from)) = work.pop() {
                    if ranges.iter().any(|&(b, first, _)| b == bb && first <= from) { continue; }
                    let statements = &body.basic_blocks[bb].statements;
                    let end = (from..statements.len()).find(|&i| matches!(statements[i].kind, StatementKind::StorageDead(l) if l == local));
                    ranges.push((bb, from, end.unwrap_or(statements.len())));
                    if end.is_none() { work.extend(body.basic_blocks[bb].terminator().successors().map(|to| (to, 0))); }
                }
            }
        }
        // Each arm that leaves through the `break` or `continue` it ends with.
        let mut arm_jumps: Vec<(SourceArm, usize)> = Vec::new();
        let mut jump_targets: Vec<(SourceArm, rustc_span::Span)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if arm_jumps.iter().any(|(a, _)| a == arm) { continue; }
                if let Some((row, target)) = arm_jump_row(tcx, *arm) {
                    arm_jumps.push((*arm, row));
                    jump_targets.push((*arm, target));
                }
            }
        }
        let join_edges: Vec<(SourceArm, BTreeMap<String, &'static str>)> = facts.joins.iter().flat_map(|(&branch, join)| join.incoming.iter()
            .filter(|edge| edge.runs).filter_map(move |edge| Some((SourceArm { branch, index: edge.arm? }, edge.state.clone())))).collect();
        // Field ends inherited from their struct's drop or storage end.
        let mut inherited_ends: BTreeSet<(usize, String)> = BTreeSet::new();
        // Field columns given a value by their parent's new whole value, at
        // that sample (the model's state there is "own").
        let mut reinit_fields: BTreeSet<(usize, String)> = BTreeSet::new();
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
        let mut arrow_records: Vec<ArrowRecord> = Vec::new();
        let mut release_samples = BTreeMap::new();
        let mut record_locs: Vec<Option<rustc_middle::mir::Location>> = Vec::new();
        // Blocks that run (arrj1's checked-only transfers): from the start,
        // without borrowck's imaginary edges (`FalseEdge`, `FalseUnwind`),
        // a switch on a constant only to its taken target, no cleanup.
        let runs = running_blocks(tcx, body);
        let typing_env = body.typing_env(tcx);
        let ret_ty = tcx.erase_and_anonymize_regions(body.return_ty());
        let return_is_unit = ret_ty.is_unit();
        let return_is_copy = tcx.type_is_copy_modulo_regions(typing_env, ret_ty);

        let body_name = tcx.def_path_str(function.body);
        let mut call_kinds = BTreeMap::new();
        for data in body.basic_blocks.iter() {
            if let TerminatorKind::Call { func, fn_span, .. } = &data.terminator().kind {
                if let Some(name) = callee_name(tcx, func, *fn_span) {
                    let kind = super::semantics::CallKind::of(tcx, func);
                    call_kinds.entry(name).and_modify(|old| {
                        if *old != kind { *old = super::semantics::CallKind::Unknown; }
                    }).or_insert(kind);
                }
            }
        }
        let callee_at = |at: rustc_middle::mir::Location| -> Option<String> {
            let data = body.basic_blocks.get(at.block)?;
            if at.statement_index != data.statements.len() { return None; }
            match &data.terminator().kind {
                TerminatorKind::Call { func, fn_span, .. } => callee_name(tcx, func, *fn_span),
                _ => None,
            }
        };
        let record = |arrow: &Arrow, at: Option<rustc_middle::mir::Location>, edge: Option<String>, transfer: Option<&'static str>| -> ArrowRecord {
            let moved = at.and_then(|at| transfer_at(body, at));
            let resolved = moved.and_then(|(p, _)| resolved_place_label(tcx, body, facts, p));
            let kind = match arrow {
                Arrow::Release { .. } => "release",
                Arrow::Return { .. } => transfer.or(moved.map(|(_, k)| k)).unwrap_or("return"),
                _ => transfer.or(moved.map(|(_, k)| k)).unwrap_or(match arrow {
                    Arrow::Move { .. } => "move", Arrow::Copy { .. } => "copy",
                    Arrow::Borrow { kind, .. } => kind, _ => "move",
                }),
            };
            let copy_value = moved.map(|(p, _)| {
                let ty = tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty);
                tcx.type_is_copy_modulo_regions(typing_env, ty)
            });
            let loan = match arrow {
                Arrow::Release { loan, .. } => Some(*loan),
                _ => None,
            };
            ArrowRecord {
                arrow: arrow.clone(), body: body_name.clone(), at: at.map(|l| format!("{l:?}")),
                place: moved.map(|(p, _)| format!("{p:?}")), place_label: resolved.as_ref().map(|(l, _)| l.clone()),
                // A call may have several operands. Its individual argument
                // records below supply the operand; the first argument alone
                // cannot identify a fact's payload.
                payload_label: moved.filter(|_| at.is_some_and(|at| at.statement_index < body[at.block].statements.len()))
                    .and_then(|(p, _)| payload_label(tcx, body, facts, p)),
                result_store: None,
                destination_label: at.and_then(|at| aggregate_destination(tcx, body, facts, at)),
                projected: resolved.is_some_and(|(_, proj)| proj),
                from_columns: moved.map_or_else(Vec::new, |(p, _)| source_columns(tcx, facts, p)),
                transfer: kind, edge, call: at.and_then(&callee_at), from_call: None, consumer: None, from_protocol: None,
                call_result: None, provenance_known: true,
                protocol: at.and_then(|at| occurrence_protocol(tcx, body, at)), via: None, loan, copy_value,
                value_type: moved.map(|(p, _)| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty)), staged_branch_result: false,
                release_leg: None, release_condition: None, release_holder_proven: false, release_remaining: Vec::new(), hold_end: false, release_samples: Vec::new(), release_columns: Vec::new(), release_holders: Vec::new(), continuing_holders: Vec::new(), continuing_iterator: false,
            }
        };
        // For the attachment rules: every drawable fact effect, by the MIR
        // locations of its occurrence (instruction, successor, exit).
        let mut ctx = AttachCtx::default();
        let mut effects: Vec<ModelEffect> = Vec::new();
        // Statics: a temporary holding a static's address names the static
        // (`GREETING`, `opaque_reborrow::EMPTY`) wherever it is used.
        let mut statics: BTreeMap<Local, String> = BTreeMap::new();
        for data in body.basic_blocks.iter() {
            for stmt in &data.statements {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                if let Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) = &assign.1 {
                    if let Some(def) = c.check_static_ptr(tcx) {
                        statics.insert(assign.0.local, tcx.def_path_str(def));
                    }
                }
            }
        }
        // Temporaries the facts track (`BodyFacts::temps`, which includes
        // every `TempDrop` place): the walk may draw them as synthetic
        // columns.
        let synthetic_locals: BTreeSet<Local> = facts.rows.iter().flat_map(|row| &row.facts)
            .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.local), _ => None })
            .chain(facts.temps.iter().map(|t| t.local)).collect();
        let line_of = |span: rustc_span::Span| tcx.sess.source_map().lookup_char_pos(span.source_callsite().lo()).line;
        let label_of = |location: rustc_middle::mir::Location| {
            let hir = body.location_to_hir_id(location);
            (hir_label(hir), crate::annotations::effect_ancestors(tcx, hir).into_iter().map(hir_label).collect::<Vec<_>>())
        };
        let mut sample_of: BTreeMap<SegmentPoint, Vec<usize>> = BTreeMap::new();
        for (index, sample) in samples.iter().enumerate() {
            sample_of.entry(sample.output).or_default().push(index);
        }
        for row in &facts.rows {
            for ev in &row.facts {
                let kind = EffectKind::of(&ev.fact);
                coverage.effects += 1;
                let places = effect_places(tcx, body, bwf, facts, ev);
                if ev.drop_route == DropRoute::Unwind {
                    coverage.not_drawn += 1;
                    continue;
                }
                let loan = match ev.fact {
                    Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => Some(loan),
                    _ => None,
                };
                let index = ctx.records.len();
                ctx.records.push(EffectRec { kind, places: places.clone(), loan });
                for at in [Some(ev.occurrence.at), ev.occurrence.successor, ev.occurrence.exit].into_iter().flatten() {
                    ctx.by_location.entry(at).or_default().push(index);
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
                let (hir, ancestors) = label_of(ev.display_location);
                let sample_row = |s: &Sample| match s.boundary {
                    LegBoundary::ArmEntry(arm) => arm_entry_row(tcx, arm).filter(|r| *r <= s.row).unwrap_or(s.row),
                    _ => s.row,
                };
                let drawn_row = found.map_or_else(|| cleanup.first().copied().unwrap_or(row.line), |found| sample_row(&samples[found[0]]));
                for (place, role) in roles(facts, ev) {
                    push_effect(&mut effects, ModelEffect { place, kind: role, row: drawn_row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
                let Some(found) = found else {
                    coverage.placed += 1;
                    for place in &places {
                        extra.entry(place.clone()).or_default().extend(cleanup.iter().map(|&r| (r, kind, "cleanup")));
                    }
                    continue;
                };
                coverage.placed += 1;
                // The local of the fact's own path, for the place that is that
                // path's column (same-name bindings are different places).
                let path_column = match &ev.fact {
                    Fact::Init { path, .. } | Fact::Move { path, .. } | Fact::Copy { path, .. }
                    | Fact::Drop { path, .. } | Fact::ScopeEnd { path, .. } => column_of(facts, path.trim_start_matches('*'))
                        .or_else(|| ev.place_local.and_then(|l| facts.bindings.locals.get(&l).cloned())),
                    _ => None,
                };
                // A struct's drop ends its field columns too: a field that
                // needs drop is dropped with it, any other goes out of scope
                // (only where the field still holds a value: the selection
                // rule needs a change or a value).
                let field_ends: Vec<(String, EffectKind)> = match (&ev.fact, &path_column) {
                    // (A whole move moves its fields with it: `r` returned
                    // takes `r.0` and `r.1` along.)
                    (Fact::Move { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.place_local)
                            .map(|c| (c.name.clone(), EffectKind::Move)).collect()
                    }
                    // (A new whole value gives its fields new values: the
                    // table's field cells don't take it, `p.taken = Guard(…)`
                    // leaves `p.taken.0` moved there; `reinit_fields` sets
                    // them.)
                    (Fact::Init { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.place_local)
                            .map(|c| (c.name.clone(), EffectKind::Init)).collect()
                    }
                    // (A replacement's drop of the old value, `*b = (…)`,
                    // ends nothing: a field with no drop glue is just
                    // overwritten, and the new value's init gives it its own.)
                    (Fact::Drop { at_reassign, .. }, Some(parent)) => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.place_local)
                            .filter(|c| !*at_reassign || c.needs_drop)
                            .map(|c| (c.name.clone(), if c.needs_drop { EffectKind::Drop } else { EffectKind::StorageDead })).collect()
                    }
                    _ => Vec::new(),
                };
                for &index in found {
                    if matches!(ev.fact, Fact::Init { reassign: true, .. }) {
                        let at = ev.occurrence.at;
                        let data = &body[at.block];
                        let destination = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                            Some(StatementKind::Assign(assign)) => Some(assign.0),
                            None => match &data.terminator().kind {
                                TerminatorKind::Call { destination, .. } => Some(*destination),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(destination) = destination {
                            // (A store into a part leaves the rest of the place
                            // as it was: the place itself isn't reassigned.)
                            if !destination.projection.is_empty() {
                                if let (Some(root), Some((part, true))) = (facts.bindings.locals.get(&destination.local),
                                    resolved_place_label(tcx, body, facts, destination)) {
                                    ctx.part_assignments.entry(index).or_default().insert(root.clone(), part);
                                }
                            }
                            let assigned = ctx.reassignments.entry(index).or_default();
                            if destination.projection.is_empty() {
                                assigned.extend(facts.bindings.locals.get(&destination.local).cloned());
                            }
                            let slot = TransientPlace::new(tcx, destination);
                            // Replacing an aggregate assigns its owned fields too,
                            // but does not write through a pointer or prove a variant.
                            assigned.extend(facts.projected_columns.iter()
                                .filter(|((local, _), slots)| *local == destination.local && slots.iter().any(|part|
                                    part.projection.starts_with(&slot.projection)
                                        && part.projection[slot.projection.len()..].iter().all(|step| matches!(step,
                                            super::schema::EndProjection::Field(_) | super::schema::EndProjection::Index(_)
                                            | super::schema::EndProjection::ConstantIndex { .. }))))
                                .map(|((_, column), _)| column.clone()));
                        }
                    }
                    if let Fact::BorrowEnd { loan, holder, .. } | Fact::HoldEnd { loan, holder, .. } = &ev.fact {
                        let info = facts.loans.iter().find(|info| info.loan == *loan);
                        let borrowed_column = info.and_then(|info| borrowed_place(tcx, body, bwf, info))
                            .and_then(|place| column_of_place(tcx, facts, place));
                        let holder_column = column_of(facts, holder);
                        for place in &places {
                            let ends = ctx.loan_ends.entry(index).or_default().entry(place.clone()).or_default();
                            if ev.occurrence.successor.is_some()
                                && ev.occurrence.at == body.terminator_loc(ev.occurrence.at.block)
                                && matches!(body[ev.occurrence.at.block].terminator().kind, TerminatorKind::SwitchInt { .. }) {
                                ends.conditional.insert(*loan);
                            }
                            if holder_column.as_ref() == Some(place) || ev.end_places.iter().any(|p| p.name == *place) {
                                if matches!(ev.fact, Fact::HoldEnd { .. }) { ends.stopped.insert(*loan); }
                                else { ends.held.insert(*loan); }
                            }
                            if matches!(ev.fact, Fact::BorrowEnd { .. }) && (borrowed_column.as_ref() == Some(place)
                                || info.is_some_and(|info| info.columns.contains(place))) {
                                ends.lent.insert(*loan);
                            }
                        }
                    }
                    if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
                        for place in &places {
                            ctx.drops.entry(index).or_default().push((place.clone(), ev.place_local,
                                DropEffect { how, at_reassign: *at_reassign,
                                    flag: facts.drop_flags.contains(&ev.location)
                                        || facts.drop_part_flags.contains(&(ev.location, place.clone())),
                                    occurrence: ev.occurrence }));
                        }
                    }
                    for place in &places {
                        let local = ev.place_local.filter(|_| path_column.as_ref() == Some(place));
                        by_sample.entry(index).or_default().push((place.clone(), kind, local));
                    }
                    for (field, end) in &field_ends {
                        if *end == EffectKind::Drop {
                            if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
                                ctx.drops.entry(index).or_default().push((field.clone(), ev.place_local,
                                    DropEffect { how, at_reassign: *at_reassign,
                                        flag: facts.drop_flags.contains(&ev.location)
                                            || facts.drop_part_flags.contains(&(ev.location, field.clone())),
                                        occurrence: ev.occurrence }));
                            }
                        }
                        by_sample.entry(index).or_default().push((field.clone(), *end, ev.place_local));
                        inherited_ends.insert((index, field.clone()));
                        if *end == EffectKind::Init { reinit_fields.insert((index, field.clone())); }
                    }
                }
                let row = samples[found[0]].row;
                // Collect every candidate release holder (live-holder selection
                // runs after place intervals are built so a dead first candidate
                // doesn't hide a live stored holder like `vr`).
                let mut candidates: Vec<String> = ev.end_places.iter()
                    .filter_map(|place| release_holder(facts, place).map(|_| place.name.clone()))
                    .collect();
                if let Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = ev.fact {
                    if let Some(place) = stored_receiver(body, facts, loan, ev.occurrence) {
                        if !candidates.contains(&place.name) { candidates.push(place.name.clone()); }
                    }

                }
                let holder = || candidates.first().cloned();
                let lender = |loan| facts.loans.iter().find(|info| info.loan == loan)
                    .and_then(|info| release_lender(tcx, body, bwf, facts, info, ev.occurrence.at));
                if let Some(mut a) = arrow(&ev.fact, row, holder, lender).filter(|_| runs.contains(&ev.occurrence.at.block)) {
                    // T3: a Borrow statement whose MIR LHS is directly `_0`
                    // (`_0 = &(*_1)` in `fn downgrade(s: &mut i32) -> &i32 { s }`)
                    // returns that reborrow to the caller even when `Fact::Borrow`
                    // named another holder string.
                    let assigns_return = body.basic_blocks.get(ev.occurrence.at.block)
                        .and_then(|d| d.statements.get(ev.occurrence.at.statement_index))
                        .is_some_and(|st| matches!(&st.kind, StatementKind::Assign(asg) if asg.0.local == rustc_middle::mir::RETURN_PLACE));
                    let mut forced_transfer = None;
                    if let (Fact::Borrow { kind, .. }, true) = (&ev.fact, assigns_return && !return_is_unit) {
                        if let Arrow::Borrow { lender, row, .. } = a {
                            a = Arrow::Return { from: lender, row };
                            forced_transfer = Some(if *kind == "mut" { "mut" } else { "shared" });
                        }
                    }
                    // T2 + projected loans through `&mut`: resolve projected
                    // sources (`(opt as Some).0`, `br[_]`, `(*o).0`, `(*self).other`)
                    // to their base column using exact MIR `Place` lookup; the
                    // `ArrowRecord` keeps `place_label` and `projected = true`.
                    let resolved_source = match &ev.fact {
                        Fact::Move { .. } | Fact::Copy { .. } => fact_transfer(tcx, body, facts, ev)
                            .and_then(|(p, _)| column_of_place(tcx, facts, p))
                            .or_else(|| ev.place_local.and_then(|l| facts.bindings.locals.get(&l).cloned())),
                        Fact::Borrow { loan, lender, .. } => facts.loans.iter().find(|info| info.loan == *loan)
                            .and_then(|info| borrowed_place(tcx, body, bwf, info)
                                .and_then(|p| column_of_place(tcx, facts, p))
                                .or_else(|| info.lender_local.and_then(|l| facts.bindings.locals.get(&l).cloned())))
                            .or_else(|| column_of(facts, lender.trim_start_matches('*'))),
                        _ => None,
                    };
                    if let Some(base_col) = resolved_source {
                        match &mut a {
                            Arrow::Move { from, .. } | Arrow::Copy { from, .. } | Arrow::Return { from, .. }
                                if !from.ends_with("()") && !facts.columns.iter().any(|c| c.name == *from) =>
                            {
                                *from = base_col;
                            }
                            Arrow::Borrow { lender, .. }
                                if !lender.ends_with("()") && !facts.columns.iter().any(|c| c.name == *lender) =>
                            {
                                *lender = base_col;
                            }
                            _ => {}
                        }
                    }
                    let edge = ev.occurrence.successor.map(|to| format!("{:?} -> {to:?}", ev.occurrence.at));
                    let mut rec = record(&a, Some(ev.occurrence.at), edge, forced_transfer);
                    if matches!(a, Arrow::Release { .. }) {
                        rec.hold_end = matches!(ev.fact, Fact::HoldEnd { .. });
                        rec.release_samples = found.clone();
                        rec.release_columns = places.clone();
                        rec.release_holders = candidates.clone();
                        rec.continuing_holders = ev.continuing_places.iter()
                            .filter(|p| release_holder(facts, p).is_some()).map(|p| p.name.clone()).collect();
                        rec.continuing_iterator = ev.continuing_iterator.is_some();
                        release_samples.insert(arrow_records.len(), found[0]);
                        let sample = &samples[found[0]];
                        rec.release_leg = Some(leg_label(&sample.leg));
                        rec.release_condition = Some(release_condition(tcx, body, ev.occurrence.at, &sample.leg));
                        if let Arrow::Release { holder: Some(holder), .. } = &a {
                            rec.release_holder_proven = ev.end_places.iter().any(|slot| &slot.name == holder
                                && ev.holder_proofs.iter().any(|proof| proof.slot == *slot && !proof.retains));
                        }
                        if let Arrow::Release { lender: Some(Lender::Column(name)), loan, .. } = &a {
                            let local = facts.loans.iter().find(|info| info.loan == *loan).and_then(|info| info.lender_local);
                            let column = RowPlanColumn { name, local, locals: None, synthetic: None };
                            if let Some(observed) = table.row_plan_cell(function, column, point) {
                                if let Ok(cell) = observed.cell {
                                    rec.release_remaining = cell.lent.iter().filter(|lent| lent.loan != *loan).map(|lent| lent.loan).collect();
                                }
                            }
                        }
                    }
                    if let Some((place, transfer)) = fact_transfer(tcx, body, facts, ev)
                        .filter(|_| matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. })) {
                        let resolved = resolved_place_label(tcx, body, facts, place);
                        rec.place = Some(format!("{place:?}"));
                        rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                        rec.payload_label = (ev.occurrence.at.statement_index < body[ev.occurrence.at.block].statements.len())
                            .then(|| payload_label(tcx, body, facts, place)).flatten();
                        rec.projected = resolved.is_some_and(|(_, proj)| proj);
                        rec.from_columns = source_columns(tcx, facts, place);
                        rec.transfer = forced_transfer.unwrap_or(transfer);
                        rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, place.ty(body, tcx).ty));
                        rec.copy_value = rec.value_type.map(|t| t.copy);
                    }
                    if let Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = ev.fact {
                        rec.loan = Some(loan);
                    }
                    if matches!(a, Arrow::Return { .. }) && matches!(rec.transfer, "shared" | "mut") {
                        rec.copy_value = Some(true);
                    }
                    arrow_records.push(rec);
                    record_locs.push(Some(ev.occurrence.at));
                    arrows.push(a);
                }
            }
        }
        // A transferred projected operand acts on its actual source column
        // even when its exact subplace has no column. This explanatory effect
        // does not turn a field transfer into a whole-owner move. Attach by
        // occurrence, so two field reads on one row both survive.
        for transfer in transfers.iter().filter(|t| t.source_side) {
            if let Some(found) = sample_of.get(&SegmentPoint::After(transfer.at)) {
                let kind = EffectKind::ValueTransfer;
                for &index in found {
                    // An existing effect already supplies the boundary. In
                    // particular, keep terminal moves as moves: an extra
                    // explanatory effect would make the renderer treat them
                    // as continuing through a branch join.
                    if by_sample.get(&index).into_iter().flatten().any(|(column, effect, local)|
                        column == &transfer.column && local.is_none_or(|l| l == transfer.local)
                            && !matches!(effect, EffectKind::StorageDead | EffectKind::ScopeEnd)) { continue; }
                    by_sample.entry(index).or_default().push((transfer.column.clone(), kind, Some(transfer.local)));
                }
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
                // D9: a storage end ends a Copy value's or a reference's
                // line on the line the compiler ends its storage, with no
                // drop (a needs-drop value's Drop is its own fact).
                let (hir, ancestors) = label_of(at);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row: line_of(stmt.source_info.span), hir, ancestors });
                let cleanup = cleanup_rows(at);
                if sample_of.get(&SegmentPoint::Before(at)).is_none() && !cleanup.is_empty() {
                    coverage.placed += 1;
                    extra.entry(name.clone()).or_default().extend(cleanup.iter().map(|&r| (r, EffectKind::StorageDead, "cleanup")));
                    continue;
                }
                match sample_of.get(&SegmentPoint::Before(at)) {
                    Some(found) => {
                        coverage.placed += 1;
                        // (The storage of the local's field columns ends
                        // with it: `copy.0` ends where `copy` does.)
                        let prefix = format!("{name}.");
                        let fields: Vec<String> = facts.columns.iter().filter(|c| c.local == local && c.name.starts_with(&prefix))
                            .map(|c| c.name.clone()).collect();
                        for &index in found {
                            by_sample.entry(index).or_default().push((name.clone(), EffectKind::StorageDead, Some(local)));
                            for field in &fields {
                                by_sample.entry(index).or_default().push((field.clone(), EffectKind::StorageDead, Some(local)));
                                inherited_ends.insert((index, field.clone()));
                            }
                        }
                    }
                    None => coverage.unplaced.push(Unplaced {
                        kind: EffectKind::StorageDead, row: 0, place: name.clone(), reason: "no MIR sample at the occurrence",
                    }),
                }
            }
        }
        // Explicit writes from `facts.writes`, plus MIR indirect writes
        // through `&mut` references, carried into the model.
        let mut writes: Vec<ModelWrite> = Vec::new();
        let mut payload_borrows = Vec::new();
        for group in facts.writes.values() {
            for w in group {
                if !w.runs { continue; }
                writes.push(ModelWrite {
                    row: w.row,
                    at: format!("{:?}", w.at),
                    dest: w.dest.as_ref().map(|d| d.name.clone()),
                    through_ref: None,
                    written_targets: Vec::new(),
                    copy: w.copy,
                    direct: w.direct,
                    replacing_how: w.replacing.as_ref().map(|r| r.how),
                });
            }
        }
        // Stores and call returns, by location (the receipt rule), and the
        // places each call's operands name (arrow endpoints at calls).
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                let at = rustc_middle::mir::Location { block, statement_index };
                ctx.writes.entry(at).or_default().insert(assign.0.local);
                if runs.contains(&block) {
                    if let Rvalue::Ref(_, kind, source) = assign.1 {
                        if !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_)) {
                            if let Some((column, label)) = column_of_place(tcx, facts, assign.0)
                                .zip(payload_label(tcx, body, facts, source))
                            {
                                payload_borrows.push(PayloadBorrow {
                                    at: format!("{at:?}"), column, label,
                                    mutable: matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }),
                                });
                            }
                        }
                    }
                }
                // Every operand and store of a drawn place is an effect on
                // its column (round C1): the facts record some of these only
                // for whole named places.
                let row = sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row)
                    .unwrap_or_else(|| line_of(stmt.source_info.span));
                let mut found: Vec<(String, &'static str)> = Vec::new();
                for (place, kind) in statement_effects(&assign.1) {
                    found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, place).into_iter().map(|c| (c, kind)));
                }
                let lhs = assign.0;
                if let Some(name) = statics.get(&lhs.local).filter(|_| !lhs.projection.is_empty()) {
                    // A store into a static (`unsafe { COUNT = 1 }`).
                    found.push((name.clone(), "Init"));
                } else if lhs.projection.first() == Some(&ProjectionElem::Deref) && body.local_decls[lhs.local].ty.is_ref() {
                    // A store through a reference changes what it borrows.
                    let targets = written_through(facts, lhs.local);
                    found.extend(targets.iter().cloned().map(|c| (c, "Init")));
                    if runs.contains(&block) {
                        if let Some(ref_col) = facts.bindings.locals.get(&lhs.local).cloned() {
                            let is_copy = super::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty).copy;
                            writes.push(ModelWrite {
                                row,
                                at: format!("{at:?}"),
                                dest: resolved_place_label(tcx, body, facts, lhs).map(|(l, _)| l),
                                through_ref: Some(ref_col),
                                written_targets: targets,
                                copy: is_copy,
                                direct: false,
                                replacing_how: None,
                            });
                        }
                    }
                } else {
                    found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, lhs).into_iter().map(|c| (c, "Init")));
                }
                // T1d: pattern/field payload extracted from a temporary that
                // holds a call's result (`if let Some(s) = make().pop()`,
                // `if let Some(x) = o2.as_ref()`, `(_, n) = (z, make_q().name)`).
                if runs.contains(&block) {
                    if let Some((p, borrow)) = projected_source(tcx, &assign.1, &[]) {
                        if (!p.projection.is_empty() || lhs.local == rustc_middle::mir::RETURN_PLACE)
                            && !facts.bindings.locals.contains_key(&p.local) {
                            let dest_col = if lhs.local == rustc_middle::mir::RETURN_PLACE { Some("the caller".to_owned()) }
                                else { column_of_place(tcx, facts, lhs) };
                            if let Some(dest_col) = dest_col {
                                if let Some(mut traced) = trace_temp_call(tcx, body, facts, p) {
                                    traced.origin.borrow = borrow.or(traced.origin.borrow);
                                    let TracedCall { at: call_at, callee, protocol: proto, target: target_bb, from_expansion: from_expn, origin } = traced;
                                    if !(from_expn && !callee.ends_with('!')) {
                                        // (The transported value's exact type: a formed
                                        // reference, not the value it reads.)
                                        let value_type = super::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty);
                                        let is_copy = value_type.copy;
                                        let arrow = if lhs.local == rustc_middle::mir::RETURN_PLACE {
                                            Arrow::Return { from: callee.clone(), row }
                                        } else if is_copy {
                                            Arrow::Copy { from: callee.clone(), to: dest_col.clone(), row }
                                        } else {
                                            Arrow::Move { from: callee.clone(), to: dest_col.clone(), row }
                                        };
                                        let edge = Some(format!("{call_at:?} -> {:?}", target_bb.start_location()));
                                        let mut rec = record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
                                        rec.at = Some(format!("{at:?}"));
                                        rec.call = Some(callee.clone());
                                        rec.from_call = Some(callee);
                                        rec.from_protocol = proto;
                                        rec.protocol = proto;
                                        rec.place = Some(format!("{p:?}"));
                                        rec.projected = !origin.projection.is_empty();
                                        rec.call_result = Some(origin);
                                        rec.provenance_known = !lhs.ty(body, tcx).ty.is_ref() || facts.call_relationships.call(call_at).is_some_and(|c|
                                            c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                                sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { .. }))));
                                        rec.copy_value = Some(is_copy);
                                        rec.value_type = Some(value_type);
                                        arrow_records.push(rec);
                                        record_locs.push(Some(at));
                                        arrows.push(arrow);
                                    }
                                }
                            }
                        }
                    }
                }
                // T3: returns to the caller (`_0 = ...`) through reborrow
                // temporaries, aggregates, or exact callee summaries.
                if runs.contains(&block) && lhs.local == rustc_middle::mir::RETURN_PLACE && !return_is_unit {
                    for origin in trace_return_sources(tcx, body, facts, &assign.1) {
                        let arrow = Arrow::Return { from: origin.from_col.clone(), row };
                        let already = arrows.iter().any(|existing| *existing == arrow);
                        if already {
                            // (The fact's own Return record may name no
                            // transported place; this operand's exact MIR type
                            // says whether the value is copied.)
                            for rec in arrow_records.iter_mut().filter(|r| r.arrow == arrow && r.value_type.is_none() && r.copy_value.is_none()) {
                                rec.value_type = origin.place.map(|p| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                                rec.copy_value = origin.copy_value;
                            }
                            continue;
                        }
                        let mut rec = record(&arrow, None, None, Some(origin.transfer));
                        rec.at = Some(format!("{at:?}"));
                        rec.place = origin.place.map(|p| format!("{p:?}"));
                        rec.from_columns = origin.place.map_or_else(Vec::new, |p| source_columns(tcx, facts, p));
                        rec.place_label = origin.place_label;
                        rec.payload_label = origin.place.and_then(|p| payload_label(tcx, body, facts, p));
                        rec.projected = origin.projected;
                        rec.via = origin.via;
                        rec.copy_value = origin.copy_value;
                        rec.value_type = origin.place.map(|p| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                    }
                }
                if found.is_empty() { continue; }
                let (hir, ancestors) = label_of(at);
                let index = ctx.records.len();
                ctx.records.push(EffectRec { kind: EffectKind::Init, places: found.iter().map(|(c, _)| c.clone()).collect(), loan: None });
                ctx.by_location.entry(at).or_default().push(index);
                for (place, kind) in found {
                    push_effect(&mut effects, ModelEffect { place, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
            }
            let at = body.terminator_loc(block);
            let TerminatorKind::Call { func, args, destination, fn_span, target, .. } = &data.terminator().kind else { continue };
            ctx.writes.entry(at).or_default().insert(destination.local);
            let Some(callee) = callee_name(tcx, func, *fn_span) else { continue };
            let row = facts.call_relationships.call(at).map(|call| call.row)
                .or_else(|| sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row))
                .unwrap_or_else(|| tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo()).line);
            let (hir, ancestors) = label_of(at);
            let to = format!("{callee}()");
            // (A call that never runs, reached only through an imaginary
            // edge, moves nothing at runtime: no arrows for it.)
            let call_runs = runs.contains(&block);
            let protocol = occurrence_protocol(tcx, body, at);
            let macro_internal = fn_span.from_expansion() && !callee.ends_with('!');
            for arg in args.iter() {
                if call_runs && !macro_internal {
                    if let Some(traced) = arg.node.place().and_then(|p| trace_temp_call(tcx, body, facts, p))
                        .filter(|c| !c.origin.projection.is_empty() && !(c.from_expansion && !c.callee.ends_with('!'))) {
                        let value_type = super::semantics::ValueType::of(tcx, typing_env, arg.node.ty(body, tcx));
                        let is_copy = value_type.copy;
                        let arrow = if is_copy { Arrow::Copy { from: traced.callee.clone(), to: to.clone(), row } }
                            else { Arrow::Move { from: traced.callee.clone(), to: to.clone(), row } };
                        let edge = Some(format!("{:?} -> {:?}", traced.at, traced.target.start_location()));
                        let mut rec = record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
                        rec.at = Some(format!("{at:?}"));
                        rec.call = Some(callee.clone());
                        rec.from_call = Some(traced.callee);
                        rec.from_protocol = traced.protocol;
                        rec.protocol = protocol;
                        rec.projected = true;
                        rec.copy_value = Some(is_copy);
                        rec.value_type = Some(value_type);
                        rec.call_result = Some(traced.origin);
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                        continue;
                    }
                }
                let Some((name, how)) = operand_name(tcx, body, facts, &arg.node) else { continue };
                // (The operand as MIR passes it: a temporary's defining
                // borrow or move names the projected place, `*b`, `v[_]`.)
                let passed = match &arg.node {
                    rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) => Some(*p),
                    _ => None,
                };
                // Call-into-call arguments are emitted below from the producer
                // call via `value_flow.call_result_destinations` with exact
                // `from_call`, `from_protocol`, `edge` and producer `at`.
                let from_producer_call = passed.is_some_and(|p| p.projection.is_empty()
                    && !facts.bindings.locals.contains_key(&p.local)
                    && matches!(single_temp_def(body, p.local), Some(SingleDef::Call { .. })));
                if !from_producer_call {
                    let (arrow, kind) = match how {
                        "Move" => (Arrow::Move { from: name.clone(), to: to.clone(), row }, "Move"),
                        "Copy" => (Arrow::Copy { from: name.clone(), to: to.clone(), row }, "Copy"),
                        "LendMut" => (Arrow::Borrow { lender: name.clone(), holder: to.clone(), kind: "mut", row }, "Lend"),
                        _ => (Arrow::Borrow { lender: name.clone(), holder: to.clone(), kind: "shared", row }, "Lend"),
                    };
                    let defining = passed.filter(|p| p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local)).and_then(|p| {
                        body.basic_blocks.iter_enumerated().find_map(|(block, data)| data.statements.iter().enumerate().find_map(|(i, st)| match &st.kind {
                            StatementKind::Assign(a) if a.0.local == p.local && a.0.projection.is_empty() => Some(rustc_middle::mir::Location { block, statement_index: i }),
                            _ => None,
                        }))
                    });
                    let edge = target.map(|t| format!("{at:?} -> {:?}", t.start_location()));
                    let loans: BTreeSet<_> = defining.filter(|_| passed.is_some_and(|p|
                        matches!(single_temp_def(body, p.local), Some(SingleDef::Assign(Rvalue::Ref(..)))))).into_iter()
                        .flat_map(|at| ctx.by_location.get(&at).into_iter().flatten())
                        .map(|&i| &ctx.records[i]).filter(|r| r.kind == EffectKind::Borrow)
                        .filter_map(|r| r.loan).collect();
                    let loan = (loans.len() == 1).then(|| *loans.first().unwrap());
                    let mut rec = record(&arrow, defining.or(Some(at)), edge, None);
                    rec.loan = loan;
                    rec.at = Some(format!("{at:?}"));
                    rec.call = Some(callee.clone());
                    rec.protocol = protocol;
                    if defining.is_none() {
                        if let Some(p) = passed {
                            rec.place = Some(format!("{p:?}"));
                            let resolved = resolved_place_label(tcx, body, facts, p);
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.payload_label = payload_label(tcx, body, facts, p);
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                            rec.copy_value = rec.value_type.map(|t| t.copy);
                        }
                    }
                    if call_runs {
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                    }
                    push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                } else {
                    let kind = match how { "Move" => "Move", "Copy" => "Copy", _ => "Lend" };
                    push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
            }
            // T1: the value a returning call produces goes to its traced
            // destination(s): direct `let` init, reassignment (`s = f()`),
            // aggregate payload (`Some(f())`, `(f(), g())`), outer call
            // argument (`Box::new(f())`), or caller return (`return f()`).
            let ret_ty = destination.ty(body, tcx).ty;
            let unit_result = ret_ty.is_unit();
            let ret_copy = tcx.type_is_copy_modulo_regions(typing_env, tcx.erase_and_anonymize_regions(ret_ty));
            if call_runs && !unit_result && !macro_internal {
                if let Some(next_bb) = *target {
                    let edge = Some(format!("{at:?} -> {:?}", next_bb.start_location()));
                    let traced = facts.value_flow.call_result_destinations(at);
                    if !traced.is_empty() {
                        for dest in traced {
                            match dest {
                                super::value_flow::ResultDestination::Binding(local, path, store_at) => {
                                    if destination.local != local && !call_result_flows_by_value(body, &runs, destination.local, Some(store_at), None) {
                                        continue;
                                    }
                                    // (A binding that takes a field of a temporary aggregate on a
                                    // later row, `(None, n) => ..` of `match (w, make())`, receives
                                    // it there, on that arm's path: T1d's arrow below.)
                                    let from_aggregate_temp = body.basic_blocks[store_at.block].statements.get(store_at.statement_index)
                                        .is_some_and(|st| line_of(st.source_info.span) != row && matches!(&st.kind, StatementKind::Assign(a) if matches!(&a.1,
                                            Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p))
                                                if !p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local))));
                                    if from_aggregate_temp { continue; }
                                    let extracted = body[store_at.block].statements.get(store_at.statement_index)
                                        .and_then(|st| if let StatementKind::Assign(a) = &st.kind { Some(a) } else { None })
                                        .and_then(|a| projected_source(tcx, &a.1, &[]))
                                        .and_then(|(p, _)| (!p.projection.is_empty()).then(|| trace_temp_call(tcx, body, facts, p)).flatten());
                                    if extracted.is_some_and(|c| c.at == at) { continue; }
                                    let Some(dest_col) = column_of_return_path(facts, local, &path) else { continue };
                                    let result = Arrow::Move { from: callee.clone(), to: dest_col.clone(), row };
                                    let mut rec = record(&result, None, edge.clone(), Some("move"));
                                    rec.at = Some(format!("{at:?}"));
                                    rec.call = Some(callee.clone());
                                    rec.from_call = Some(callee.clone());
                                    // Reference results can be projected/reborrowed on
                                    // their way to the binding; don't describe those
                                    // as receipt of the whole producer result.
                                    if !ret_ty.is_ref() { rec.result_store = Some(format!("{store_at:?}")); }
                                    rec.call_result = Some(CallResultOrigin { at: format!("{at:?}"), row, projection: Vec::new(), borrow: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { .. }))));
                                    rec.from_protocol = protocol;
                                    rec.protocol = protocol;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                    push_effect(&mut effects, ModelEffect { place: dest_col, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                                }
                                super::value_flow::ResultDestination::Argument(consumer_at, argument_index, _) => {
                                    if !runs.contains(&consumer_at.block) { continue; }
                                    if !call_result_flows_by_value(body, &runs, destination.local, None, Some(consumer_at)) {
                                        continue;
                                    }
                                    let TerminatorKind::Call { func: cfunc, fn_span: cspan, args: consumer_args, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                    let Some(consumer_callee) = callee_name(tcx, cfunc, *cspan) else { continue };
                                    if cspan.from_expansion() && !consumer_callee.ends_with('!') { continue; }
                                    let consumer_proto = occurrence_protocol(tcx, body, consumer_at);
                                    let consumer_row = facts.call_relationships.call(consumer_at).map(|c| c.row).unwrap_or(row);
                                    let result = Arrow::Move { from: callee.clone(), to: format!("{consumer_callee}()"), row: consumer_row };
                                    let mut rec = record(&result, None, edge.clone(), Some(if ret_copy { "copy" } else { "move" }));
                                    rec.at = Some(format!("{at:?}"));
                                    rec.call = Some(consumer_callee);
                                    rec.consumer = Some(format!("{consumer_at:?}"));
                                    let transported = consumer_args.get(argument_index).and_then(|a| a.node.place())
                                        .and_then(|p| trace_temp_call(tcx, body, facts, p)).filter(|c| c.at == at);
                                    // The consumer's exact projected-argument record owns
                                    // this transfer; do not also emit a whole-result arrow.
                                    if transported.is_some_and(|c| !c.origin.projection.is_empty()) { continue; }
                                    rec.from_call = Some(callee.clone());
                                    rec.call_result = Some(CallResultOrigin { at: format!("{at:?}"), row, projection: Vec::new(), borrow: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { .. }))));

                                    rec.from_protocol = protocol;
                                    rec.protocol = consumer_proto;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                }
                                super::value_flow::ResultDestination::Return(path) => {
                                    if return_is_unit { continue; }
                                    if destination.local != rustc_middle::mir::RETURN_PLACE
                                        && !call_result_flows_by_value(body, &runs, destination.local, None, None)
                                    {
                                        continue;
                                    }
                                    // A direct return assignment carries its exact
                                    // projection/reborrow above. Do not describe that
                                    // same transfer again as the whole call result.
                                    if path.is_empty() && body.basic_blocks.iter_enumerated().any(|(bb, data)|
                                        runs.contains(&bb) && data.statements.iter().any(|st| {
                                            let StatementKind::Assign(a) = &st.kind else { return false };
                                            a.0.local == rustc_middle::mir::RETURN_PLACE
                                                && projected_source(tcx, &a.1, &[]).and_then(|(p, _)| trace_temp_call(tcx, body, facts, p))
                                                    .is_some_and(|c| c.at == at)
                                        })) { continue; }
                                    let result = Arrow::Return { from: callee.clone(), row };
                                    let mut rec = record(&result, None, edge.clone(), Some("return"));
                                    rec.at = Some(format!("{at:?}"));
                                    rec.call = Some(callee.clone());
                                    rec.from_call = Some(callee.clone());
                                    rec.call_result = Some(CallResultOrigin { at: format!("{at:?}"), row, projection: Vec::new(), borrow: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { .. }))));
                                    rec.from_protocol = protocol;
                                    rec.protocol = protocol;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                }
                            }
                        }
                    } else {
                        let dest = if destination.local == rustc_middle::mir::RETURN_PLACE { Some("the caller".to_owned()) }
                            else if destination.projection.is_empty() { facts.bindings.locals.get(&destination.local).cloned() } else { None };
                        if let Some(dest) = dest {
                            let result = if destination.local == rustc_middle::mir::RETURN_PLACE {
                                Arrow::Return { from: callee.clone(), row }
                            } else {
                                Arrow::Move { from: callee.clone(), to: dest.clone(), row }
                            };
                            let mut rec = record(&result, None, edge, Some(if destination.local == rustc_middle::mir::RETURN_PLACE { "return" } else { "move" }));
                            rec.at = Some(format!("{at:?}"));
                            rec.call = Some(callee.clone());
                            rec.from_call = Some(callee.clone());
                                    rec.call_result = Some(CallResultOrigin { at: format!("{at:?}"), row, projection: Vec::new(), borrow: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { .. }))));
                            rec.from_protocol = protocol;
                            rec.protocol = protocol;
                            rec.place = Some(format!("{destination:?}"));
                            rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                            rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(result);
                            push_effect(&mut effects, ModelEffect { place: dest, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                        }
                    }
                }
            }
            // The call's own endpoint: the function the value comes from or goes to.
            push_effect(&mut effects, ModelEffect { place: callee.clone(), kind: "Move", row, hir: hir.clone(), ancestors: ancestors.clone() });
            push_effect(&mut effects, ModelEffect { place: callee, kind: "Init", row, hir, ancestors });
        }
        // T4: loans carried by a call result or stored into a mutable receiver
        // (`t = s.as_str()`, `r = downgrade(&mut s)`, `m = o.as_mut().unwrap()`,
        // `h = holder(&b)`, `k4 = Box::new(r4)`, `first = &people[0].name`,
        // `v.extend(...)`). Driven by borrowck's `call_relationships` and
        // `LoanInfo::via_call`.
        {
            let loan_lender = |info: &LoanInfo| -> (Option<String>, Option<Place<'tcx>>) {
                let place = borrowed_place(tcx, body, bwf, info);
                let col = place.and_then(|p| column_of_place(tcx, facts, p))
                    .or_else(|| info.lender_local.and_then(|l| facts.bindings.locals.get(&l).cloned()));
                (col, place)
            };
            let mut result_slots = BTreeSet::new();
            // A receiver's region can contain loans from mutually exclusive
            // argument branches. Keep restrictions in the facts, but do not
            // claim both references were stored in the receiver.
            let conditional_stores: BTreeSet<_> = facts.call_relationships.calls.iter()
                .filter_map(|call| call.holders.as_ref()?.receiver.as_ref())
                .flat_map(|recv| recv.operands.iter().filter(|op| op.conditional)
                    .map(|op| (op.loan, recv.place.name.clone()))).collect();
            // A call that writes through a reference variable it is passed
            // (`read_slot(slot, ..)`, `self.push(a)` with `self: &mut Vec<_>`)
            // stores the loan in what the reference points to, not in the
            // reference itself: the holder is `*slot`, `*self`.
            let is_stored_through = |call_loc: rustc_middle::mir::Location, col: &str| -> bool {
                facts.columns.iter().find(|c| c.name == col && c.kind == "var").is_some_and(|c| {
                    let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                    args.iter().filter_map(|a| a.node.place()).filter_map(|p| argument_referent(tcx, body, facts, p))
                        .any(|r| r.local == c.local && r.projection.as_slice() == [ProjectionElem::Deref])
                })
            };
            let stored_through = |call_loc, col: &str| -> String {
                if is_stored_through(call_loc, col) { format!("*{col}") } else { col.to_owned() }
            };
            // A mutable argument can retain the loan without returning a
            // value (`keep(&mut container, reference)`). Preserve the
            // existing store relation; unknown return provenance applies
            // to result holders, not to this argument's storage.
            let is_argument_storage = |call_loc: rustc_middle::mir::Location, col: &str| -> bool {
                facts.columns.iter().find(|c| c.name == col).is_some_and(|c| {
                    let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                    args.iter().filter_map(|a| a.node.place())
                        .filter(|p| p.ty(body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()))
                        .filter_map(|p| argument_referent(tcx, body, facts, p))
                        .any(|p| p.local == c.local)
                })
            };
            // An item an iterator yields from a call with unknown item
            // provenance (`IteratorStorage::opaque_item_loans`: a custom
            // `DerefMut`, a function returning fresh storage) is restricted
            // by the loan's lifetime but not known to point into the lender.
            let opaque_item = |loan: usize, holder_col: &str| facts.iterators.iter().any(|it| it.opaque_item_loans.contains(&loan)
                && facts.columns.iter().find(|c| c.name == holder_col).is_some_and(|c| it.bindings.iter().any(|b| b.local == c.local)));
            // Pass 4A: `call_relationships.calls` -> `holders.result` and `holders.receiver`.
            for call in &facts.call_relationships.calls {
                if !call.can_return || !runs.contains(&call.location.block) { continue; }
                let TerminatorKind::Call { func, args, fn_span, target: Some(next_bb), .. } = &body[call.location.block].terminator().kind else { continue };
                if fn_span.from_expansion() { continue; }
                let proto = call_protocol(tcx, func);
                if matches!(proto, Some("for-loop" | "try" | "closure-call")) { continue; }
                let callee = callee_name(tcx, func, *fn_span);
                let edge = Some(format!("{:?} -> {:?}", call.location, next_bb.start_location()));
                let Some(holders) = call.holders.as_ref() else { continue };
                if let Some(result) = holders.result.as_ref() {
                    let carried: BTreeSet<usize> = result.slots.iter()
                        .flat_map(|s| s.loans.intersection(&result.argument_loans).copied()).collect();
                    let superseded: BTreeSet<usize> = carried.iter().filter_map(|&l| facts.loans.iter().find(|i| i.loan == l))
                        .flat_map(|i| i.made_through.iter().copied()).filter(|l0| carried.contains(l0)).collect();
                    for slot in &result.slots {
                        if !facts.columns.iter().any(|c| c.name == slot.place.name) { continue; }
                        result_slots.insert((slot.place.name.clone(), call.row));
                        let referent = slot_referent(tcx, body, facts, func, args, result, slot, call.return_sources.as_ref());
                        let provenance_known = referent.is_some();
                        let candidates: Vec<_> = slot.loans.intersection(&result.argument_loans)
                            .filter(|id| !superseded.contains(id)).collect();
                        // More than one region loan is a restriction, not a
                        // field-origin proof. Keep only a proven input flow.
                        if candidates.len() > 1 && referent.is_none() {
                            let roots: Option<BTreeSet<_>> = candidates.iter().map(|&&id|
                                facts.loans.iter().find(|info| info.loan == id)?.lender_local).collect();
                            if !roots.is_some_and(|roots| roots.len() == 1) { continue; }
                        }

                        for &loan_id in slot.loans.intersection(&result.argument_loans) {
                            if superseded.contains(&loan_id) { continue; }
                            let child_prefix = format!("{}.", slot.place.name);
                            let has_child = result.slots.iter().any(|other| other.place.name.starts_with(&child_prefix)
                                && other.loans.contains(&loan_id)
                                && facts.columns.iter().any(|c| c.name == other.place.name));
                            if has_child { continue; }
                            let Some(info) = facts.loans.iter().find(|i| i.loan == loan_id && i.runs && matches!(i.source, "borrow" | "untracked")) else { continue };
                            let (Some(lender_col), original_place) = loan_lender(info) else { continue };
                            let referent = referent.or_else(|| loan_argument_referent(tcx, body, facts, call.location, info));
                            if let Some(p) = referent {
                                if Some(p.local) != info.lender_local { continue; }
                                // Different fields of one local must not be cross-paired.
                                if original_place.is_some_and(|q| q.local == p.local
                                    && !p.projection.starts_with(q.projection.as_slice())
                                    && !q.projection.starts_with(p.projection.as_slice())) { continue; }
                            }
                            let lender_place = referent.or(original_place);
                            if lender_col == slot.place.name || opaque_item(loan_id, &slot.place.name) { continue; }
                            let arrow = Arrow::Borrow { lender: lender_col.clone(), holder: slot.place.name.clone(), kind: info.kind, row: call.row };
                            if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, .. }
                                if lender == &lender_col && holder == &slot.place.name && *row == call.row)) { continue; }
                            let mut rec = record(&arrow, None, edge.clone(), Some(if info.kind == "mut" { "mut" } else { "shared" }));
                            rec.at = Some(format!("{:?}", call.location));
                            rec.call = callee.clone();
                            rec.protocol = occurrence_protocol(tcx, body, call.location);
                            rec.via = callee.clone();
                            rec.provenance_known = provenance_known;
                            rec.loan = Some(loan_id);
                            rec.place = lender_place.map(|p| format!("{p:?}"));
                            let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            arrow_records.push(rec);
                            record_locs.push(Some(call.location));
                            arrows.push(arrow);
                        }
                    }
                }
                if let Some(recv) = holders.receiver.as_ref() {
                    if !recv.unchanged && facts.columns.iter().any(|c| c.name == recv.place.name) {
                        for rl in &recv.loans {
                            if !rl.newly_held || conditional_stores.contains(&(rl.loan, recv.place.name.clone())) { continue; }
                            let Some(info) = facts.loans.iter().find(|i| i.loan == rl.loan && i.runs
                                && matches!(i.source, "borrow" | "untracked") && i.line == call.row) else { continue };
                            let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
                            if lender_col == recv.place.name { continue; }
                            let holder_name = stored_through(call.location, &recv.place.name);
                            let arrow = Arrow::Borrow { lender: lender_col.clone(), holder: holder_name.clone(), kind: info.kind, row: call.row };
                            if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, .. }
                                if lender == &lender_col && holder.trim_start_matches('*') == recv.place.name && *row == call.row)) { continue; }
                            let mut rec = record(&arrow, None, edge.clone(), Some(if info.kind == "mut" { "mut" } else { "shared" }));
                            rec.at = Some(format!("{:?}", call.location));
                            rec.call = callee.clone();
                            rec.protocol = occurrence_protocol(tcx, body, call.location);
                            rec.via = callee.clone();
                            rec.loan = Some(rl.loan);
                            rec.place = lender_place.map(|p| format!("{p:?}"));
                            let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            arrow_records.push(rec);
                            record_locs.push(Some(call.location));
                            arrows.push(arrow);
                        }
                    }
                }
            }
            // Pass 4B: `facts.loans` with `via_call` not already covered by
            // `call_relationships` (e.g. `let t: &str = s.as_str()` where `t`
            // reborrows the call temp, or `let first = &people[0].name`).
            for info in &facts.loans {
                if !info.runs || !matches!(info.source, "borrow" | "untracked") || info.via_call.is_empty() || info.in_macro.is_some() {
                    continue;
                }
                let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
                let row_data = facts.rows.iter().find(|r| r.line == info.line);
                // Calls on this row (excluding D13 protocols).
                let row_calls: Vec<_> = facts.call_relationships.calls.iter()
                    .filter(|c| c.row == info.line && c.can_return && runs.contains(&c.location.block))
                    .filter_map(|c| {
                        let TerminatorKind::Call { func, fn_span, .. } = &body[c.location.block].terminator().kind else { return None };
                        if fn_span.from_expansion() { return None; }
                        let proto = call_protocol(tcx, func);
                        let name = callee_name(tcx, func, *fn_span)?;
                        Some((c, name, proto))
                    }).collect();
                if !row_calls.is_empty() && row_calls.iter().all(|(_, _, p)| matches!(p, Some("for-loop" | "try" | "closure-call"))) {
                    continue;
                }
                // Resolve `via` strictly from MIR: follow the loan's issue
                // assignment forward through single-use temporaries/reborrows
                // to the exact `Call` that consumes this loan (never guess
                // from another call on the same line, e.g. `a.iter_mut().zip(b.iter())`).
                let call_takes_loan = |call_loc: rustc_middle::mir::Location| -> bool {
                    let call_rel = facts.call_relationships.call(call_loc);
                    if call_rel.and_then(|c| c.return_lender.as_ref())
                        .is_some_and(|rl| Some(Local::from_usize(rl.local)) == info.lender_local)
                    {
                        return true;
                    }
                    if call_rel.and_then(|c| c.holders.as_ref()).is_some_and(|h| {
                        h.result.as_ref().is_some_and(|r| r.argument_loans.contains(&info.loan))
                            || h.receiver.as_ref().is_some_and(|r| r.loans.iter().any(|l| l.loan == info.loan))
                    }) {
                        return true;
                    }
                    let Some(issue) = info.issue else { return false };
                    let Some(StatementKind::Assign(asg)) = body.basic_blocks.get(issue.block)
                        .and_then(|d| d.statements.get(issue.statement_index)).map(|s| &s.kind) else { return false };
                    let mut locals = BTreeSet::from([asg.0.local]);
                    // Propagate up to 4 hops through temporary assignments / deref calls.
                    for _ in 0..4 {
                        let before_len = locals.len();
                        for (bb, data) in body.basic_blocks.iter_enumerated() {
                            if data.is_cleanup || !runs.contains(&bb) { continue; }
                            for stmt in &data.statements {
                                let StatementKind::Assign(a) = &stmt.kind else { continue };
                                if facts.bindings.locals.contains_key(&a.0.local) { continue; }
                                let uses_it = match &a.1 {
                                    Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) => locals.contains(&p.local),
                                    Rvalue::Ref(_, _, p) => locals.contains(&p.local),
                                    Rvalue::Aggregate(_, ops) => ops.iter().any(|o| o.place().is_some_and(|p| locals.contains(&p.local))),
                                    _ => false,
                                };
                                if uses_it { locals.insert(a.0.local); }
                            }
                            let term_loc = body.terminator_loc(bb);
                            if term_loc == call_loc {
                                if let TerminatorKind::Call { args, .. } = &data.terminator().kind {
                                    if args.iter().any(|a| a.node.place().is_some_and(|p| locals.contains(&p.local))) {
                                        return true;
                                    }
                                }
                            } else if let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind {
                                if matches!(call_protocol(tcx, func), Some("deref" | "index"))
                                    && !facts.bindings.locals.contains_key(&destination.local)
                                    && args.iter().any(|a| a.node.place().is_some_and(|p| locals.contains(&p.local)))
                                {
                                    locals.insert(destination.local);
                                }
                            }
                        }
                        if locals.len() == before_len { break; }
                    }
                    false
                };
                let via_call = row_calls.iter()
                    .find(|(c, _, p)| !matches!(p, Some("deref" | "index" | "for-loop" | "try" | "closure-call")) && call_takes_loan(c.location));
                let via_name = via_call.map(|(_, name, _)| name.clone());
                let lender_place = via_call.and_then(|(call, _, _)|
                    loan_argument_referent(tcx, body, facts, call.location, info)).or(lender_place);
                for holder_name in &info.via_call {
                    let Some(holder_col) = column_of(facts, holder_name) else { continue };
                    if result_slots.contains(&(holder_col.clone(), info.line))
                        || conditional_stores.contains(&(info.loan, holder_col.clone())) { continue; }
                    if holder_col == lender_col || opaque_item(info.loan, &holder_col) { continue; }
                    // Confirm `holder_col` actually receives this loan on `info.line`
                    // (filtering out later copies also listed in `via_call`).
                    let held_on_row = row_data.is_some_and(|r| {
                        r.after.holds.get(holder_name).is_some_and(|ls| ls.contains(&info.loan))
                            || r.after.holds.get(&holder_col).is_some_and(|ls| ls.contains(&info.loan))
                            || r.after.lent.values().flatten().any(|l| l.loan == info.loan
                                && (l.holder == *holder_name || l.holder == holder_col))
                    });
                    if !held_on_row { continue; }
                    let superseded = facts.loans.iter().any(|other| other.loan != info.loan && other.runs
                        && other.line == info.line && other.via_call.contains(holder_name)
                        && other.made_through.contains(&info.loan));
                    if superseded { continue; }
                    if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, .. }
                        if lender == &lender_col && holder.trim_start_matches('*') == holder_col && *row == info.line)) { continue; }
                    let holder = via_call.map_or_else(|| holder_col.clone(), |(call, _, _)| stored_through(call.location, &holder_col));
                    let arrow = Arrow::Borrow { lender: lender_col.clone(), holder, kind: info.kind, row: info.line };
                    let mut rec = record(&arrow, None, None, Some(if info.kind == "mut" { "mut" } else { "shared" }));
                    rec.at = info.issue.map(|l| format!("{l:?}"));
                    rec.via = via_name.clone();
                    rec.provenance_known = via_call.is_some_and(|(call, _, _)| call.return_lender.is_some()
                        || match &body[call.location.block].terminator().kind {
                            TerminatorKind::Call { func, args, destination, .. } =>
                                call_result_referent(tcx, body, facts, func, args, *destination, &[], call.return_sources.as_ref())
                                    .is_some_and(|p| Some(p.local) == info.lender_local
                                        && lender_place.is_none_or(|q| p.projection.starts_with(q.projection.as_slice())
                                            || q.projection.starts_with(p.projection.as_slice()))),
                            _ => false,
                        }
                        || is_stored_through(call.location, &holder_col)
                        || is_argument_storage(call.location, &holder_col)
                        || call.holders.as_ref().and_then(|h| h.receiver.as_ref()).is_some_and(|recv|
                            recv.place.name == holder_col && recv.loans.iter().any(|rl| rl.loan == info.loan && rl.newly_held)));
                    rec.loan = Some(info.loan);
                    rec.place = lender_place.map(|p| format!("{p:?}"));
                    let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                    rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                    rec.projected = resolved.is_some_and(|(_, proj)| proj);
                    arrow_records.push(rec);
                    record_locs.push(info.issue);
                    arrows.push(arrow);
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
        // D9: a parameter has no storage statements. Its scope ends where
        // the function returns, on the line of the `return` terminator (the
        // closing brace), with no drop for a Copy value or a reference.
        let mut return_rows: Vec<usize> = body.basic_blocks.iter().filter(|data| !data.is_cleanup
            && matches!(data.terminator().kind, TerminatorKind::Return)).map(|data| line_of(data.terminator().source_info.span)).collect();
        return_rows.sort_unstable();
        return_rows.dedup();
        // A static the function uses is drawn with it and never dropped: its
        // column ends where the function returns.
        let static_names: BTreeSet<&String> = statics.values().collect();
        for name in static_names {
            for &row in &return_rows {
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row,
                    hir: hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), ancestors: Vec::new() });
            }
        }
        // Parameters hold their values from the function's first line.
        let mut params = BTreeMap::new();
        for arg in body.args_iter() {
            if let Some(name) = facts.bindings.locals.get(&arg) {
                // Only the root MIR parameter gets `fn_entry` (the caller's
                // L-arrow). Its projected field columns (`pair.1`, `p.x`) are
                // initialized as parts of that aggregate (`fn_entry_field`),
                // never as separate copies or parameters from the caller.
                let copy = tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(body.local_decls[arg].ty));
                params.insert(name.clone(), ParamPart { arg: name.clone(), whole: true, copy });
                extra.entry(name.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry"));
                extra.entry(name.clone()).or_default().extend(return_rows.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit")));
                let fields: Vec<String> = facts.columns.iter().filter(|c| c.local == arg && c.kind == "field").map(|c| c.name.clone()).collect();
                for field in fields {
                    params.entry(field.clone()).or_insert(ParamPart { arg: name.clone(), whole: false, copy });
                    extra.entry(field.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry_field"));
                    extra.entry(field).or_default().extend(return_rows.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit")));
                }
            }
        }
        // A loop's arm that continues after it to the function's end is its
        // parent leg going on, not an arm of its own: every arm on the leg
        // of the function's last exit (code after a joined branch runs on
        // the leg the branch left, so only such continuations remain).
        // Loop tests: a branch whose switch lies in a natural loop and
        // dominates the loop's back edge (it decides each pass).
        let loop_branches: Vec<rustc_hir::HirId> = {
            let doms = body.basic_blocks.dominators();
            let back_edges: Vec<(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock)> = body.basic_blocks.iter_enumerated()
                .flat_map(|(from, data)| data.terminator().successors().map(move |to| (from, to)))
                .filter(|&(from, to)| doms.dominates(to, from)).collect();
            let mut out = Vec::new();
            for switch in &facts.switches {
                let Some(branch) = switch.branch else { continue };
                let at = switch.edge.switch.block;
                if !out.contains(&branch) && back_edges.iter().any(|&(latch, head)| doms.dominates(head, at) && doms.dominates(at, latch)) {
                    out.push(branch);
                }
            }
            out
        };
        // A loop has no join: its arm that continues to the function's end
        // is the parent leg going on, not an arm of its own (the arms on the
        // legs that reach a `return`; code after a joined branch already runs
        // on the leg the branch left). Other branches whose arms leave
        // (`break 'blk`, `else { return }`) keep their arms: see the report.
        let returns: BTreeSet<rustc_middle::mir::Location> = body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup && matches!(data.terminator().kind, TerminatorKind::Return))
            .map(|(block, _)| body.terminator_loc(block)).collect();
        let mut at_exit: Vec<&Sample> = samples.iter().filter(|sample| point_locations(sample.output).iter()
            .chain(point_locations(sample.input).iter()).any(|l| returns.contains(l))).collect();
        if at_exit.is_empty() {
            let last = samples.iter().map(|sample| sample.row).max();
            at_exit = samples.iter().filter(|sample| Some(sample.row) == last).collect();
        }
        let mut continuations: Vec<SourceArm> = Vec::new();
        for sample in at_exit {
            for arm in sample.leg.iter().filter(|arm| loop_branches.contains(&arm.branch)) {
                if !continuations.contains(arm) { continuations.push(*arm); }
            }
        }
        // Break targets: in a branch one of whose arms never exits normally
        // (it leaves through `break 'blk`, `return`, `continue` or `?`: it
        // has an arm entry and no arm exit), the arm that exits normally is
        // the parent leg going on after its exit, until the break target
        // where the merged state arrives (`'blk: { if c { break 'blk 1; }
        // drop(s); 2 }`, `let … else { return }`). Before its exit it stays an
        // arm. Loops are handled above.
        let mut resumes: Vec<(SourceArm, rustc_middle::mir::Location)> = Vec::new();
        // Arms that never exit normally (they leave through `return`,
        // `break`, `continue` or `?`).
        let mut leaving_arms: Vec<SourceArm> = Vec::new();
        {
            let mut entered: Vec<SourceArm> = Vec::new();
            let mut exited: Vec<(SourceArm, Option<rustc_middle::mir::Location>)> = Vec::new();
            for sample in samples {
                match sample.boundary {
                    LegBoundary::ArmEntry(arm) if !entered.contains(&arm) => entered.push(arm),
                    LegBoundary::ArmExit(arm) if !exited.iter().any(|(a, _)| *a == arm) => {
                        let to = match sample.output { SegmentPoint::Edge { to, .. } => Some(to), other => point_locations(other).first().copied() };
                        exited.push((arm, to));
                    }
                    _ => {}
                }
            }
            let mut branches_seen: Vec<rustc_hir::HirId> = entered.iter().map(|a| a.branch).collect();
            branches_seen.dedup();
            for branch in branches_seen {
                if loop_branches.contains(&branch) { continue; }
                // (An arm leaves only if it never reaches the branch's MIR join:
                // an or-pattern's arm can lack an arm-exit sample and still
                // join normally.)
                let join = facts.legs.join(branch);
                // (The join can sit after the start of the block the arms
                // jump to: `let s = if c { f() } else { g() };` joins at the
                // binding's read, after the block's first statement.)
                let reaches_join = |arm: &SourceArm| join.is_some_and(|j| samples.iter().any(|s| s.leg.contains(arm)
                    && matches!(s.output, SegmentPoint::Edge { to, .. } if to.block == j.block && to.statement_index <= j.statement_index)));
                // (An arm with no sample past its entry can't be seen to leave.)
                let observed = |arm: &SourceArm| samples.iter().any(|s| s.leg.contains(arm) && s.boundary != LegBoundary::ArmEntry(*arm));
                let leaving_here: Vec<SourceArm> = entered.iter().copied()
                    .filter(|a| a.branch == branch && !exited.iter().any(|(e, _)| e == a) && !reaches_join(a) && observed(a)).collect();
                let leaves = !leaving_here.is_empty();
                leaving_arms.extend(leaving_here);
                let mut normal = exited.iter().filter(|(a, _)| a.branch == branch);
                if let (true, Some(&(arm, Some(to))), None) = (leaves, normal.next(), normal.next()) {
                    resumes.push((arm, to));
                }
            }
        }
        // The break targets themselves: where an edge out of a leaving arm
        // meets an edge from a leg without it. The merged state of every
        // incoming edge starts there, on the row of the latest incoming edge
        // (the block's closing brace).
        let mut targets: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
        {
            let leaving: Vec<SourceArm> = resumes.iter().flat_map(|(resumed, _)| samples.iter()
                .filter_map(move |s| match s.boundary { LegBoundary::ArmEntry(a) if a.branch == resumed.branch && a != *resumed => Some(a), _ => None }))
                .collect();
            for sample in samples {
                let SegmentPoint::Edge { to, .. } = sample.output else { continue };
                if !sample.leg.iter().any(|a| leaving.contains(a)) { continue; }
                let incoming: Vec<&Sample> = samples.iter().filter(|o| matches!(o.output, SegmentPoint::Edge { to: t, .. } if t == to)).collect();
                let Some(other) = incoming.iter().find(|o| !o.leg.iter().any(|a| leaving.contains(a))) else { continue };
                let row = incoming.iter().map(|o| o.row).max().unwrap_or(sample.row);
                if !targets.iter().any(|(t, _, _, _)| *t == to) {
                    targets.push((to, row, other.leg.clone(), incoming.iter().map(|o| o.output).collect()));
                }
            }
        }
        // Leaving arms whose path ends the function: from the arm's last
        // edge, single successors (gotos, drops, storage ends) reach the
        // `return`.
        let leads_to_return = |mut block: rustc_middle::mir::BasicBlock| {
            for _ in 0..32 {
                let term = body.basic_blocks[block].terminator();
                if matches!(term.kind, TerminatorKind::Return) { return true; }
                let mut next = term.successors().filter(|b| !body.basic_blocks[*b].is_cleanup);
                match (next.next(), next.next()) { (Some(b), None) => block = b, _ => return false }
            }
            false
        };
        // A branch a macro expands to (`assert_eq!`'s `match` and `if`) is
        // no conditional in the code a student reads: its arms that go on
        // are the leg it left going on, as a loop's are. (Its arms that
        // leave, a `panic!`, stay legs of their own and end.)
        // (An arm goes on when its path can still reach the function's
        // `return`; a `panic!` arm's can't: it diverges.)
        let reaches_return = |from: rustc_middle::mir::BasicBlock| {
            let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
            while let Some(b) = queue.pop() {
                if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
                if matches!(body.basic_blocks[b].terminator().kind, TerminatorKind::Return) { return true; }
                queue.extend(body.basic_blocks[b].terminator().successors());
            }
            false
        };
        let mut macro_arms: Vec<SourceArm> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if continuations.contains(arm) || macro_arms.contains(arm) || !is_macro_expansion(tcx.hir_span(arm.branch)) { continue; }
                macro_arms.push(*arm);
                let block = samples.iter().filter(|s| s.leg.contains(arm))
                    .find_map(|s| point_locations(s.output).last().map(|l| l.block));
                if block.is_some_and(&reaches_return) { continuations.push(*arm); }
            }
        }
        leaving_arms.retain(|arm| !continuations.contains(arm));
        let returning_arms: Vec<SourceArm> = leaving_arms.iter().copied().filter(|arm| samples.iter()
            .filter(|s| s.leg.contains(arm)).filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None })
            .last().is_some_and(&leads_to_return)).collect();
        // Leaving arms that `break` or `continue`: the locals whose storage
        // ends on the way out (from the arm's last edge, single successors
        // until the path meets another or returns).
        let exit_storage_ends: Vec<(SourceArm, Vec<Local>)> = leaving_arms.iter().copied()
            .filter(|arm| !returning_arms.contains(arm)).filter_map(|arm| {
                let mut block = samples.iter().filter(|s| s.leg.contains(&arm))
                    .filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None }).last()?;
                let mut ended = Vec::new();
                for _ in 0..32 {
                    let data = &body.basic_blocks[block];
                    ended.extend(data.statements.iter().filter_map(|st| match st.kind { StatementKind::StorageDead(l) => Some(l), _ => None }));
                    let mut next = data.terminator().successors().filter(|b| !body.basic_blocks[*b].is_cleanup);
                    match (next.next(), next.next()) {
                        (Some(b), None) if body.basic_blocks.predecessors()[b].len() == 1 => block = b,
                        _ => break,
                    }
                }
                (!ended.is_empty()).then_some((arm, ended))
            }).collect();
        // Each block's position in reverse postorder (MIR order within a row).
        let mut rpo = vec![usize::MAX; body.basic_blocks.len()];
        for (position, block) in body.basic_blocks.reverse_postorder().iter().enumerate() {
            rpo[block.index()] = position;
        }
        // A branch's join location, and whether a location runs after it
        // (the join dominates it): where a leg's joined state begins.
        let joins_at = |branch: rustc_hir::HirId| facts.legs.join(branch);
        let dominators = body.basic_blocks.dominators();
        let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
        let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| {
            if at.block == join.block { at.statement_index >= join.statement_index } else { dominators.dominates(join.block, at.block) }
        };
        // Short-circuit merges (`a && b`, `a || b` the facts don't draw as
        // branches): the left operand's switch and the first block both of
        // its successors reach. When they meet on the switch's own row, the
        // row ends in the merged state of the incoming edges.
        let mut short_merges: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            let TerminatorKind::SwitchInt { .. } = data.terminator().kind else { continue };
            let at = body.terminator_loc(block);
            let dbg = std::env::var("RV3_DRAW_MODEL_DUMP").is_ok();
            if facts.switches.iter().any(|s| s.edge.switch == at && s.branch.is_some()) { continue; }
            let hir = body.location_to_hir_id(at);
            let short = std::iter::once((hir, tcx.hir_node(hir))).chain(tcx.hir_parent_iter(hir)).take(4).find_map(|(_, node)| match node {
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Binary(op, _, _)
                    if matches!(op.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or)) => Some(e.span),
                _ => None,
            });
            if dbg { eprintln!("DUMP short {at:?} op {short:?}"); }
            let Some(span) = short.filter(|span| !span.from_expansion()) else { continue };
            let reach = |from: rustc_middle::mir::BasicBlock| {
                let (mut seen, mut queue) = (Vec::new(), vec![from]);
                while let Some(b) = queue.pop() {
                    if seen.contains(&b) || seen.len() > 64 || body.basic_blocks[b].is_cleanup { continue; }
                    seen.push(b);
                    queue.extend(body.basic_blocks[b].terminator().successors());
                }
                seen
            };
            let succ: Vec<_> = data.terminator().successors().collect();
            let [a, b] = succ.as_slice() else { if dbg { eprintln!("DUMP short {at:?}: {} successors", succ.len()); } continue };
            let (ra, rb) = (reach(*a), reach(*b));
            let Some(&join) = ra.iter().filter(|x| rb.contains(x)).min_by_key(|x| rpo[x.index()]) else { if dbg { eprintln!("DUMP short {at:?}: no join"); } continue };
            // (Drawn where the operator expression ends.)
            let end_row = tcx.sess.source_map().lookup_char_pos(span.hi()).line;
            // (Only where the operands meet within the expression: in an
            // `if` or `while` condition they meet after the whole branch.)
            let join_data = &body.basic_blocks[join];
            let join_row = join_data.statements.first().map_or(join_data.terminator().source_info.span, |st| st.source_info.span);
            if join_row.from_expansion() || line_of(join_row) > end_row {
                if dbg { eprintln!("DUMP short {at:?}: join row {} past {end_row}", line_of(join_row)); }
                continue;
            }
            // Each incoming path's last sampled point: in the join's
            // predecessor, or up its chain of single predecessors.
            let preds = body.basic_blocks.predecessors();
            let last_in = |b: rustc_middle::mir::BasicBlock| samples.iter()
                .filter_map(|s| point_locations(s.output).last().copied().filter(|l| l.block == b).map(|l| (l.statement_index, s.output)))
                .max_by_key(|(i, _)| *i).map(|(_, p)| p);
            let incoming: Vec<SegmentPoint> = preds[join].iter().filter(|p| !body.basic_blocks[**p].is_cleanup).filter_map(|&p| {
                let mut b = p;
                for _ in 0..8 {
                    if let Some(point) = last_in(b) { return Some(point); }
                    match preds[b].as_slice() { [only] => b = *only, _ => return None }
                }
                None
            }).collect();
            // (The leg that runs the switch's block, or the join's.)
            // (The shortest: the leg that goes on past the expression.)
            let in_block = |b: rustc_middle::mir::BasicBlock| samples.iter()
                .filter(|s| point_locations(s.output).iter().chain(point_locations(s.input).iter()).any(|l| l.block == b))
                .map(|s| s.leg.clone()).min_by_key(Vec::len);
            let Some(leg) = in_block(join).or_else(|| in_block(block)) else {
                if dbg { eprintln!("DUMP short {at:?}: no leg"); }
                continue
            };
            if dbg { eprintln!("DUMP short merge {at:?} join {join:?} row {end_row} incoming {incoming:?}"); }
            short_merges.push((join.start_location(), end_row, leg, incoming));
        }
        let targets: Vec<_> = targets.iter().cloned().chain(short_merges).collect();
        // Rows whose code never runs (`BodyFacts::dead_lines`, the `else` of
        // an irrefutable `if let`): no sample observes them. They show the
        // checked path's state (as the facts' rows do), read after the
        // row's last instruction in MIR order.
        let mut dead_points: Vec<(usize, SegmentPoint)> = Vec::new();
        for &row in &facts.dead_lines {
            if samples.iter().any(|s| s.row == row) { continue; }
            let last = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
                .flat_map(|(block, data)| (0..=data.statements.len()).map(move |i| rustc_middle::mir::Location { block, statement_index: i }))
                .filter(|&at| line_of(body.source_info(at).span) == row && !body.source_info(at).span.from_expansion())
                .max_by_key(|at| (rpo[at.block.index()], at.statement_index));
            let Some(at) = last else { continue };
            let point = if at.statement_index < body.basic_blocks[at.block].statements.len() { SegmentPoint::After(at) } else { SegmentPoint::Before(at) };
            dead_points.push((row, point));
        }
        // Each branch's depth in the HIR tree: legs list arms outer first.
        let mut nesting: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if !nesting.iter().any(|(b, _)| *b == arm.branch) {
                    nesting.push((arm.branch, tcx.hir_parent_iter(arm.branch).count()));
                }
            }
        }
        // Each arm's entry row (`arm_entry_row`).
        let mut arm_rows: Vec<(SourceArm, usize)> = Vec::new();
        for sample in samples {
            if let LegBoundary::ArmEntry(arm) = sample.boundary {
                if arm_rows.iter().any(|(a, _)| *a == arm) { continue; }
                if let Some(row) = arm_entry_row(tcx, arm) { arm_rows.push((arm, row)); }
            }
        }
        // Each branch expression's last row: where its arms meet in the
        // drawing (the `}` of `let v = if … { … } else { … };`).
        let mut end_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for (branch, _) in &fork_rows {
            if let rustc_hir::Node::Expr(expr) = tcx.hir_node(*branch) {
                if matches!(expr.kind, rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal))
                    && !expr.span.from_expansion()
                {
                    end_rows.push((*branch, tcx.sess.source_map().lookup_char_pos(expr.span.hi()).line));
                }
            }
        }
        // Each branch's region in MIR: its first switch and its join. A
        // sample strictly inside (dominated by the switch's block, not by
        // the join) runs on one of its arms, even when the facts give it the
        // leg the branch left (an arm's exit path before the join).
        let mut regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let Some(join) = facts.legs.join(branch) else { continue };
            if !regions.iter().any(|(b, _, _)| *b == branch) { regions.push((branch, switch.edge.switch.block, join)); }
        }
        // An arm's exit path before the join (its drops and storage ends
        // after the arm's last row): the facts give those samples the leg
        // the branch left. A sample inside the region that only one arm's
        // entries reach runs on that arm.
        let mut exit_paths: BTreeMap<usize, SourceArm> = BTreeMap::new();
        for (branch, switch_block, join) in &regions {
            let mut entries: Vec<(SourceArm, rustc_middle::mir::BasicBlock)> = Vec::new();
            for sample in samples {
                let LegBoundary::ArmEntry(arm) = sample.boundary else { continue };
                if arm.branch != *branch { continue; }
                if let Some(at) = point_locations(sample.output).last() { entries.push((arm, at.block)); }
            }
            let reach = |from: rustc_middle::mir::BasicBlock| {
                let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
                while let Some(b) = queue.pop() {
                    // (Through the join too: a block every arm reaches, such
                    // as the `return` after it, runs on none of them alone.)
                    if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
                    queue.extend(body.basic_blocks[b].terminator().successors());
                }
                seen
            };
            let reached: Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)> = entries.iter().map(|(arm, b)| (*arm, reach(*b))).collect();
            for (index, sample) in samples.iter().enumerate() {
                if sample.leg.iter().any(|a| a.branch == *branch) { continue; }
                let Some(at) = point_locations(sample.output).first().copied() else { continue };
                if !dominates(*switch_block, at.block) || after_join(at, *join) || at.block == *switch_block { continue; }
                if let Some(arm) = only_reaching(&reached, &at.block) { exit_paths.insert(index, arm); }
            }
        }
        // What runs on an arm's leg after the `break` or `continue` the arm
        // ends with, inside the loop or block it leaves, is that path's way
        // out: its drops and storage ends, which carry the closing braces of
        // the scopes they end, and the jump, which has no span of its own. It
        // runs as the path leaves, on the jump's row (sample -> row). Drawn
        // there, the arm's leg ends where its path leaves. (Code after the
        // loop a `break` leaves runs on its own rows.)
        let mut jump_rows: BTreeMap<usize, usize> = BTreeMap::new();
        for (index, sample) in samples.iter().enumerate() {
            let leg = canonical_sample_leg(sample, index, &continuations, &resumes, &exit_paths, &nesting, &after_join);
            let Some(arm) = leg.last() else { continue };
            let Some(&(_, row)) = arm_jumps.iter().find(|(a, _)| a == arm) else { continue };
            let Some(&(_, target)) = jump_targets.iter().find(|(a, _)| a == arm) else { continue };
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            let span = body.source_info(at).span;
            if row < sample.row && (span.is_dummy() || target.contains(span.source_callsite())) {
                jump_rows.insert(index, row);
            }
        }
        // Branch rows for the renderer (see `BodyModel::branch_rows`).
        let mut branch_rows: BTreeMap<String, (Option<usize>, Option<usize>)> = BTreeMap::new();
        for (branch, fork) in &fork_rows {
            let resumed_exit = resumes.iter().find(|(arm, _)| arm.branch == *branch).and_then(|(arm, _)| samples.iter()
                .filter(|s| s.boundary == LegBoundary::ArmExit(*arm)).map(|s| s.row).max());
            // (On the rows the samples are drawn: an arm's way out through
            // its `break` or `continue` is on the jump's row. A branch whose
            // every arm leaves that way has nothing to join.)
            let arms: Vec<SourceArm> = samples.iter().flat_map(|s| s.leg.iter().copied()).filter(|a| a.branch == *branch).collect();
            let all_jump = !arms.is_empty() && arms.iter().all(|a| arm_jumps.iter().any(|(j, _)| j == a));
            let loop_end = (loop_branches.contains(branch) && !all_jump).then(|| samples.iter().enumerate()
                .filter(|(_, s)| s.leg.iter().any(|a| a.branch == *branch && !continuations.contains(a)))
                .map(|(i, s)| jump_rows.get(&i).copied().unwrap_or(s.row)).max()).flatten();
            // (Only where MIR has a join: when every arm returns, nothing joins.)
            let end = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| facts.legs.join(*branch).is_some());
            let join = table.join_row(function.body, *branch).or(resumed_exit).or(loop_end).or(end);
            branch_rows.insert(format!("{:?}", branch.local_id), (Some(*fork), join));
        }
        // Per place: boundaries, intervals per leg, forks, holes.
        let locals: BTreeMap<&str, BTreeSet<Local>> = facts.columns.iter()
            .fold(BTreeMap::new(), |mut acc, c| { acc.entry(c.name.as_str()).or_insert_with(BTreeSet::new).insert(c.local); acc });
        let mut places = BTreeMap::new();
        let mut places_by_local = BTreeMap::new();
        for (&name, set) in &locals {
            // One place per MIR local: same-name bindings stay apart.
            for &local in set {
                let only = BTreeSet::from([local]);
                let column = RowPlanColumn { name, local: Some(local), locals: Some(&only), synthetic: None };
                let model = Self::place(name, column, &only, samples, &by_sample, &ctx, &fork_rows,
                    extra.get(name).map_or(&[][..], Vec::as_slice), &facts.legs.terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &join_edges, &arm_ends, &arm_jumps, &jump_rows, &binding_reads, &reinit_fields);
                if set.len() == 1 { places.insert(name.to_owned(), model.clone()); }
                places_by_local.insert(place_key(name, local), model);
            }
            if set.len() > 1 {
                // (`places` keeps its by-name entry for a name several
                // bindings share, as before; `places_by_local` separates them.)
                let column = RowPlanColumn { name, local: None, locals: Some(set), synthetic: None };
                let model = Self::place(name, column, set, samples, &by_sample, &ctx, &fork_rows,
                    extra.get(name).map_or(&[][..], Vec::as_slice), &facts.legs.terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &join_edges, &arm_ends, &arm_jumps, &jump_rows, &binding_reads, &reinit_fields);
                places.insert(name.to_owned(), model);
            }
        }
        let mut synthetic: BTreeSet<TransientPlace> = facts.rows.iter().flat_map(|row| &row.facts)
            .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.clone()), _ => None }).collect();
        let mut temporaries: BTreeMap<usize, TempPlaceModel> = BTreeMap::new();
        for temp in &facts.temps {
            let place = TransientPlace { local: temp.local, projection: Vec::new() };
            let name = synthetic_name(&place);
            let extended = temp.extended || temp.extension.is_some();
            if extended { synthetic.insert(place); }
            temporaries.insert(temp.local.index(), TempPlaceModel {
                local: temp.local.index(),
                name,
                row: temp.created_line,
                extended,
                held_by: temp.held_by.clone(),
            });
        }
        for place in &synthetic {
            let name = synthetic_name(place);
            temporaries.entry(place.local.index()).or_insert_with(|| TempPlaceModel {
                local: place.local.index(),
                name: name.clone(),
                row: facts.rows.iter().find_map(|r| r.facts.iter().any(|ev| matches!(&ev.fact, Fact::TempDrop { place: p, .. } if p == place)).then_some(r.line)).unwrap_or(function.line),
                extended: facts.temporary(place.local).is_some_and(|t| t.extended || t.extension.is_some()),
                held_by: facts.temporary(place.local).map_or_else(Vec::new, |t| t.held_by.clone()),
            });
            let column = RowPlanColumn { name: &name, local: None, locals: None, synthetic: Some(place) };
            let locals = BTreeSet::from([place.local]);
            let model = Self::place(&name, column, &locals, samples, &by_sample, &ctx, &fork_rows,
                extra.get(&name).map_or(&[][..], Vec::as_slice), &facts.legs.terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &join_edges, &arm_ends, &arm_jumps, &jump_rows, &binding_reads, &reinit_fields);
            places.insert(name, model);
        }
        // D1: tag arm transfers that write into a conditional's staging
        // temporary when MIR assigns the visible destination only at the
        // common assignment after the branches join (`Join::changes`'s
        // `result_store`). Only transfers whose LHS temporary actually feeds
        // `result_store` are staged (so a direct assignment inside a branch's
        // short-circuit condition, `{ h = H(&a); d }`, is never marked staged).
        let mut join_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let Some(join) = facts.legs.join(branch) else { continue };
            match join_regions.iter_mut().find(|(b, _, _)| *b == branch) {
                Some((_, sb, _)) if rpo[switch.edge.switch.block.index()] < rpo[sb.index()] => *sb = switch.edge.switch.block,
                Some(_) => {}
                None => join_regions.push((branch, switch.edge.switch.block, join)),
            }
        }
        let mut staged_cache: BTreeMap<rustc_middle::mir::Location, BTreeSet<Local>> = BTreeMap::new();
        let compute_staged_temps = |store: rustc_middle::mir::Location| -> BTreeSet<Local> {
            use rustc_middle::mir::Operand;
            let collect_rv = |rv: &Rvalue<'_>, out: &mut Vec<Local>| {
                let mut op = |o: &Operand<'_>| match o {
                    Operand::Move(p) | Operand::Copy(p) => out.push(p.local),
                    _ => {}
                };
                match rv {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) | Rvalue::Repeat(o, _) => op(o),
                    Rvalue::BinaryOp(_, ops) => { op(&ops.0); op(&ops.1); }
                    Rvalue::Aggregate(_, ops) => ops.iter().for_each(op),
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) | Rvalue::Discriminant(p) | Rvalue::CopyForDeref(p) => out.push(p.local),
                    _ => {}
                }
            };
            let is_temp = |l: Local| !facts.bindings.locals.contains_key(&l);
            let mut needed = BTreeSet::new();
            let mut seed = Vec::new();
            if let Some(stmt) = body.basic_blocks[store.block].statements.get(store.statement_index) {
                if let StatementKind::Assign(a) = &stmt.kind { collect_rv(&a.1, &mut seed); }
            } else if let TerminatorKind::Call { args, .. } = &body.basic_blocks[store.block].terminator().kind {
                for arg in args.iter() {
                    if let Operand::Move(p) | Operand::Copy(p) = &arg.node { seed.push(p.local); }
                }
            }
            for l in seed { if is_temp(l) { needed.insert(l); } }
            loop {
                let before = needed.len();
                for data in body.basic_blocks.iter() {
                    if data.is_cleanup { continue; }
                    for stmt in &data.statements {
                        let StatementKind::Assign(a) = &stmt.kind else { continue };
                        if !needed.contains(&a.0.local) { continue; }
                        let mut rhs = Vec::new();
                        collect_rv(&a.1, &mut rhs);
                        for l in rhs { if is_temp(l) { needed.insert(l); } }
                    }
                    if let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind {
                        if needed.contains(&destination.local) {
                            for arg in args.iter() {
                                if let Operand::Move(p) | Operand::Copy(p) = &arg.node {
                                    if is_temp(p.local) { needed.insert(p.local); }
                                }
                            }
                        }
                    }
                }
                if needed.len() == before { break; }
            }
            needed
        };
        debug_assert_eq!(arrow_records.len(), record_locs.len(), "one location per arrow record");
        for (rec, loc) in arrow_records.iter_mut().zip(record_locs.iter()) {
            let Some(at) = *loc else { continue };
            let dest = match &rec.arrow {
                Arrow::Borrow { holder, .. } => holder.as_str(),
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } => to.as_str(),
                _ => continue,
            };
            if dest.ends_with("()") || is_return(dest) { continue; }
            let Some(dest_col) = column_of(facts, dest.trim_start_matches('*')) else { continue };
            let lhs_local = {
                let data = &body.basic_blocks[at.block];
                if let Some(stmt) = data.statements.get(at.statement_index) {
                    match &stmt.kind { StatementKind::Assign(a) => Some(a.0.local), _ => None }
                } else {
                    match &data.terminator().kind { TerminatorKind::Call { destination, .. } => Some(destination.local), _ => None }
                }
            };
            let Some(lhs) = lhs_local else { continue };
            let in_sample_branch = |branch: rustc_hir::HirId| {
                sample_of.get(&SegmentPoint::After(at)).into_iter().flatten()
                    .chain(sample_of.get(&SegmentPoint::Before(at)).into_iter().flatten())
                    .any(|&idx| samples[idx].leg.iter().any(|arm| arm.branch == branch))
            };
            let staged = join_regions.iter().any(|&(branch, switch_block, join_loc)| {
                let in_arm = in_sample_branch(branch)
                    || (dominates(switch_block, at.block) && at.block != switch_block && !after_join(at, join_loc));
                if !in_arm { return false; }
                let Some(store) = facts.joins.get(&branch).and_then(|j| j.changes.get(&dest_col)).and_then(|c| c.result_store) else { return false };
                staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
            });
            if staged { rec.staged_branch_result = true; }
        }
        for (&record, &sample) in &release_samples {
            arrow_records[record].release_leg = Some(leg_label(&canonical_sample_leg(
                &samples[sample], sample, &continuations, &resumes, &exit_paths, &nesting, &after_join)));
            // (A loan that ends on a `break`'s or `continue`'s way out ends
            // where the places' boundaries put that sample: the jump's row.)
            if let Some(&row) = jump_rows.get(&sample) {
                let old = arrow_records[record].arrow.clone();
                for a in arrows.iter_mut().filter(|a| **a == old) { set_arrow_row(a, row); }
                set_arrow_row(&mut arrow_records[record].arrow, row);
            }
        }
        // A release on an alternative CFG successor must not act on the
        // holder's selected continuation. Preserve it as an explicitly
        // conditioned lender note, instead of connecting to any same-row dot.
        let mut release_notes = Vec::new();
        let mut off_path = BTreeSet::new();
        for (index, rec) in arrow_records.iter().enumerate() {
            let Arrow::Release { holder, lender, row, .. } = &rec.arrow else { continue };
            // D10 folds into a displayed lender. Holder-only HoldEnd facts
            // keep their own explanation; they do not claim a loan release.
            let Some(Lender::Column(_) | Lender::Deref(_)) = lender else { continue };
            let column = holder.as_ref().or_else(|| match lender {
                Some(Lender::Column(name) | Lender::Deref(name)) => Some(name),
                _ => None,
            });
            let Some(leg) = &rec.release_leg else { continue };
            let Some(place) = column.and_then(|name| places.get(name)) else { continue };
            let Some(live) = place.live.get(row) else { continue };
            // Canonical drawing legs can fold macro-internal branches. The
            // selected cell still identifies its exact MIR sample: retain
            // those raw edge choices when deciding whether an end belongs to it.
            let raw_different_arm = release_samples.get(&index).is_some_and(|&release| {
                let Some(CellRef::Point(point)) = place.cell_after.get(&(live.leg.clone(), *row)) else { return false };
                sample_of.get(point).filter(|found| !found.is_empty()).is_some_and(|found| found.iter().all(|&selected|
                    samples[release].leg.iter().any(|arm| samples[selected].leg.iter()
                        .any(|other| arm.branch == other.branch && arm.index != other.index))))
            });
            let different_arm = leg.split('/').filter_map(|part| part.rsplit_once('.')).any(|(branch, arm)|
                live.leg.split('/').filter_map(|part| part.rsplit_once('.')).any(|(b, a)| b == branch && a != arm));
            // An undivided continuation (e.g. an assertion macro) also must
            // not perform an end confined to one of its internal arms.
            let continuing_trunk = !leg.is_empty() && live.leg.is_empty()
                && live.state.as_ref().is_some_and(|state| state.reference_live == Some(true)
                    || holder.is_none() && (state.shared || state.mutable));
            if !raw_different_arm && !different_arm && !continuing_trunk { continue; }
            release_notes.push(ReleaseNote { body: rec.body.clone(), at: rec.at.clone(), edge: rec.edge.clone(),
                arrow: rec.arrow.clone(), leg: leg.clone(),
                condition: rec.release_condition.clone().expect("release occurrence condition"),
                holder_proven: rec.release_holder_proven, samples: rec.release_samples.clone() });
            off_path.insert(index);
        }
        // Keep other occurrences of the same arrow, even when drawing folds
        // give the successful and alternative successors the same leg label.
        let folded_arrows: BTreeSet<_> = off_path.iter().map(|&i| arrow_records[i].arrow.clone()).collect();
        let mut index = 0;
        arrow_records.retain(|_| { let keep = !off_path.contains(&index); index += 1; keep });
        arrows.retain(|arrow| !folded_arrows.contains(arrow)
            || arrow_records.iter().any(|rec| rec.arrow == *arrow));
        // An arrow endpoint lies on its place's live interval: if the primary
        // release holder isn't live at its row, check any other end_place
        // candidate (e.g. a live stored reference `vr` when the earlier ref
        // `r` is already dead); if none is live, it becomes the lender's
        // anonymous reacquire (D12).
        let is_holder_live = |h: &str, row: usize| places.get(h).is_some_and(|place: &PlaceModel| place.legs.values().flatten()
            .any(|iv| iv.from <= row && row <= iv.to && live_value(&iv.state)));
        for rec in &mut arrow_records {
            if let Arrow::Release { holder, row, .. } = &mut rec.arrow {
                if !holder.as_deref().is_some_and(|h| is_holder_live(h, *row)) {
                    *holder = rec.release_holders.iter().find(|h| is_holder_live(h, *row)).cloned();
                }
            }
        }
        // One drawing per equal arrow, but keep every occurrence and loan
        // behind it. A shared display row is not a loan or holder identity.
        arrows = arrow_records.iter().map(|r| r.arrow.clone()).collect();
        arrows.sort();
        arrows.dedup();
        let mut seen_releases = BTreeSet::new();
        arrows.retain(|a| match a {
            Arrow::Release { holder: Some(h), lender, row, .. } =>
                seen_releases.insert((h.clone(), lender.clone(), *row)),
            _ => true,
        });
        arrow_records.sort();
        arrow_records.dedup();
        writes.sort();
        writes.dedup();
        if std::env::var_os("RV3_ARROW_DUMP").is_some() {
            for rec in &arrow_records {
                if let Ok(json) = serde_json::to_string(rec) { eprintln!("ARROW {json}"); }
            }
            for note in &release_notes {
                if let Ok(json) = serde_json::to_string(note) { eprintln!("RELEASE_NOTE {json}"); }
            }
        }
        // Boundaries the model adds with no fact of their own: the storage
        // end and function exit that end a place (D9: a Copy value's or a
        // reference's scope end, with no drop), a receipt, a liveness end.
        let (fn_hir, fn_ancestors) = (hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), Vec::new());
        for (name, place) in &places {
            for &(row, at) in &place.borrow_receipts {
                let (hir, ancestors) = label_of(at);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "Borrow", row, hir, ancestors });
            }
            for boundary in place.boundaries.iter().filter(|b| !b.unbound) {
                let kind = match (boundary.structure, boundary.attachment) {
                    ("fn_exit", _) => "ScopeEnd",
                    ("fn_entry" | "fn_entry_field", _) => "Init",
                    (_, Some(Attachment::Receipt)) => "Init",
                    (_, Some(Attachment::LivenessEnd)) => "HolderEnd",
                    _ if boundary.effects.contains(&EffectKind::StorageDead) => "ScopeEnd",
                    _ => continue,
                };
                let (hir, ancestors) = boundary.at.map_or_else(|| (fn_hir.clone(), fn_ancestors.clone()), &label_of);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind, row: boundary.row, hir, ancestors });
            }
        }
        let rows = facts.rows.iter().map(|row| row.line);
        Self {
            call_kinds, function: tcx.def_path_str(function.body),
            first_line: rows.clone().min().unwrap_or(function.line).min(function.line),
            last_line: rows.max().unwrap_or(function.line),
            places, places_by_local, arrows, arrow_records, release_notes, coverage, fn_line: function.line, effects, branch_rows,
            return_is_unit, return_is_copy, return_is_ref: ret_ty.is_ref(), params, writes, payload_borrows, temporaries,
            transfers,
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one call site per column kind; the inputs are the body's shared indexes")]
    fn place(
        name: &str, column: RowPlanColumn<'_>, locals: &BTreeSet<Local>, samples: &[Sample],
        by_sample: &BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>>, ctx: &AttachCtx,
        fork_rows: &[(rustc_hir::HirId, usize)], extra: &[(usize, EffectKind, &'static str)],
        terminals: &[(usize, Vec<SourceArm>, SegmentPoint)], table: &StateTable, function: FunctionStart,
        joins_at: &dyn Fn(rustc_hir::HirId) -> Option<rustc_middle::mir::Location>, continuations: &[SourceArm], rpo: &[usize],
        loop_branches: &[rustc_hir::HirId], resumes: &[(SourceArm, rustc_middle::mir::Location)],
        branch_rows: &BTreeMap<String, (Option<usize>, Option<usize>)>,
        targets: &[(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)], arm_rows: &[(SourceArm, usize)],
        end_rows: &[(rustc_hir::HirId, usize)], nesting: &[(rustc_hir::HirId, usize)], returning_arms: &[SourceArm],
        regions: &[(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)],
        dominates: &dyn Fn(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock) -> bool,
        after_join: &dyn Fn(rustc_middle::mir::Location, rustc_middle::mir::Location) -> bool,
        dead_points: &[(usize, SegmentPoint)], exit_storage_ends: &[(SourceArm, Vec<Local>)],
        exit_paths: &BTreeMap<usize, SourceArm>, inherited_ends: &BTreeSet<(usize, String)>,
        join_edges: &[(SourceArm, BTreeMap<String, &'static str>)], arm_ends: &[(SourceArm, usize)],
        arm_jumps: &[(SourceArm, usize)], jump_rows: &BTreeMap<usize, usize>,
        binding_reads: &BTreeMap<Local, Vec<(rustc_middle::mir::BasicBlock, usize, usize)>>,
        reinit_fields: &BTreeSet<(usize, String)>,
    ) -> PlaceModel {
        // A `let` binding that doesn't exist at `at` (`_ => unreachable!()`
        // in `let s = match …`, the `?` in `let s = o?;`): no read of the
        // completed binding reaches it, so on that path the binding has no
        // scope to leave.
        let pending = |at: rustc_middle::mir::Location| !locals.is_empty() && locals.iter().all(|local| binding_reads.get(local)
            .is_some_and(|ranges| !ranges.iter().any(|&(bb, first, last)| bb == at.block && first <= at.statement_index && at.statement_index <= last)));
        let mut boundaries = Vec::new();
        let mut selections: BTreeMap<Selection, usize> = BTreeMap::new();
        let mut attachments: BTreeMap<Attachment, usize> = BTreeMap::new();
        let mut unexplained = Vec::new();
        let mut borrow_receipts = Vec::new();
        let mut per_leg: BTreeMap<String, Vec<(usize, Option<Permission>)>> = BTreeMap::new();
        // Each point's MIR location (parallel to `per_leg`).
        let mut per_leg_at: BTreeMap<String, Vec<Option<rustc_middle::mir::Location>>> = BTreeMap::new();
        let mut cell_after: BTreeMap<(String, usize), CellRef> = BTreeMap::new();
        let mut join_cells: BTreeMap<(String, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
        let mut cell_before: BTreeMap<(String, usize), SegmentPoint> = BTreeMap::new();
        let mut boundary_legs: Vec<Vec<rustc_hir::HirId>> = Vec::new();
        // Rows where a leg takes a joined state (a join, a loop exit, a break
        // target, a resumed arm's exit): there the leg the branch left is live.
        let mut join_marks: Vec<(usize, String)> = Vec::new();
        let mut reinit_legs: BTreeSet<String> = BTreeSet::new();
        let mut carried: BTreeMap<String, Vec<Carried>> = BTreeMap::new();
        let mut holder_sources: BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>> = BTreeMap::new();
        // Loop exits: (leg the loop leaves, row, state, location).
        let mut loop_exits: Vec<(String, usize, Option<Permission>, Option<rustc_middle::mir::Location>)> = Vec::new();
        // The legs each branch leaves (a nested branch leaves its arm).
        let mut parents: Vec<(rustc_hir::HirId, String)> = Vec::new();
        // (Branches in first-seen order: `HirId` has no order.)
        let mut branches: Vec<(rustc_hir::HirId, Vec<SourceArm>)> = Vec::new();
        // Samples in row order, and within a row in MIR order (reverse
        // postorder of their blocks, then statement): a row's last state is
        // what its last instruction leaves.
        // A loop's exit is drawn after its last pass: a continuation's
        // samples before the end of the loop's body sit on that end row.
        let body_end = |arm: &SourceArm| samples.iter()
            .filter(|s| s.leg.iter().any(|a| a.branch == arm.branch && a != arm)).map(|s| s.row).max();
        // (Not the loop's body arm: a `return` inside the body makes it a
        // path to the function's exit too, but its rows run inside the loop,
        // before the other arms' last row.)
        let head_of = |arm: &SourceArm| fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r);
        let runs_inside = |arm: &SourceArm, end: usize| head_of(arm).is_some_and(|head| samples.iter()
            .any(|s| s.leg.contains(arm) && s.row > head && s.row < end));
        let ends: Vec<(SourceArm, usize)> = continuations.iter().filter(|arm| loop_branches.contains(&arm.branch))
            .filter_map(|arm| Some((*arm, body_end(arm)?))).filter(|(arm, end)| !runs_inside(arm, *end)).collect();
        // An arm-entry sample is the switch edge into the arm: drawn on the
        // arm's entry row, not on its first statement.
        let entry_row = |sample: &Sample| match sample.boundary {
            LegBoundary::ArmEntry(arm) => arm_rows.iter().find(|(a, _)| *a == arm).map(|(_, r)| *r)
                .filter(|r| *r <= sample.row).unwrap_or(sample.row),
            _ => sample.row,
        };
        // (Only the exit tested at the loop's head moves: a `break` path's
        // samples inside the body keep their own rows.)
        let head_row = |arm: &SourceArm| fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r);
        // (Code that runs after a break target, such as `let (s, n) = loop
        // { … };`'s binding, is drawn no higher than the target's row: the
        // line after the loop doesn't run above it.)
        let after_target = |sample: &Sample| point_locations(sample.output).first().copied().map_or(0, |at| targets.iter()
            .filter(|(to, _, _, _)| after_join(at, *to)).map(|(_, row, _, _)| *row).max().unwrap_or(0));
        // (A way out of an arm's `break` or `continue` is on the jump's row.)
        let drawn_row = |sample: &Sample, index: usize| jump_rows.get(&index).copied().unwrap_or_else(|| ends.iter()
            .filter(|(arm, _)| sample.leg.contains(arm) && head_row(arm).is_some_and(|head| sample.row <= head))
            .map(|(_, end)| *end).fold(entry_row(sample), usize::max).max(after_target(sample)));
        let mut order: Vec<usize> = (0..samples.len()).collect();
        order.sort_by_key(|&i| {
            let at = point_locations(samples[i].output).first().copied();
            (drawn_row(&samples[i], i), at.map_or(usize::MAX, |l| rpo.get(l.block.index()).copied().unwrap_or(usize::MAX)),
                at.map_or(0, |l| l.statement_index), i)
        });
        for index in order {
            let sample = &samples[index];
            let row = drawn_row(sample, index);
            // The leg as the place's timeline sees it: a loop's arm that
            // continues after it is its parent leg's continuation.
            let sample_leg = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join);

            for (depth, arm) in sample_leg.iter().enumerate() {
                let parent = leg_label(&sample_leg[..depth]);
                if !parents.iter().any(|(b, p)| *b == arm.branch && *p == parent) { parents.push((arm.branch, parent)); }
                let at = branches.iter().position(|(b, _)| *b == arm.branch).unwrap_or_else(|| {
                    branches.push((arm.branch, Vec::new()));
                    branches.len() - 1
                });
                let arms = &mut branches[at].1;
                if !arms.contains(arm) { arms.push(*arm); }
            }
            let input = table.row_plan_cell(function, column, sample.input);
            let output = table.row_plan_cell(function, column, sample.output);
            if let Some(Ok(cell)) = output.as_ref().map(|o| o.cell) {
                if !cell.holder_sources.is_empty() {
                    let entry = holder_sources.entry(row).or_default();
                    for (holder, loans) in &cell.holder_sources {
                        entry.entry(holder.clone()).or_default().extend(loans.iter().copied());
                    }
                }
            }
            let label = leg_label(&sample_leg);
            let (drawn_in, drawn_out) = (input.map(|i| Drawn::of(i.cell)), output.map(|o| Drawn::of(o.cell)));
            let (before, mut after) = (drawn_in.as_ref().map(Drawn::permission), drawn_out.as_ref().map(Drawn::permission));
            // (Until something acts on the field again: the table's later
            // cells keep the stale state too.)
            let acts_here = by_sample.get(&index).into_iter().flatten().any(|(place, kind, _)| place == name && *kind != EffectKind::Init);
            if acts_here || after.as_ref().is_some_and(Permission::has_value) { reinit_legs.remove(&label); }
            let was_active = reinit_legs.contains(&label);
            if reinit_fields.contains(&(index, name.to_owned())) { reinit_legs.insert(label.clone()); }
            let stale = |state: &mut Permission| if matches!(state.init, "moved" | "maybe" | "partly") { state.init = "own"; state.partial = false; };
            let mut before = before;
            if was_active { if let Some(b) = before.as_mut() { stale(b); } }
            if reinit_legs.contains(&label) { if let Some(a) = after.as_mut() { stale(a); } }
            // (Dropping parent-leg samples inside a branch's MIR region was
            // tried: more false strokes, see the report.)
            let _ = (regions, dominates);
            // No-MIR rows (the neighbour rule): nothing runs on this leg
            // between its previous point and this row, so the line arrives
            // here in the state it had (the sample's input). An arm's first
            // point arrives from its fork row in the state it entered with.
            // (Only where no deeper leg runs in between: rows a nested
            // branch's arms run aren't this leg's to carry.)
            let deeper = format!("{label}/");
            let nested_between = |from: usize, to: usize| per_leg.iter()
                .any(|(l, ps)| (label.is_empty() && !l.is_empty() || l.starts_with(&deeper)) && ps.iter().any(|(r, _)| *r > from && *r < to));
            let nested_fork = |from: usize| nested_between(from, row);
            let nested_effect = per_leg.get(&label).and_then(|ps| ps.last()).is_some_and(|(r, _)| nested_between(*r, row));
            {
                let at_in = point_locations(sample.input).first().copied();
                // (And only when the leg it left had that state at the fork
                // and kept it to this row: a borrow between the fork row and
                // the arm's first sample is the parent's, `v.first()` before
                // a `let … else`.)
                let parent = leg_label(&sample_leg[..sample_leg.len().saturating_sub(1)]);
                let parent_keeps = |fork: usize| per_leg.get(&parent).is_some_and(|ps| {
                    ps.iter().filter(|(r, _)| *r <= fork).last().is_some_and(|(_, st)| *st == before)
                        && ps.iter().filter(|(r, _)| *r > fork && *r <= row).all(|(_, st)| *st == before)
                });
                let fork_ok = sample_leg.last().and_then(|arm| fork_rows.iter().find(|(b, _)| *b == arm.branch)).map(|(_, f)| *f)
                    .filter(|fork| !nested_fork(*fork) && parent_keeps(*fork));
                let points = per_leg.entry(label.clone()).or_default();
                let arrival = match points.last() {
                    Some((r, state)) if *r < row && state.is_some() && *state == before && before != after && !nested_effect => Some(vec![row]),
                    // An arm's first point arrives from its fork row when it
                    // is an effect (its state changes there). (For every arm,
                    // B's renderer drew the leg the branch left over the
                    // arms' rows: +3 false claims.)
                    None => fork_ok.filter(|fork| *fork < row && before.as_ref().is_some_and(Permission::has_value)
                            && (before != after || join_carry_enabled()))
                        .map(|fork| vec![fork, row]),
                    _ => None,
                };
                let from = points.last().map(|(r, _)| *r);
                let first = points.is_empty();
                for r in arrival.into_iter().flatten() {
                    points.push((r, before.clone()));
                    per_leg_at.entry(label.clone()).or_default().push(at_in);
                    if input.is_some() {
                        cell_after.entry((label.clone(), r)).or_insert(CellRef::Point(sample.input));
                    }
                    carried.entry(label.clone()).or_default().push(Carried { row: r, from: from.unwrap_or(row), at: at_in.map(|l| format!("{l:?}")),
                        to: if first { "arm entry" } else { "effect" } });
                }
            }
            if input.is_some() {
                cell_before.entry((label.clone(), row)).or_insert(sample.input);
            }
            if output.is_some() {
                cell_after.insert((label.clone(), row), CellRef::Point(sample.output));
            }
            per_leg.entry(label.clone()).or_default().push((row, after.clone()));
            per_leg_at.entry(label.clone()).or_default().push(point_locations(sample.output).first().copied());
            // A branch whose other arms leave: the arm that goes on hands its
            // exit state to the leg the branch left (its only join).
            if let LegBoundary::ArmExit(arm) = sample.boundary {
                if let Some((_, to)) = resumes.iter().find(|(r, _)| *r == arm) {
                    if let Some(depth) = sample_leg.iter().position(|a| *a == arm) {
                        // (Where the branch expression ends, when a leaving
                        // arm's rows come after the resumed one's: the leg
                        // the branch left goes on after them.)
                        let row = end_rows.iter().find(|(b, _)| *b == arm.branch).map_or(row, |(_, end)| row.max(*end));
                        loop_exits.push((leg_label(&sample_leg[..depth]), row, after.clone(), Some(*to)));
                    }
                }
            }
            // A loop has no join: the leg it leaves continues from the state
            // where the selected successor leaves the loop.
            if let LegBoundary::LoopExit(arm) = sample.boundary {
                if let Some(depth) = sample_leg.iter().position(|a| *a == arm) {
                    loop_exits.push((leg_label(&sample_leg[..depth]), row, after.clone(), point_locations(sample.output).first().copied()));
                }
            }
            let key_changed = match (input, output) {
                (Some(a), Some(b)) => DrawKey::of(a.cell) != DrawKey::of(b.cell),
                (None, None) => false,
                _ => true,
            };
            let effects: BTreeSet<EffectKind> = by_sample.get(&index).into_iter().flatten()
                .filter(|(place, _, local)| place == name && local.is_none_or(|l| locals.contains(&l)))
                .map(|(_, kind, _)| *kind).collect();
            // A changed sample with no fact attached to it on this place:
            // the attachment rules look for the fact that explains it.
            let attachment = match (&drawn_in, &drawn_out) {
                (Some(a), Some(b)) if effects.is_empty() && before != after => {
                    let locations: BTreeSet<_> = point_locations(sample.input).into_iter()
                        .chain(point_locations(sample.output)).collect();
                    let records = locations.iter().flat_map(|at| ctx.by_location.get(at).into_iter().flatten())
                        .map(|&i| &ctx.records[i]);
                    let receipt = locations.iter().any(|at| ctx.writes.get(at).is_some_and(|w| !w.is_disjoint(locals)));
                    attach_rule(name, a, b, records, receipt)
                }
                _ => None,
            };
            if let Some(rule) = attachment { *attachments.entry(rule).or_insert(0) += 1; }
            // The place starts holding a loan here: it receives a borrow,
            // whether it is a reference or a value that carries one.
            if let Some(after_cell) = &drawn_out {
                let held_before: BTreeSet<usize> = drawn_in.iter().flat_map(|d| d.holds.iter().copied()).collect();
                if after_cell.holds.iter().any(|loan| !held_before.contains(loan))
                    && !borrow_receipts.iter().any(|(r, _)| *r == row)
                {
                    if let Some(&at) = point_locations(sample.output).first() { borrow_receipts.push((row, at)); }
                }
            }
            // A storage end of an empty slot is no effect a student sees
            // (EmptyStorage); any other fact is.
            let effects = if inherited_ends.contains(&(index, name.to_owned())) {
                // (A move inherited from the parent only on a field the
                // drawing shows, one with a dot of its own: otherwise its
                // column has no line for the move to end.)
                let shown = boundaries.iter().any(|b: &ModelBoundary| b.selection.is_dot() && !b.effects.is_empty());
                inherited_end(effects, before.as_ref().map(Permission::has_value)).into_iter()
                    .filter(|k| *k != EffectKind::Move || shown).collect()
            } else { effects };
            let holds_value = before.as_ref().is_some_and(Permission::has_value) || after.as_ref().is_some_and(Permission::has_value);
            let direct = effects.iter().any(|k| *k != EffectKind::StorageDead) || !effects.is_empty() && holds_value;
            let mut selection = select(before.as_ref(), after.as_ref(), direct || attachment.is_some(), sample.effect, key_changed);
            if std::env::var("RV3_DRAW_MODEL_DUMP").is_ok_and(|v| v == name) && (key_changed || !effects.is_empty()) {
                eprintln!("DUMP {name} row {row} (sample row {}) leg [{label}] {:?} in {:?} out {:?} {:?} {:?}", sample.row,
                    sample.boundary, sample.input, sample.output, effects, selection);
            }
            if selection == Selection::Effect && !effects.is_empty()
                && effects.iter().all(|k| matches!(k, EffectKind::BorrowEnd | EffectKind::HoldEnd))
                // (Or a place with no cell on either side: its storage has
                // ended, it has no line to put the dot on.)
                && (before.as_ref().is_some_and(|b| before == after && !live_value(b)) || before.is_none() && after.is_none())
            {
                selection = Selection::DeadHolderRelease;
            }
            *selections.entry(selection).or_insert(0) += 1;
            if selection == Selection::Unexplained { unexplained.push(row); }
            if selection.is_dot() {
                // A liveness-only change doesn't split the place's own
                // timeline at a branch (it ends a reference's use, D9).
                let liveness_only = matches!((&before, &after), (Some(a), Some(b))
                    if Permission { reference_live: None, ..a.clone() } == Permission { reference_live: None, ..b.clone() });
                if !liveness_only { boundary_legs.push(sample_leg.iter().map(|arm| arm.branch).collect()); }
                let at = point_locations(sample.output).first().copied();
                let drops = ctx.drops.get(&index).into_iter().flatten()
                    .filter(|(path, local, _)| path == name && local.is_some_and(|l| locals.contains(&l)))
                    .map(|(_, _, drop)| drop.clone()).collect();
                let loan_ends = ctx.loan_ends.get(&index).and_then(|places| places.get(name)).cloned().unwrap_or_default();
                let reassigned_value = ctx.reassignments.get(&index).is_some_and(|places| places.contains(name));
                let assigned_part = ctx.part_assignments.get(&index).and_then(|parts| parts.get(name)).cloned()
                    .filter(|part| part != name);
                // (A storage end where the binding doesn't exist, on the way
                // out of its own initializer, ends nothing it has.)
                let unbound = !effects.is_empty() && effects.iter().all(|e| matches!(e, EffectKind::StorageDead | EffectKind::ScopeEnd))
                    && at.is_some_and(&pending);
                boundaries.push(ModelBoundary { branch: None, sample: Some(index), row: row, leg: label, drops, loan_ends, reassigned_value, assigned_part, unbound, changed: key_changed, selection, attachment, at, effects, structure: structure(sample.boundary) });
            }
        }
        for &(row, effect, structure) in extra {
            boundaries.push(ModelBoundary { branch: None, sample: None, row, leg: String::new(), changed: false, selection: Selection::Effect, attachment: None, at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound: false, effects: BTreeSet::from([effect]), structure });
        }
        // A function exit ends every place that still has a cell there.
        for (row, leg, point) in terminals {
            let unbound = point_locations(*point).first().is_some_and(|&at| pending(at));
            if let Some(cell) = table.row_plan_cell(function, column, *point) {
                let at = point_locations(*point).first().copied();
                let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
                    && !resumes.iter().any(|(r, to)| r == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
                // (The samples' canonical order.)
                {
                    leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                        arm.branch.local_id.as_usize(), arm.index));
                }
                // (In row order: a path that leaves early, a `break 'outer`,
                // reaches its exit on an earlier row than the leg's last.)
                let points = per_leg.entry(leg_label(&leg)).or_default();
                let at = points.iter().position(|(r, _)| r > row).unwrap_or(points.len());
                let exit_state = Some(Drawn::of(cell.cell).permission());
                // (The neighbour rule at the exit: the line arrives on the
                // exit row in the state it last had, then ends there; an
                // unused reference parameter's line reaches its scope end.)
                let arrival = at.checked_sub(1).and_then(|i| points.get(i)).filter(|(r, st)| *r < *row && st.is_some() && *st != exit_state)
                    .map(|(_, st)| st.clone());
                let locations = per_leg_at.entry(leg_label(&leg)).or_default();
                if let Some(state) = arrival {
                    points.insert(at, (*row, state));
                    locations.insert(at.min(locations.len()), point_locations(*point).first().copied());
                    carried.entry(leg_label(&leg)).or_default().push(Carried { row: *row, from: points[at.saturating_sub(1)].0, at: None, to: "exit" });
                    points.insert(at + 1, (*row, exit_state));
                    locations.insert((at + 1).min(locations.len()), point_locations(*point).first().copied());
                } else {
                    points.insert(at, (*row, exit_state));
                    locations.insert(at.min(locations.len()), point_locations(*point).first().copied());
                }
                cell_before.entry((leg_label(&leg), *row)).or_insert(*point);
                cell_after.entry((leg_label(&leg), *row)).or_insert(CellRef::Point(*point));
                boundaries.push(ModelBoundary { branch: None, sample: None, row: *row, leg: leg_label(&leg), changed: false, selection: Selection::Effect, attachment: None, at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound, effects: BTreeSet::new(), structure: "fn_exit" });
            }
        }
        let mut joins = Vec::new();
        let mut arm_joins = Vec::new();
        for (branch, arms) in &branches {
            let exits: Vec<Option<Permission>> = arms.iter()
                .map(|arm| table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).permission())).collect();
            // After the branch, the leg it left continues from the joined
            // cell: its state before the branch doesn't carry across it.
            // (A branch the table has no join row for, such as a match whose
            // value is stored, joins where MIR's join location is.)
            let mir_join_row = joins_at(*branch).and_then(|at| samples.iter()
                .find(|s| point_locations(s.input).contains(&at) || point_locations(s.output).contains(&at)).map(|s| s.row));
            let _ = mir_join_row; // (tried as a fallback join row: more regressions than fixes; see the report)
            // (The join is drawn where the branch expression ends, when that
            // comes before the table's join row.)
            let end_row = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| joins_at(*branch).is_some());
            let join_row = match (table.join_row(function.body, *branch), end_row) {
                (Some(row), Some(end)) => Some(row.min(end)),
                (row, end) => row.or(end),
            };
            // A resumed/undivided arm can suppress the geometric join
            // seam, but not the compiler join's explanation on its stroke.
            if let Some(join) = join_row {
                for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                    join_cells.entry((parent.clone(), join)).or_default().push(*branch);
                }
            }
            if let Some(join) = join_row.filter(|_| !resumes.iter().any(|(r, _)| r.branch == *branch)) {
                let join_ref = table.row_plan_join(function, column, *branch).map(|_| CellRef::Join(*branch))
                    .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)).map(|_| CellRef::Point(SegmentPoint::Before(at)))));
                let joined = table.row_plan_join(function, column, *branch).map(|cell| Drawn::of(cell.cell).permission())
                    .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)))
                        .map(|cell| Drawn::of(cell.cell).permission()))
                    .or_else(|| exits.iter().flatten().next().filter(|first| exits.iter().flatten().all(|e| e == *first)).cloned());
                let join_at = joins_at(*branch);
                for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                    let points = per_leg.entry(parent.clone()).or_default();
                    let locations = per_leg_at.entry(parent.clone()).or_default();
                    // Before the first point after the join (in MIR order on
                    // the join's own row), after every earlier one.
                    let at = (0..points.len()).find(|&i| points[i].0 > join
                        || points[i].0 == join && locations[i].zip(join_at).is_some_and(|(l, j)| after_join(l, j)))
                        .unwrap_or(points.len());
                    points.insert(at, (join, joined.clone()));
                    locations.insert(at, join_at);
                    if let Some(cref) = join_ref {
                        cell_after.entry((parent.clone(), join)).or_insert(cref);
                    }
                    join_marks.push((join, parent.clone()));
                }
            }
            // A liveness-only difference between the arms doesn't fork (m167).
            let exits: Vec<Option<Permission>> = exits.into_iter()
                .map(|e| e.map(|p| Permission { reference_live: None, ..p })).collect();
            // (A place no arm's cells mention isn't in this branch at all.)
            if exits.iter().all(Option::is_none) && !boundary_legs.iter().any(|leg| leg.contains(branch)) { continue; }
            let on_entry = arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
                .is_some_and(|cell| Drawn::of(cell.cell).has_value()));
            if forks(branch, on_entry, &boundary_legs, &exits) {
                let join = table.join_row(function.body, *branch);
                joins.push(join);
                arm_joins.push(join.or_else(|| branch_rows.get(&format!("{:?}", branch.local_id)).and_then(|(_, j)| *j)));
                // The fork and join are dots of this place's own.
                let fork = fork_rows.iter().find(|(b, _)| b == branch).map(|(_, row)| *row);
                let join = arm_joins.last().copied().flatten();
                for (row, structure) in [(fork, "fork"), (join, "join")] {
                    let Some(row) = row else { continue };
                    boundaries.push(ModelBoundary { branch: Some(*branch), sample: None, row, leg: String::new(), changed: false, selection: Selection::Effect, attachment: None, at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound: false, effects: BTreeSet::new(), structure });
                }
            }
        }
        // Break targets: the merged cell on the leg that goes on.
        for (to, row, leg, incoming) in targets {
            let at = Some(*to);
            // (At the target the resumed arm is over: the leg is its parent's.)
            let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
                && !resumes.iter().any(|(r, _)| r == arm)).collect();
            // (The samples' canonical order.)
            {
                leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                    arm.branch.local_id.as_usize(), arm.index));
            }
            let merged = table.row_plan_cell(function, column, SegmentPoint::Before(*to)).map(|c| Drawn::of(c.cell).permission())
                .or_else(|| merge_permissions(&incoming.iter()
                    .filter_map(|&p| table.row_plan_cell(function, column, p).map(|c| Drawn::of(c.cell).permission())).collect::<Vec<_>>()));
            if merged.is_none() { continue; }
            if table.row_plan_cell(function, column, SegmentPoint::Before(*to)).is_some() {
                cell_after.entry((leg_label(&leg), *row)).or_insert(CellRef::Point(SegmentPoint::Before(*to)));
            }
            loop_exits.push((leg_label(&leg), *row, merged, at));
        }
        for (parent, row, state, exit_at) in loop_exits {
            let points = per_leg.entry(parent.clone()).or_default();
            let locations = per_leg_at.entry(parent.clone()).or_default();
            let at = (0..points.len()).find(|&i| points[i].0 > row
                || points[i].0 == row && locations[i].zip(exit_at).is_some_and(|(l, j)| after_join(l, j)))
                .unwrap_or(points.len());
            points.insert(at, (row, state));
            locations.insert(at, exit_at);
            join_marks.push((row, parent.clone()));
        }
        // A row that never runs, inside a leg's span: the checked path's
        // state there, on the deepest leg that spans it; with no cell there
        // (the facts' rows have none either) the line stops: no claim on a
        // row that never runs.
        for &(row, point) in dead_points {
            if per_leg.values().flatten().any(|(r, _)| *r == row) { continue; }
            let cell = table.row_plan_cell(function, column, point).map(|cell| Drawn::of(cell.cell).permission());
            let spans = |points: &Vec<(usize, Option<Permission>)>| points.iter().any(|(r, s)| *r < row && s.is_some())
                && points.iter().any(|(r, _)| *r > row);
            let Some(label) = per_leg.iter().filter(|(_, p)| spans(p)).map(|(l, _)| l.clone())
                .max_by_key(|l| if l.is_empty() { 0 } else { l.split('/').count() }) else { continue };
            let points = per_leg.get_mut(&label).expect("leg");
            let locations = per_leg_at.entry(label.clone()).or_default();
            let at = (0..points.len()).find(|&i| points[i].0 > row).unwrap_or(points.len());
            points.insert(at, (row, cell));
            locations.insert(at.min(locations.len()), point_locations(point).first().copied());
            cell_after.entry((label, row)).or_insert(CellRef::Point(point));
        }
        if std::env::var("RV3_DRAW_MODEL_DUMP").is_ok_and(|v| v == name) {
            for (label, points) in &per_leg {
                eprintln!("DUMP {name} leg [{label}] points {:?}", points.iter().map(|(r, p)| (r, p.as_ref().map(|p| p.init))).collect::<Vec<_>>());
            }
            eprintln!("DUMP {name} dead {:?} cells {:?}", dead_points, dead_points.iter().map(|(_, p)| table.row_plan_cell(function, column, *p).map(|c| Drawn::of(c.cell).permission().init)).collect::<Vec<_>>());
            eprintln!("DUMP {name} rowcells {:?}", table.row_cells(function, column, &[]).map(|(line, i, o, _, b)| (line, i.map(|c| Drawn::of(c.cell).permission().init), o.map(|c| Drawn::of(c.cell).permission().init), b)).collect::<Vec<_>>());
            eprintln!("DUMP {name} resumes {:?} targets {:?}", resumes.iter().map(|(a, _)| leg_label(&[*a])).collect::<Vec<_>>(),
                targets.iter().map(|(t, r, l, _)| (*t, *r, leg_label(l))).collect::<Vec<_>>());
        }
        let mut holes = Vec::new();
        let mut legs = BTreeMap::new();
        // D9/D10 terminal: a leg whose last arm returns from the function
        // ends the place there; a scope-end boundary at its last row, unless
        // one is there already.
        for (label, points) in &per_leg {
            let Some(last_arm) = label.rsplit('/').next().filter(|l| !l.is_empty()) else { continue };
            // (Or one that breaks or continues past the end of the place's
            // storage.)
            let breaks_out = exit_storage_ends.iter().any(|(a, ended)| leg_label(&[*a]) == last_arm && ended.iter().any(|l| locals.contains(l)));
            let returns = returning_arms.iter().any(|a| leg_label(&[*a]) == last_arm);
            if !returns && !breaks_out { continue; }
            let Some(&(row, ref state)) = points.last() else { continue };
            if state.is_none() { continue; }
            let unbound = per_leg_at.get(label).and_then(|at| at.last().copied().flatten()).is_some_and(&pending);
            // (Only where the path ends: a leg the place goes on from, on a
            // deeper arm such as a `?`'s continuing arm, isn't left here.)
            if !path_ends(&per_leg, label, row) { continue; }
            let ends = |b: &ModelBoundary| b.row == row && b.leg == *label && (b.structure == "fn_exit"
                || b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop)));
            if !boundaries.iter().any(ends) {
                boundaries.push(ModelBoundary { branch: None, sample: None, row, leg: label.clone(), changed: false, selection: Selection::Effect, attachment: None, at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound,
                    effects: BTreeSet::from([EffectKind::ScopeEnd]), structure: "fn_exit" });
            }
        }
        // A leg whose last arm ends with a `break` or `continue` of its own
        // leaves on that row, whatever it drops on the way out: the exit
        // (no effect of its own) marks where its path ends.
        for (label, points) in &per_leg {
            let Some(last_arm) = label.rsplit('/').next().filter(|l| !l.is_empty()) else { continue };
            let Some(row) = arm_jumps.iter().find(|(a, _)| leg_label(&[*a]) == last_arm).map(|(_, row)| *row) else { continue };
            let Some(&(last, _)) = points.last() else { continue };
            if last > row || !path_ends(&per_leg, label, last)
                || boundaries.iter().any(|b: &ModelBoundary| b.row == row && b.leg == *label && b.structure == "fn_exit") { continue; }
            boundaries.push(ModelBoundary { branch: None, sample: None, row, leg: label.clone(), changed: false, selection: Selection::Effect, attachment: None, at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound: false,
                effects: BTreeSet::new(), structure: "fn_exit" });
        }
        // Full sampling: a run of points with no cell between two equal
        // states with a value is the place unchanged where the table has no
        // cell of its own (an edge, a switch); nothing acts on it there.
        // (Not across a row that never runs.)
        let dead_rows: Vec<usize> = dead_points.iter().map(|(row, _)| *row).collect();
        for points in per_leg.values_mut() { fill_unobserved(points, Permission::has_value, &dead_rows); }
        // Same-leg propagation to the join: an arm whose last point comes
        // before the row its branch joins on holds that state to the join,
        // when its own edge into the join (`Join::incoming`) agrees on what
        // the place holds. (Carrying the last point without that check drew
        // moved values as held: 4 → 39 false claims in ssE4m.)
        let labels: Vec<String> = if join_carry_enabled() { per_leg.keys().cloned().collect() } else { Vec::new() };
        for label in labels {
            let Some((parent, last_arm)) = label.rsplit_once('/').map(|(p, a)| (p.to_owned(), a.to_owned()))
                .or_else(|| (!label.is_empty()).then(|| (String::new(), label.clone()))) else { continue };
            if boundaries.iter().any(|b: &ModelBoundary| b.leg == label && b.structure == "fn_exit") { continue; }
            let points = &per_leg[&label];
            let Some(&(last_row, ref state)) = points.iter().max_by_key(|(r, _)| *r) else { continue };
            let Some(state) = state.clone().filter(Permission::has_value) else { continue };
            let edges: Vec<&'static str> = join_edges.iter().filter(|(arm, _)| leg_label(&[*arm]) == last_arm)
                .filter_map(|(_, cells)| cells.get(name).copied()).collect();
            if edges.is_empty() || edges.iter().any(|init| *init != state.init) { continue; }
            let Some(join) = join_marks.iter().filter(|(r, l)| *l == parent && *r > last_row).map(|(r, _)| *r).min() else { continue };
            // (Not an arm of a branch inside a loop: its path goes back to the
            // loop's head, and the row after it is the loop's, not the arm's.)
            if branches.iter().any(|(b, arms)| loop_branches.contains(b) && arms.iter().any(|a| leg_label(&[*a]) == last_arm)) { continue; }
            // (To the arm's own last row at most: its closing brace, not
            // through a sibling's rows, even a sibling that never runs.)
            let end = arm_ends.iter().find(|(a, _)| leg_label(&[*a]) == last_arm).map(|(_, e)| *e);
            let join = end.map_or(join, |e| e.min(join));
            if join <= last_row { continue; }
            // (Not over a nested branch that starts at or after the leg's last
            // point: its arms own those rows, even one that never runs.)
            let deeper = format!("{label}/");
            if per_leg.iter().any(|(l, ps)| l.starts_with(&deeper) && ps.iter().any(|(r, _)| *r >= last_row && *r < join)) { continue; }
            // (Nor across a sibling arm's rows: an `if` arm ends at
            // `} else {`, and the `else` arm's rows aren't its to claim.)
            let branch = last_arm.split('.').next().unwrap_or_default().to_owned();
            let sibling = |l: &str| l != label && l.rsplit_once('/').map_or((String::new(), l.to_owned()), |(p, a)| (p.to_owned(), a.to_owned()))
                .1.split('.').next() == Some(branch.as_str());
            if per_leg.iter().any(|(l, ps)| sibling(l) && ps.iter().any(|(r, _)| *r >= last_row && *r < join)) { continue; }
            let at = per_leg_at.get(&label).and_then(|l| l.last().copied().flatten());
            per_leg.get_mut(&label).expect("leg").push((join, Some(state)));
            per_leg_at.entry(label.clone()).or_default().push(at);
            carried.entry(label.clone()).or_default().push(Carried { row: join, from: last_row, at: at.map(|l| format!("{l:?}")), to: "join" });
        }
        // D9 between samples: a reference whose liveness ends with no sample
        // of its own (no use after its last row, `&mut self` never used)
        // ends its line on its last live row, with that end as a dot.
        for (label, points) in &per_leg {
            for pair in points.windows(2) {
                let ((r1, Some(a)), (r2, Some(b))) = (&pair[0], &pair[1]) else { continue };
                if r1 >= r2 || a.reference_live != Some(true) || b.reference_live != Some(false) { continue; }
                if (Permission { reference_live: None, ..a.clone() }) != (Permission { reference_live: None, ..b.clone() }) { continue; }
                if boundaries.iter().any(|x: &ModelBoundary| x.leg == *label && x.row == *r1 && x.selection.is_dot()) { continue; }
                boundaries.push(ModelBoundary { branch: None, sample: None, row: *r1, leg: label.clone(), changed: true, selection: Selection::Effect,
                    attachment: Some(Attachment::LivenessEnd), at: None, drops: Vec::new(), loan_ends: LoanEnds::default(), reassigned_value: false, assigned_part: None, unbound: false, effects: BTreeSet::new(), structure: "row" });
            }
        }
        let live = live_rows(&per_leg, &join_marks);
        let mut unobserved_rows = BTreeMap::new();
        for (label, points) in per_leg {
            let gaps = unobserved(&points, Permission::has_value);
            if !gaps.is_empty() { unobserved_rows.insert(label.clone(), gaps); }
            holes.extend(self::holes(&points, Permission::has_value));
            legs.insert(label, intervals(&without_row_transients(&points)));
        }
        holes.sort_unstable();
        holes.dedup();
        PlaceModel { name: name.to_owned(), local: (locals.len() == 1).then(|| locals.iter().next().map(|l| l.index())).flatten(), locals: locals.clone(), cell_after, join_cells, cell_before, legs, selections, attachments, unexplained, borrow_receipts, boundaries, forks: joins, holes, arm_forks: arm_joins, unobserved: unobserved_rows, live, carried, holder_sources }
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
    /// Unobserved ranges inside places' extents, over every leg.
    unobserved: usize,
    unplaced: BTreeMap<String, usize>,
    /// Samples per selection class, over every place.
    selections: BTreeMap<Selection, usize>,
    /// Changed samples each attachment rule made effects.
    attachments: BTreeMap<Attachment, usize>,
    effects: usize,
    placed: usize,
    not_drawn: usize,
    items: Vec<(&'static str, String, usize, String)>,
}

/// Compare the models with the walk's dots in the rendered timeline and
/// print one JSON line to stderr. Rows are source lines; a dot's column is
/// its ID's name without the `#n` of a repeated column.
pub(crate) fn census(models: &[BodyModel], timeline_svg: &str, synthetic_places: &BTreeMap<u64, TransientPlace>) {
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
            for (rule, n) in &place.attachments { *out.attachments.entry(*rule).or_insert(0) += n; }
            for row in &place.unexplained {
                out.items.push(("unexplained", name.clone(), *row, String::new()));
            }
            out.fact_holes += place.holes.len();
            out.unobserved += place.unobserved.values().map(Vec::len).sum::<usize>();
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
    // The model's effects in the annotation census's `RV3_EFF` layout, for
    // the clause-coverage report run over the model instead of raw facts.
    if std::env::var_os("RV3_DRAW_MODEL_EFF").is_some() {
        // A synthetic column's label, as the walk registered it (the
        // header's `data-hash` names the column; the row layout its place).
        let labels: BTreeMap<String, String> = header_labels(timeline_svg).into_iter()
            .filter_map(|(hash, label)| Some((synthetic_name(synthetic_places.get(&hash)?), label))).collect();
        for model in models {
            for e in &model.effects {
                let place = labels.get(&e.place).or_else(|| labels.get(e.place.split(['.', '[']).next().unwrap_or(&e.place)))
                    .unwrap_or(&e.place);
                eprintln!("RV3_MEFF\t{}\t{}\t{}\t{}\t{}\t{}", model.fn_line, e.row, place, e.kind, e.hir, e.ancestors.join(","));
            }
        }
    }
}

/// Column headers in a timeline SVG: `data-hash` to `data-rv-var`.
fn header_labels(svg: &str) -> Vec<(u64, String)> {
    svg.split('<').filter(|tag| tag.contains("data-rv-kind=\"header\"")).filter_map(|tag| {
        let attr = |name: &str| tag.split(&format!("{name}=\"")).nth(1)?.split('"').next().map(str::to_owned);
        Some((attr("data-hash")?.parse().ok()?, attr("data-rv-var")?))
    }).collect()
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
        // An arm that doesn't observe the place doesn't make it fork.
        assert!(!forks(&7, true, &[vec![]], &[Some('a'), None]));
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

    fn drawn(init: &'static str, lent: &[(usize, &'static str)], live: Option<bool>, holds: &[usize]) -> Drawn {
        Drawn { init, partial: false, lent: lent.to_vec(), reference_live: live, holds: holds.to_vec() }
    }

    fn rec(places: &[&str], loan: Option<usize>) -> EffectRec {
        EffectRec { kind: EffectKind::Move, places: places.iter().map(|p| p.to_string()).collect(), loan }
    }

    #[test]
    fn a_storage_end_of_an_empty_slot_is_no_dot() {
        let (moved, unassigned) = (perm("moved", false, None), perm("unassigned", false, None));
        assert_eq!(select(Some(&moved), Some(&unassigned), false, true, true), Selection::EmptyStorage);
        assert!(!Selection::EmptyStorage.is_dot());
    }

    #[test]
    fn a_fact_on_the_place_tree_explains_its_relatives() {
        assert!(related_places("s", "s") && related_places("s.a", "s") && related_places("s", "s.a.b"));
        assert!(related_places("*r", "r") && related_places("v[_]", "v"));
        assert!(!related_places("s", "st") && !related_places("s.a", "s.b"));
        let (own, partly) = (drawn("own", &[], None, &[]), drawn("partly", &[], None, &[]));
        // A move of `s.a` makes `s` partly moved.
        assert_eq!(attach_rule("s", &own, &partly, [rec(&["s.a"], None)].iter(), false), Some(Attachment::Place));
        assert_eq!(attach_rule("t", &own, &partly, [rec(&["s.a"], None)].iter(), false), None);
    }

    #[test]
    fn a_loan_fact_explains_every_place_that_gains_or_loses_it() {
        let (lent, free) = (drawn("own", &[(4, "shared")], None, &[]), drawn("own", &[], None, &[]));
        assert_eq!(loan_changes(&lent, &free), BTreeSet::from([4]));
        // The release of loan 4 names other places, but `x` loses it.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(4))].iter(), false), Some(Attachment::Loan));
        // Another loan doesn't.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(5))].iter(), false), None);
        // A holder's hold counts too.
        let (held, dropped) = (drawn("own", &[], Some(true), &[4]), drawn("own", &[], Some(true), &[]));
        assert_eq!(attach_rule("r", &held, &dropped, [rec(&["q"], Some(4))].iter(), false), Some(Attachment::Loan));
    }

    #[test]
    fn receipts_activations_and_liveness_ends_attach() {
        let (empty, own) = (drawn("unassigned", &[], None, &[]), drawn("own", &[], None, &[]));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), true), Some(Attachment::Receipt));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), false), None);
        let (reserved, active) = (drawn("own", &[(2, "shared")], None, &[]), drawn("own", &[(2, "mut")], None, &[]));
        assert!(activates(&reserved, &active));
        assert_eq!(attach_rule("v", &reserved, &active, std::iter::empty(), false), Some(Attachment::Activation));
        let (live, dead) = (drawn("own", &[], Some(true), &[1]), drawn("own", &[], Some(false), &[]));
        assert!(liveness_end(&live, &dead));
        assert_eq!(attach_rule("r", &live, &dead, std::iter::empty(), false), Some(Attachment::LivenessEnd));
        // Liveness plus a lost value is not just a liveness end.
        assert!(!liveness_end(&live, &drawn("moved", &[], Some(false), &[])));
    }

    #[test]
    fn a_call_is_named_as_written() {
        assert_eq!(written_callee("String::from(\"hi\")").as_deref(), Some("String::from"));
        // A method call's span starts at its name (MIR's `fn_span`).
        assert_eq!(written_callee("zip(b.iter())").as_deref(), Some("zip"));
        assert_eq!(written_callee("v.push(x)").as_deref(), Some("push"));
    }

    #[test]
    fn a_store_through_a_reference_changes_what_it_borrows() {
        let columns = |path: &str| ["self", "self.a", "v"].contains(&path).then(|| path.to_owned());
        assert_eq!(lender_columns(["*self.a"].into_iter(), columns), vec!["self".to_owned(), "self.a".to_owned()]);
        assert_eq!(lender_columns(["v[_]"].into_iter(), columns), vec!["v".to_owned()]);
        assert_eq!(lender_columns(["x"].into_iter(), columns), Vec::<String>::new());
    }

    #[test]
    fn a_statement_uses_its_operands_by_move_or_copy() {
        use rustc_middle::mir::{Local, Operand, Place};
        let (a, b) = (Place::from(Local::from_u32(1)), Place::from(Local::from_u32(2)));
        assert_eq!(statement_effects(&Rvalue::Use(Operand::Move(a))), vec![(a, "Move")]);
        assert_eq!(statement_effects(&Rvalue::Use(Operand::Copy(b))), vec![(b, "Copy")]);
    }

    #[test]
    fn an_operator_call_is_named_by_its_symbol() {
        assert_eq!(operator_symbol("add"), Some("+"));
        assert_eq!(operator_symbol("add_assign"), Some("+="));
        assert_eq!(operator_symbol("push"), None);
    }

    #[test]
    fn a_dead_holder_has_no_live_value() {
        assert!(live_value(&perm("own", false, Some(true))) && live_value(&perm("own", true, None)));
        assert!(!live_value(&perm("own", false, Some(false))) && !live_value(&perm("moved", false, None)));
        assert!(!Selection::DeadHolderRelease.is_dot());
    }

    #[test]
    fn a_break_target_merges_its_incoming_paths() {
        let (own, moved, lent) = (perm("own", false, None), perm("moved", false, None), perm("own", true, None));
        assert_eq!(merge_permissions(&[own.clone(), own.clone()]), Some(own.clone()));
        assert_eq!(merge_permissions(&[own.clone(), moved.clone()]).map(|p| p.init), Some("maybe"));
        assert_eq!(merge_permissions(&[moved.clone(), moved.clone()]).map(|p| p.init), Some("moved"));
        assert!(merge_permissions(&[own.clone(), lent]).is_some_and(|p| p.shared));
        // Partly moved on one path: the whole can't be used after the join.
        assert_eq!(merge_permissions(&[own.clone(), perm("partly", false, None)]).map(|p| p.init), Some("partly"));
        assert_eq!(merge_permissions(&[]), None);
    }

    #[test]
    fn a_closures_unique_capture_is_an_exclusive_loan() {
        let p = drawn("own", &[(1, "unique")], None, &[]).permission();
        assert!(p.mutable && !p.shared);
        let p = drawn("own", &[(1, "shared")], None, &[]).permission();
        assert!(p.shared && !p.mutable);
    }

    #[test]
    fn a_rows_transient_states_are_no_interval() {
        // A two-phase borrow: reserved (shared) then activated (mutable) on L18.
        let points = vec![(17, Some("own")), (18, Some("own")), (18, Some("shared")), (18, Some("mut")), (20, Some("mut"))];
        assert_eq!(without_row_transients(&points), vec![(17, Some("own")), (18, Some("own")), (18, Some("mut")), (20, Some("mut"))]);
        // A drop and a new value on one row: the drop stays.
        let points = vec![(36, Some("own")), (37, Some("own")), (37, Some("moved")), (37, Some("moved")), (37, Some("own")), (37, Some("own"))];
        assert_eq!(without_row_transients(&points), points);
    }

    #[test]
    fn a_field_inherits_its_structs_end_unless_moved_out() {
        let ends = BTreeSet::from([EffectKind::Drop, EffectKind::StorageDead]);
        assert_eq!(inherited_end(ends.clone(), Some(true)), ends);
        assert_eq!(inherited_end(ends.clone(), None), ends);
        // Moved out before the struct's drop: not dropped with it.
        assert_eq!(inherited_end(ends, Some(false)), BTreeSet::from([EffectKind::StorageDead]));
        // Nor moved with the struct.
        assert!(inherited_end(BTreeSet::from([EffectKind::Move]), Some(false)).is_empty());
    }

    #[test]
    fn a_terminal_boundary_needs_the_path_to_end() {
        let per_leg: BTreeMap<String, Vec<(usize, Option<&str>)>> = BTreeMap::from([
            ("15.0".to_owned(), vec![(7, Some("own")), (8, Some("own"))]),
            ("15.0/29.0".to_owned(), vec![(8, Some("own"))]),
            ("15.0/29.1".to_owned(), vec![(8, Some("own")), (9, Some("own"))]),
        ]);
        // The `?` leaves leg 15.0 at L8; its continuing arm goes on.
        assert!(!path_ends(&per_leg, "15.0", 8));
        assert!(path_ends(&per_leg, "15.0/29.0", 8));
    }

    #[test]
    fn an_exit_path_runs_on_the_only_arm_that_reaches_it() {
        let reached = [(0, BTreeSet::from([1, 2, 5])), (1, BTreeSet::from([3, 5]))];
        assert_eq!(only_reaching(&reached, &2), Some(0));
        assert_eq!(only_reaching(&reached, &5), None);
        assert_eq!(only_reaching(&reached, &9), None);
    }

    #[test]
    fn a_gap_between_equal_states_is_filled() {
        let mut points = vec![(1, Some("own")), (2, None), (3, None), (4, Some("own")), (5, None), (6, Some("moved")), (7, None), (8, Some("moved"))];
        fill_unobserved(&mut points, |s| *s == "own", &[]);
        assert_eq!(points, vec![(1, Some("own")), (2, Some("own")), (3, Some("own")), (4, Some("own")), (5, None), (6, Some("moved")), (7, None), (8, Some("moved"))]);
        // A row that never runs stays a gap.
        let mut points = vec![(1, Some("own")), (2, None), (3, Some("own"))];
        fill_unobserved(&mut points, |s| *s == "own", &[2]);
        assert_eq!(points[1], (2, None));
    }

    #[test]
    fn a_gap_inside_a_place_is_unobserved() {
        let value = |s: &char| *s != 'm';
        assert_eq!(unobserved(&[(1, Some('a')), (2, None), (4, Some('a'))], value), vec![(2, 4)]);
        // Before the first value, or after the value is gone: no gap.
        assert_eq!(unobserved(&[(1, None), (2, Some('a'))], value), vec![]);
        assert_eq!(unobserved(&[(1, Some('a')), (2, Some('m')), (3, None), (4, Some('a'))], value), vec![]);
    }

    #[test]
    fn the_live_leg_is_the_arm_that_runs_the_row_or_the_join() {
        let mut per_leg: BTreeMap<String, Vec<(usize, Option<char>)>> = BTreeMap::new();
        // The leg the branch left carries an arm's exit path (row 5), the
        // else arm runs rows 5..6, and the branch joins at row 7.
        per_leg.insert(String::new(), vec![(3, Some('o')), (5, Some('p')), (7, Some('j'))]);
        per_leg.insert("24.1".into(), vec![(5, Some('o')), (6, Some('o'))]);
        let live = live_rows(&per_leg, &[(7, String::new())]);
        assert_eq!(live[&3].state, Some('o'));
        // Row 5: the then arm's exit path ends there (on the parent leg),
        // the else arm goes on: the else arm is live.
        assert_eq!(live[&5], LiveRow { leg: "24.1".into(), state: Some('o') });
        assert_eq!(live[&6].leg, "24.1");
        // The join row: the leg the branch left, with the joined cell.
        assert_eq!(live[&7], LiveRow { leg: String::new(), state: Some('j') });
        // A row no leg observes keeps the previous row's.
        assert_eq!(live[&4].state, Some('o'));
    }

    #[test]
    fn an_arm_that_goes_on_is_live_over_one_that_ends() {
        let mut per_leg: BTreeMap<String, Vec<(usize, Option<char>)>> = BTreeMap::new();
        per_leg.insert(String::new(), vec![(2, Some('o')), (8, Some('j'))]);
        per_leg.insert("1.0".into(), vec![(3, Some('p')), (5, Some('p'))]);
        per_leg.insert("1.1".into(), vec![(5, Some('o')), (7, Some('o'))]);
        let live = live_rows(&per_leg, &[(8, String::new())]);
        assert_eq!(live[&5].leg, "1.1");
        // Row 6: no observation; the else arm spans it.
        assert_eq!(live[&6], LiveRow { leg: "1.1".into(), state: Some('o') });
    }

    #[test]
    fn a_sample_touches_both_ends_of_its_edge() {
        use rustc_middle::mir::{BasicBlock, Location};
        let (a, b) = (Location { block: BasicBlock::from_u32(1), statement_index: 3 }, Location { block: BasicBlock::from_u32(2), statement_index: 0 });
        assert_eq!(point_locations(SegmentPoint::Edge { from: a, to: b }), vec![a, b]);
        assert_eq!(point_locations(SegmentPoint::After(a)), vec![a]);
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
        // T3: `<return>` (emitted by `facts/body.rs`) and returned reborrows
        // map to `Arrow::Return`.
        let ret_angle = Fact::Move { path: "v".into(), to: "<return>".into(), in_macro: None };
        assert_eq!(arrow(&ret_angle, 14, || None, |_| None), Some(Arrow::Return { from: "v".into(), row: 14 }));
        let ret_copy = Fact::Copy { path: "src".into(), to: "<return>".into(), in_macro: None };
        assert_eq!(arrow(&ret_copy, 32, || None, |_| None), Some(Arrow::Return { from: "src".into(), row: 32 }));
        let ret_reborrow = Fact::Borrow { loan: 0, lender: "*s".into(), kind: "shared", holder: "<return>".into() };
        assert_eq!(arrow(&ret_reborrow, 13, || None, |_| None), Some(Arrow::Return { from: "*s".into(), row: 13 }));
    }
}
