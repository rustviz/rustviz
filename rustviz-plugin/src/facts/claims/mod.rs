//! Owned, body-local truth behind a clause. Marks locate observations,
//! predicates partition them and only Stated describes existing wording.
//! Ids are local to this compilation. No dependency on layout or text.
#![allow(dead_code)] // Consumers land in R-core-b and the family rounds.

/// Ordered draw-model branch/arm pairs. Wording only, never a guard.
pub use super::draw_model::Leg;
pub use super::draw_model::{
    sites::{EdgeId, SiteId},
    BodyId,
};
use super::{
    draw_model::{sites::SiteOrigin, BodyModel},
    BodyFacts, EndProjection, LoanInfo, PlaceId, SegmentPoint,
};
use rustc_borrowck::consumers::BorrowIndex;
use rustc_middle::mir::{BasicBlock, Local, Location};
use std::collections::BTreeSet;
mod cfg;
mod solver;
mod support;
pub(super) use cfg::freeze;
pub use cfg::Cfg;
#[allow(unused_imports)]
pub use solver::solve;
#[cfg(test)]
mod tests;

/// Existing compiler loan inventory, indexed by borrowck loan number.
pub type LoanTable = Vec<LoanInfo>;
/// Index into BodyModel::arrow_records (producer occurrence).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArrowId(pub u32);
/// Body-local drawing lane. Never a decision or feasibility condition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaneId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkRef {
    DotInput(SiteId),
    DotEffect(SiteId),
    DotOutput(SiteId),
    Arrival { site: SiteId, incoming: EdgeId },
    Departure { site: SiteId, outgoing: EdgeId },
    Stroke { lane: LaneId, from: SiteId, to: SiteId },
    Arrow(ArrowId),
    JoinSummary(SiteId),
}
/// Borrowck MIR numbering. AfterNormal excludes diverging and unwinding exits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cut {
    Before(Location),
    At(Location),
    AfterNormal(Location),
    /// Before the second location, only when reached from the first.
    /// The monitor sees Before with the corresponding incoming edge.
    OnEdge(Location, Location),
}
impl Cut {
    pub fn at(self) -> Location {
        match self {
            Self::Before(l) | Self::At(l) | Self::AfterNormal(l) | Self::OnEdge(_, l) => l,
        }
    }
    fn incoming(self) -> Option<Location> {
        if let Self::OnEdge(l, _) = self {
            Some(l)
        } else {
            None
        }
    }
    fn notification(self) -> Self {
        match self {
            Self::OnEdge(_, l) => Self::Before(l),
            c => c,
        }
    }
}
/// Edge observes arrival along that exact MIR edge. Span starts one observation
/// per start cut, ending at the first stop or path end. A return to
/// the source first disqualifies that traversal. Union indexes its
/// children depth-first. Empty Union denotes an unresolved mark.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MarkWitness {
    Point(Cut),
    Edge(Location, Location),
    Span {
        from: Vec<Cut>,
        to: Vec<Cut>,
    },
    /// Same as a Span, excluding routes that reach a different
    /// lane boundary before the requested destination.
    LaneSpan {
        from: Cut,
        to: Cut,
        avoid: Vec<Cut>,
    },
    Union(Vec<MarkWitness>),
    /// First arrival at a cut after a source with no intervening effect
    /// on the place. Needed when paths merge before the target.
    Route {
        from: SegmentPoint,
        avoid: BTreeSet<Location>,
        at: Cut,
    },
}
/// Runtime claims concern modeled, normally completing control flow.
/// Calls follow their MIR return edge even if the callee might spin.
/// A loop with a reachable exit eventually exits. Infinite traces supply
/// neither evidence nor uncertainty. No path continues past a call without
/// a return edge or a loop without an exit. This is not an arithmetic
/// termination proof. Borrowck retains its own pending-cycle semantics.
///
/// Runtime follows real non-cleanup successors. Borrowck adds imaginary
/// edges and MIR unwind successors into cleanup, including paths ending
/// in Unreachable. Only Runtime excludes dead bookkeeping. Unwind (cleanup) and DropElab
/// (post-elaboration normal drops) are reserved, unavailable until fam-4.
#[repr(usize)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    Runtime,
    Borrowck,
    Unwind,
    DropElab,
}
/// Throughout for strokes (out to in), At for dots, arrivals and arrows.
/// Departures and join summaries are unresolved in this round.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Window {
    At,
    Throughout,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Domain {
    pub body: BodyId,
    pub mark: MarkRef,
    pub view: View,
    pub window: Window,
    pub witness: MarkWitness,
}

