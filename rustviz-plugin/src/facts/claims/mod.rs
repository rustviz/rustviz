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
}
impl Cut {
    pub fn at(self) -> Location {
        match self {
            Self::Before(l) | Self::At(l) | Self::AfterNormal(l) => l,
        }
    }
}
/// Edge observes arrival along that exact MIR edge. Span starts one observation
/// per start cut, ending at the first stop or path end. Union indexes its
/// children depth-first. Empty Union denotes an unresolved mark.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MarkWitness {
    Point(Cut),
    Edge(Location, Location),
    Span { from: Vec<Cut>, to: Vec<Cut> },
    Union(Vec<MarkWitness>),
}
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
        SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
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
    let at = match p {
        Before(l) | After(l) => l,
        Edge { .. } => return None,
    };
    // An effect has an input and an output. A control/terminal or
    // stand-alone point already names a particular side.
    let after = match model.sites.get(id).origin {
        SiteOrigin::Control { .. } | SiteOrigin::Point { .. } | SiteOrigin::Terminal { .. } => {
            matches!(p, After(_))
        }
        _ => out,
    };
    Some(if after { Cut::AfterNormal(at) } else { Cut::Before(at) })
}
/// Follow real paths from the source to the first entry of the destination
/// block. A join can have several incoming terminators from the same arm.
/// Never turn a draw-model adjacency into a fictitious single MIR step.
fn arrival(cfg: &Cfg, from: SegmentPoint, target: Location) -> Option<MarkWitness> {
    use SegmentPoint::*;
    let start = match from {
        Edge { from, to } if to == target || to.block == target.block => return Some(MarkWitness::Edge(from, to)),
        Edge { to, .. } => to,
        Before(l) | After(l) => l,
    };
    if start.block == target.block && start.statement_index < target.statement_index {
        return Some(MarkWitness::Edge(Location { statement_index: target.statement_index - 1, ..target }, target));
    }
    let mut seen = BTreeSet::new();
    let mut stack = vec![start.block];
    let mut edges = vec![];
    while let Some(bb) = stack.pop() {
        if !seen.insert(bb) {
            continue;
        }
        let block = &cfg.0.blocks[bb.index()];
        let at = Location { block: bb, statement_index: block.steps.len() - 1 };
        for (_, to) in cfg.successors(at) {
            if to.block == target.block {
                if !edges.contains(&MarkWitness::Edge(at, to)) {
                    edges.push(MarkWitness::Edge(at, to))
                }
            } else {
                stack.push(to.block)
            }
        }
    }
    match edges.len() {
        0 => None,
        1 => edges.pop(),
        _ => Some(MarkWitness::Union(edges)),
    }
}
fn locate(model: &BodyModel, mark: MarkRef) -> Option<MarkWitness> {
    use MarkRef::*;
    use SegmentPoint::*;
    Some(match mark {
        DotInput(s) | DotEffect(s) | DotOutput(s) => match point(model, s)? {
            Edge { from, to } => MarkWitness::Edge(from, to),
            Before(l) | After(l) => MarkWitness::Point(match mark {
                DotInput(_) => Cut::Before(l),
                DotOutput(_) => Cut::AfterNormal(l),
                _ => Cut::At(l),
            }),
        },
        Arrival { site, incoming } => {
            let edge = model.sites.edges.get(incoming.0 as usize)?;
            if edge.to != site {
                return None;
            }
            match point(model, site)? {
                Edge { from, to } => MarkWitness::Edge(from, to),
                Before(to) | After(to) => arrival(model.arrival_cfg.as_ref()?, point(model, edge.from)?, to)?,
            }
        }
        Stroke { from, to, .. } => {
            MarkWitness::Span { from: vec![boundary(model, from, true)?], to: vec![boundary(model, to, false)?] }
        }
        Arrow(id) => MarkWitness::Point(Cut::At(model.arrow_records.get(id.0 as usize)?.at?)),
        _ => return None,
    })
}
/// Marks never fall back to the row, name, or nearest event.
pub fn witness(model: &BodyModel, mark: MarkRef) -> (BodyId, MarkWitness) {
    (model.body_id.clone(), locate(model, mark).unwrap_or(MarkWitness::Union(vec![])))
}
pub fn domain(facts: &BodyFacts, model: &BodyModel, mark: MarkRef, view: View, window: Window) -> Domain {
    let (body, mut witness) = witness(model, mark);
    if body != BodyId::new(facts.def_id, facts.func.clone())
        || (window == Window::Throughout) != matches!(mark, MarkRef::Stroke { .. })
    {
        witness = MarkWitness::Union(vec![])
    }
    Domain { body, mark, view, window, witness }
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
    Unwind,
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
#[derive(Clone, Debug, Default)]
pub struct Support {
    pub atoms: Vec<Atom>,
    pub yes: BitSet,
    pub maybe: BitSet,
    pub no: BitSet,
    pub unknown: BitSet,
    /// Observations on which the product or labeling budget ran out.
    pub cutoffs: usize,
    // Preserve the graph for feasibility of intersections in refine.
    origin: Option<(Cfg, Domain)>,
}
/// Maximum distinct product nodes and label states per observation.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub nodes: usize,
    pub labels: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self { nodes: 20000, labels: 20000 }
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
/// A verdict
/// sticks, including before the selected visit. at_end must be invariant
/// along an undecided cycle (e.g. a pending eventual use defaults false).
pub trait Monitor {
    type S: Eq + std::hash::Hash + Clone;
    fn init(&self) -> Self::S;
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S>;
    fn at_end(&self, s: &Self::S) -> bool;
}

/// One claim within a body, assigned in deterministic production order.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ClaimId(pub BodyId, pub u32);
/// A reaching definition including the optional successful return edge.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct DefKey(pub BodyId, pub super::draw_model::sites::DefinitionId, pub Option<Location>);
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
/// Missing providers give no evidence. Empty referents means unresolved.
pub struct ClaimProviders {
    pub transfer_support: fn(&BodyFacts, &BodyModel, TransferId, MarkRef, View) -> Support,
    pub transfer_provenance: fn(&BodyFacts, &BodyModel, TransferId) -> (Subject, Subject, Vec<Evidence>),
    pub binding_visible: fn(&BodyFacts, BodyId, Local, MarkRef, View) -> Support,
    pub slot_referents: fn(&BodyFacts, &BodyModel, PlaceId, MarkRef, View) -> Vec<(PlaceId, Support)>,
}
impl Default for ClaimProviders {
    fn default() -> Self {
        Self {
            transfer_support: |_, _, _, _, _| Support::unresolved(),
            transfer_provenance: |_, _, _| (Subject::Unknown, Subject::Unknown, vec![]),
            binding_visible: |_, _, _, _, _| Support::unresolved(),
            slot_referents: |_, _, _, _, _| vec![],
        }
    }
}