/// A derived site copies a value, not a location.
fn point(model: &BodyModel, id: SiteId) -> Option<SegmentPoint> {
    match model.sites.sites.get(id.0 as usize)?.origin {
        SiteOrigin::Mir { point, .. } | SiteOrigin::Terminal { point, .. } | SiteOrigin::Point { point, .. } => {
            Some(point)
        }
        SiteOrigin::Control { point, .. } => point,
        SiteOrigin::Effect { effect, .. }
        | SiteOrigin::Structural {
            effect: Some(effect), ..
        } => {
            let o = &model.effect_ids.get(effect.0 as usize)?.0.occurrence;
            if o.exit.is_some() {
                return None;
            }
            Some(match o.successor {
                Some(to) => SegmentPoint::Edge { from: o.at, to },
                None => SegmentPoint::Before(o.at),
            })
        }
        _ => None,
    }
}
fn boundary(model: &BodyModel, id: SiteId, out: bool) -> Option<Cut> {
    use SegmentPoint::*;
    let p = point(model, id)?;
    let effect = matches!(
        model.sites.get(id).origin,
        SiteOrigin::Effect { .. } | SiteOrigin::Structural { .. }
    );
    Some(match p {
        After(l) => Cut::AfterNormal(l),
        Before(l) if effect && out => Cut::AfterNormal(l),
        Before(l) => Cut::Before(l),
        Edge { from, .. } if effect && !out => Cut::Before(from),
        Edge { from, to } => Cut::OnEdge(from, to),
    })
}
/// Follow the source until the next effect on this place or the target.
/// Propagate both possibilities, including paths bypassing the source.
/// An incoming edge shared after a merge needs the extra path condition.
fn arrival(model: &BodyModel, cfg: &Cfg, source: SiteId, target: Cut) -> Option<MarkWitness> {
    use SegmentPoint::*;
    let start = point(model, source)?;
    let dst = target.at();
    let src = match start {
        Before(l) | After(l) => l,
        Edge { to, .. } => to,
    };
    if !cfg.0.valid(src) || !cfg.0.valid(dst) {
        return None;
    }
    if src == dst && !matches!(start, After(_)) && target.incoming().is_none() {
        return Some(match start {
            Edge { from, to } => MarkWitness::Edge(from, to),
            _ => MarkWitness::Point(target),
        });
    }
    let stops: BTreeSet<_> = model
        .sites
        .of_place(model.sites.get(source).place)
        .filter_map(|s| {
            if let SiteOrigin::Effect { effect, .. } = s.origin {
                let at = model.effect_ids[effect.0 as usize].0.occurrence.at;
                if at != src && at != dst {
                    return Some(at);
                }
            }
            None
        })
        .collect();
    let mut todo = vec![(rustc_middle::mir::START_BLOCK.start_location(), false)];
    let mut seen = BTreeSet::new();
    let mut reaches = [BTreeSet::new(), BTreeSet::new()];
    while let Some((at, on)) = todo.pop() {
        if !seen.insert((at, on)) {
            continue;
        }
        for (value, to) in cfg.successors(at) {
            let selected = match start {
                Edge { from, to: next } => at == from && to == next,
                Before(l) => at == l,
                After(l) => at == l && value.normal(),
            };
            let live = selected || on && at != dst && !stops.contains(&at);
            if to == dst && target.incoming().is_none_or(|l| l == at) {
                reaches[live as usize].insert(at);
            }
            todo.push((to, live));
        }
    }
    if reaches[1].is_empty() {
        return None;
    }
    if !reaches[0].is_disjoint(&reaches[1]) || !matches!(target, Cut::Before(_)) {
        return Some(MarkWitness::Route {
            from: start,
            avoid: stops,
            at: target,
        });
    }
    let mut edges: Vec<_> = reaches[1].iter().map(|&a| MarkWitness::Edge(a, dst)).collect();
    if edges.len() == 1 {
        edges.pop()
    } else {
        Some(MarkWitness::Union(edges))
    }
}
fn locate(model: &BodyModel, mark: MarkRef, view: View) -> Option<MarkWitness> {
    use super::draw_model::EffectKind;
    use super::draw_model::{sites::FlowRole, Arrow as DrawArrow, EffectSlot};
    use MarkRef::*;
    use SegmentPoint::*;
    Some(match mark {
        DotInput(s) | DotEffect(s) | DotOutput(s) => match point(model, s)? {
            Edge { from, to } => match (&model.sites.get(s).origin, mark) {
                (SiteOrigin::Effect { .. } | SiteOrigin::Structural { .. }, DotInput(_)) => {
                    MarkWitness::Point(Cut::Before(from))
                }
                (
                    SiteOrigin::Effect { effect, .. }
                    | SiteOrigin::Structural {
                        effect: Some(effect), ..
                    },
                    DotEffect(_),
                ) if matches!(
                    model.effect_ids[effect.0 as usize].0.role,
                    EffectKind::BorrowEnd | EffectKind::HoldEnd
                ) =>
                {
                    MarkWitness::Edge(from, to)
                }
                (SiteOrigin::Effect { .. } | SiteOrigin::Structural { .. }, DotEffect(_)) => {
                    MarkWitness::Point(Cut::At(from))
                }
                _ => MarkWitness::Edge(from, to),
            },
            After(l) => MarkWitness::Point(Cut::AfterNormal(l)),
            Before(l) => MarkWitness::Point(match mark {
                DotInput(_) => Cut::Before(l),
                DotOutput(_) => Cut::AfterNormal(l),
                _ => Cut::At(l),
            }),
        },
        Arrival { site, incoming } => {
            let e = model.sites.edges.get(incoming.0 as usize)?;
            if e.to != site || e.role == FlowRole::Derived {
                return None;
            }
            let target = boundary(model, site, false)?;
            if e.role == FlowRole::Within {
                if matches!(model.sites.get(site).origin, SiteOrigin::Effect { .. }) {
                    // The effect owns the occurrence. An input move happens
                    // at the call, a release can belong to just one exit.
                    locate(model, DotEffect(site), view)?
                } else if let Cut::OnEdge(a, b) = target {
                    MarkWitness::Edge(a, b)
                } else {
                    MarkWitness::Point(target)
                }
            } else {
                arrival(model, model.arrival_cfgs[view as usize].as_ref()?, e.from, target)?
            }
        }
        Stroke { lane, from, to } => {
            let start = boundary(model, from, true)?;
            let stop = boundary(model, to, false)?;
            // Only use endpoints of other runs on this lane. Through
            // sites are observations coalesced into the requested run.
            let mut avoid = vec![];
            let l = model
                .places
                .values()
                .flat_map(|p| p.plan.lanes.values())
                .nth(lane.0 as usize)
                .filter(|l| {
                    l.spans
                        .iter()
                        .any(|s| s.sites.from == Some(from) && s.sites.to == Some(to))
                })?;
            for site in l.spans.iter().flat_map(|s| [s.sites.from, s.sites.to]).flatten() {
                if site != from && site != to {
                    if let Some(c) = boundary(model, site, false) {
                        if c != start && c != stop && !avoid.contains(&c) {
                            avoid.push(c)
                        }
                    }
                }
            }
            if avoid.is_empty() {
                MarkWitness::Span {
                    from: vec![start],
                    to: vec![stop],
                }
            } else {
                MarkWitness::LaneSpan {
                    from: start,
                    to: stop,
                    avoid,
                }
            }
        }
        Arrow(id) => {
            let r = model.arrow_records.get(id.0 as usize)?;
            let result = matches!(r.arrow, DrawArrow::Release { .. })
                || r.from_call.is_some()
                || r.call_result.is_some()
                || r.effect.as_ref().is_some_and(|e| matches!(e.slot, EffectSlot::Result));
            match r.edge {
                Some(e) if result => MarkWitness::Edge(e.from, e.to),
                _ => MarkWitness::Point(Cut::At(r.at?)),
            }
        }
        _ => return None,
    })
}
/// The view-free convenience API uses Runtime. Use domain for checker paths.
pub fn witness(model: &BodyModel, mark: MarkRef) -> (BodyId, MarkWitness) {
    (
        model.body_id.clone(),
        locate(model, mark, View::Runtime).unwrap_or(MarkWitness::Union(vec![])),
    )
}
pub fn domain(_facts: &BodyFacts, model: &BodyModel, mark: MarkRef, view: View, window: Window) -> Domain {
    let witness = locate(model, mark, view).unwrap_or(MarkWitness::Union(vec![]));
    Domain {
        body: model.body_id.clone(),
        mark,
        view,
        window,
        witness,
    }
}

/// Natural loop identified by its dominating header.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LoopId(pub BasicBlock);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Epoch {
    Outside,
    In(LoopId, Visit),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Visit {
    Prev,
    Current,
    Next,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BranchValue {
    Case(u128),
    Otherwise,
    Real,
    Imaginary,
    Normal,
    /// Cancellation successor of a coroutine suspension or async drop.
    CoroutineDrop,
    /// Distinct successful targets of multi-exit inline assembly.
    Asm(u32),
    Unwind,
}
impl BranchValue {
    fn normal(self) -> bool {
        !matches!(self, Self::Unwind | Self::Imaginary | Self::CoroutineDrop)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Guard {
    Edge {
        epoch: Epoch,
        at: Location,
        value: BranchValue,
    },
    /// This test was bypassed, for example by a nonterminating loop.
    /// Does not contradict either outcome for naming purposes.
    Skipped {
        epoch: Epoch,
        at: Location,
    },
    EnteredInitial(LoopId),
    EnteredBackedge(LoopId),
    LatchAgain {
        at: Location,
        value: BranchValue,
        lp: LoopId,
        visit: Visit,
    },
    LatchExit {
        lp: LoopId,
        visit: Visit,
        at: Location,
        value: BranchValue,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atom {
    pub obs: u32,
    pub guards: Vec<Guard>,
}
/// Sparse set of indices into Support::atoms.
pub type BitSet = BTreeSet<usize>;
#[derive(Clone, Debug)]
pub struct Support {
    pub atoms: Vec<Atom>,
    pub yes: BitSet,
    pub maybe: BitSet,
    pub no: BitSet,
    pub unknown: BitSet,
    /// Observations on which the product or labeling budget ran out.
    pub cutoffs: usize,
    /// Invalid and irreducible replay attempts, separate from resource limits.
    pub invalid: usize,
    pub irreducible: usize,
    /// Actual work, summed over observations.
    pub nodes: usize,
    pub labels: usize,
    budget: Budget,
    // Preserve the graph for feasibility of intersections in refine.
    origin: Option<(Cfg, Domain)>,
}
/// Maximum interned nodes and total queued suffixes per observation.
/// Includes root labels and duplicate enqueue attempts. On label
/// overflow the entire observation is unknown, without a partial split.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub nodes: usize,
    pub labels: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            nodes: 20000,
            labels: 20000,
        }
    }
}

/// Relative to the selected observation. A Before or AfterNormal start
/// gets an Inside notification even in an otherwise empty interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Phase {
    Before,
    Inside,
    After,
}
pub enum Step<S> {
    Yes,
    No,
    Continue(S),
}
/// Only At executes a MIR instruction. Before and AfterNormal are extra
/// notifications at the selected boundary. For AfterNormal, via is the
/// successful outgoing edge, otherwise it is the incoming edge. A point
/// has one Inside step. A span also includes the effects up to (excluding
/// Before, including At or successful AfterNormal) its first stop.
/// OnEdge(a,b) is Before(b) with via=Some((a, branch)). At Return,
/// AfterNormal carries the synthetic successful exit (at, Normal).
/// A non-normal exit at an AfterNormal stop closes the interval without
/// notifying success. Stops win ties with avoid points and re-entry.
///
/// Monitor obligations:
/// * Interpret via.0 at AfterNormal as the source of the outgoing edge
///   (the current location), at Before/At as the predecessor if retained.
/// * Gate verdicts on phase. A Yes/No in Before sticks to every later
///   selection. Neither verdict can establish that a span qualifies.
/// * Keep at_end invariant around every pending selected cycle. Debug
///   builds assert this. Borrowck uses it as the cycle verdict.
/// * Request incoming edges via needs_via on the post-step state, before
///   the successor is interned, including for pending call destinations.
pub trait Monitor {
    type S: Eq + std::hash::Hash + Clone;
    fn init(&self) -> Self::S;
    /// Opt out on ordinary steps. The selected location always retains
    /// its incoming edge through both Before and At callbacks. Span stops
    /// and competing boundaries also force incoming via, even on opt-out.
    fn needs_via(&self, _: &Self::S) -> bool {
        true
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S>;
    fn at_end(&self, s: &Self::S) -> bool;
}

/// One claim within a body, assigned in deterministic production order.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ClaimId(pub BodyId, pub u32);
/// A reaching definition including the optional successful return edge.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct DefKey(
    pub BodyId,
    pub super::draw_model::sites::DefinitionId,
    pub Option<Location>,
);
/// An issue outside loops or in a particular visit relative to this mark.
pub type LoopIssue = Epoch;
/// Borrowck identity scoped to a body and dynamic issue epoch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanKey(pub BodyId, pub BorrowIndex, pub LoopIssue);
/// Body-local transfer inventory index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransferId(pub usize);
/// Ordered MIR projections. Index operands carry their reaching definitions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentPath(pub Vec<(EndProjection, Option<DefKey>)>);
/// Typed participant. Unknown cannot license a named clause.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Subject {
    Place(PlaceId),
    Value(DefKey, ComponentPath),
    Slot(PlaceId, DefKey),
    Binding(Local),
    Loan(LoanKey),
    Caller,
    Unknown,
}
/// Premise and the observations it proves, indexed in the claim's support.
#[derive(Clone, Debug)]
pub struct Evidence {
    pub view: View,
    pub at: MarkWitness,
    pub subject: Subject,
    pub loan: Option<LoanKey>,
    pub transfer: Option<TransferId>,
    pub atoms: BitSet,
}
/// Deterministic family precedence for producers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FamilyRank {
    Borrow,
    Transfer,
    State,
    Drop,
    Staging,
}
/// Stable family-local wording key, independent of the rendered text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct TemplateId(pub FamilyRank, pub &'static str);
/// Quantifier of the actual wording.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Force {
    Universal,
    Existential,
    Conditional,
}
/// Leg is the draw model's ordered branch/arm chain. Only asserted
/// legs may be unioned by merge_paths. Support remains per proposition.
#[derive(Clone, Debug)]
pub struct Stated {
    pub force: Force,
    pub asserted: Vec<Leg>,
}
/// R-core-b's result for one emitted clause, retaining every contributing id.
pub struct PhrasedClause {
    pub text: String,
    pub claims: Vec<ClaimId>,
    pub stated: Stated,
}
pub struct Claim {
    pub id: ClaimId,
    pub subject: Subject,
    pub pred: Predicate,
    pub mark: MarkRef,
    pub view: View,
    pub window: Window,
    pub support: Support,
    pub evidence: Vec<Evidence>,
    pub template: TemplateId,
    pub stated: Option<Stated>,
}
pub mod fam1 {
    pub enum P {
        LastUse,
        UsedAgain,
    }
}
pub mod fam2 {
    pub enum P {
        Moved(super::TransferId),
        AssignedBy(super::DefKey),
    }
}
pub mod fam3 {
    pub enum P {
        Owns,
        Restricted,
        Permitted,
    }
}
pub mod fam4 {
    pub enum P {
        ScopeEnd,
    }
}
pub mod fam5 {
    pub enum P {
        Init { staged: bool },
        Visible,
        Initialized,
    }
}
pub enum Predicate {
    Borrow(fam1::P),
    Transfer(fam2::P),
    State(fam3::P),
    Drop(fam4::P),
    Staging(fam5::P),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredKind {
    EventAtMark,
    State,
    Restriction,
    Permission,
}
impl Predicate {
    pub fn kind(&self) -> PredKind {
        match self {
            Self::State(fam3::P::Restricted) => PredKind::Restriction,
            Self::State(fam3::P::Permitted) => PredKind::Permission,
            Self::Borrow(fam1::P::LastUse)
            | Self::Transfer(fam2::P::Moved(_))
            | Self::Drop(_)
            | Self::Staging(fam5::P::Init { .. }) => PredKind::EventAtMark,
            _ => PredKind::State,
        }
    }
}
/// Missing providers give no evidence. An empty slot_referents result
/// means unresolved, never a proof that the slot has no referent. There
/// is no PlaceId for an unknown target. Do not invent a self-reference.
pub struct ClaimProviders {
    pub transfer_support: fn(&BodyFacts, &BodyModel, TransferId, MarkRef, View) -> Support,
    pub transfer_provenance: fn(&BodyFacts, &BodyModel, TransferId) -> (Subject, Subject, Vec<Evidence>),
    /// The model supplies the body id and the number of incoming observations.
    pub binding_visible: fn(&BodyFacts, &BodyModel, Local, MarkRef, View) -> Support,
    pub slot_referents: fn(&BodyFacts, &BodyModel, PlaceId, MarkRef, View) -> Vec<(PlaceId, Support)>,
}
impl Default for ClaimProviders {
    fn default() -> Self {
        Self {
            transfer_support: |f, m, _, mark, v| Support::missing(&domain(f, m, mark, v, Window::At)),
            transfer_provenance: |_, _, _| (Subject::Unknown, Subject::Unknown, vec![]),
            binding_visible: |f, m, _, mark, v| Support::missing(&domain(f, m, mark, v, Window::At)),
            slot_referents: |_, _, _, _, _| vec![],
        }
    }
}
