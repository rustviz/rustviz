//! Stated claims. Producers register typed requests, never answers. Resolve
//! homes and run monitors only for clauses which survive the final layout.
use super::super::draw_model::{self, ModelBoundary};
use super::super::effects;
use super::*;
use access::{Accesses, Used};
use rustc_middle::mir;
use serde_json::{json, Value};
pub(crate) use solver::Meter;
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Template {
    Loan(usize, fam1::P),
    LastUse,
    SomeLastUse,
    OneLastUse,
    Moved(TransferId),
    Flow(usize),
    Unusable,
    Owns,
    ScopeEnd,
    Init(Option<Location>),
}
use Template::*;
impl Template {
    pub(crate) fn frozen(self, registry: &Registry) -> (TemplateId, Predicate, Window) {
        use FamilyRank::*;
        let (rank, name, pred, window) = match self {
            Loan(_, pred) => (Borrow, match pred {
                fam1::P::InUse => "borrow.in_use",
                fam1::P::OtherPath => "borrow.other_path",
                fam1::P::AlreadyOver => "borrow.already_over",
                fam1::P::ChainOrigin => "borrow.chain_origin",
                fam1::P::Received => "borrow.received",
                fam1::P::End => "borrow.end",
                fam1::P::Held => "borrow.held",
                fam1::P::Stops => "borrow.stops",
                fam1::P::Continues => "borrow.continues",
                fam1::P::Origin => "borrow.origin",
                fam1::P::LastHolderUse => "borrow.last_holder",
                _ => unreachable!(),
            }, Predicate::Borrow(pred), match pred {
                fam1::P::InUse | fam1::P::OtherPath => Window::Throughout,
                _ => Window::At,
            }),
            LastUse | SomeLastUse | OneLastUse => (
                Borrow,
                match self {
                    SomeLastUse => "last_use.some",
                    OneLastUse => "last_use.one",
                    _ => "last_use.path",
                },
                Predicate::Borrow(fam1::P::LastUse),
                Window::At,
            ),
            Unusable => (Transfer, "moved.unusable", Predicate::Transfer(fam2::P::UnusableAfterCall), Window::At),
            Moved(t) => (Transfer, "moved", Predicate::Transfer(fam2::P::SourceMove(t)), Window::At),
            Flow(index) => {
                let p = registry.flows.borrow()[index].clone();
                (Transfer, p.name(), Predicate::Transfer(p), Window::At)
            }
            Owns => (State, "owns", Predicate::State(fam3::P::Owns), Window::Throughout),
            ScopeEnd => (Drop, "scope_end", Predicate::Drop(fam4::P::ScopeEnd), Window::At),
            Init(_) => (Staging, "init.staged", Predicate::Staging(fam5::P::Init { staged: true }), Window::Throughout),
        };
        (TemplateId(rank, name), pred, window)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceUse {
    Direct(usize),
    Caller(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub template: Template,
    /// The loan the direct producer is explaining, or the caller
    /// sentence that subsumed it after merging the dot's arms.
    pub source_use: Option<SourceUse>,
    pub local: Local,
    pub marks: Vec<MarkRef>,
    pub segment: Option<(SiteId, SiteId, Leg)>,
    pub leg: Leg,
    pub slot: String,
    pub qualifier: Option<String>,
}
// These observations use the independent checker directly. Keep a
// separate index so they neither renumber solver requests nor spend
// their budget. Resolve strokes after the runtime graph is frozen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    Declaration,
    Argument,
    Install(Location, Vec<usize>),
    Format(Location),
    Consume(Location),
    Fork(draw_model::BranchId, Vec<usize>),
    Drop(Location, Vec<usize>),
    Scope(Location, Vec<usize>),
    Join(Location, Vec<usize>),
    Bracket(MarkRef),
    Last(Location, Option<Location>),
    Holds {
        mark: Option<MarkRef>,
        segment: Option<(SiteId, SiteId, Leg)>,
        fields: Vec<usize>,
        lent: Option<Location>,
    },
}

// A folded dot can need a site from another column. A Registry is
// local to one immutable body model. Index its fallback sites in arena
// order, preserving the first match (including structural sites and
// duplicate ids). End effects match by full EffectId, starts by loan.
#[derive(Default)]
struct LoanSites {
    ends: BTreeMap<effects::EffectId, SiteId>,
    starts: BTreeMap<usize, SiteId>,
}

impl LoanSites {
    fn index(model: &BodyModel) -> Self {
        let mut sites = Self::default();
        for site in &model.sites.sites {
            let Some(e) = effect(model, site.id) else { continue };
            sites.ends.entry(e.clone()).or_insert(site.id);
            if let (effects::EffectKind::Borrow, effects::EffectSlot::Loan(id)) = (&e.role, &e.slot) {
                sites.starts.entry(id.loan).or_insert(site.id);
            }
        }
        sites
    }
}

pub(crate) struct Registry {
    loan_sites: std::cell::OnceCell<LoanSites>,
    access: Accesses,
    args: usize,
    pub(super) transfers: std::rc::Rc<fam2::Operands>,
    pub(super) flows: RefCell<Vec<fam2::P>>,
    requests: RefCell<Vec<Request>>,
    bindings: RefCell<Vec<(Binding, Local, String)>>,
}
impl Registry {
    pub(crate) fn new<'tcx>(transfers: std::rc::Rc<fam2::Operands>, body: &mir::Body<'tcx>) -> Option<Self> {
        Some(Self {
            loan_sites: Default::default(),
            transfers,
            flows: Default::default(),
            access: access::accesses(body),
            args: body.arg_count,
            requests: Default::default(),
            bindings: Default::default(),
        })
    }
    pub(crate) fn is_call(&self, arrow: &draw_model::ArrowRecord) -> bool {
        arrow.at.is_some_and(|at| self.access[&at].call)
    }
    pub(crate) fn record(&self, model: &BodyModel, q: Request) -> String {
        let mut requests = self.requests.borrow_mut();
        let id = ClaimId(model.body_id.clone(), requests.len() as u32);
        requests.push(q);
        format!("@{}:{}", id.0.def_index(), id.1)
    }
    pub(crate) fn requested(&self) -> bool {
        !self.requests.borrow().is_empty() || !self.bindings.borrow().is_empty()
    }
    pub(crate) fn binding(&self, model: &BodyModel, kind: Binding, local: Local, slot: &str) -> String {
        let mut requests = self.bindings.borrow_mut();
        let i = requests.len();
        requests.push((kind, local, slot.to_owned()));
        format!("@binding:{}:{i}", model.body_id.def_index())
    }
    pub(crate) fn binding_request(&self, id: usize) -> (Binding, Local, String) {
        self.bindings.borrow()[id].clone()
    }
    pub(crate) fn get(&self, id: u32) -> Request {
        self.requests.borrow()[id as usize].clone()
    }
    // EndHolder is per release route. The boundary may be folded with
    // an earlier use (e.g. a pattern length test before its bindings).
    // Resolve the holder's actual final MIR read on this route, never
    // the first effect at the displayed dot or a nearby source row.
    pub(crate) fn last_use(
        &self,
        m: &BodyModel,
        local: Local,
        end: &draw_model::EndOccurrence,
        template: Template,
        slot: &str,
        qualifier: Option<String>,
        source: SourceUse,
    ) -> String {
        let mut marks = Vec::new();
        let mut complete = true;
        for h in end.holders.iter().filter(|h| h.place.id().local == local) {
            let place = h.place.id();
            let Some(at) = h.last_at else {
                complete = false;
                break;
            };
            let found = m.sites.sites.iter().find(|s| {
                matches!(s.origin, SiteOrigin::Mir { point: SegmentPoint::Before(l), .. } if l == at)
                    && m.sites.places[s.place.0 as usize].typed.contains(&place)
            });
            let Some(site) = found else {
                complete = false;
                break;
            };
            let mark = MarkRef::DotEffect(site.id);
            if !marks.contains(&mark) {
                marks.push(mark)
            }
        }
        if !complete {
            marks.clear()
        }
        self.record(
            m,
            Request {
                template,
                local,
                marks,
                source_use: Some(source),
                segment: None,
                leg: end.leg.clone(),
                slot: slot.into(),
                qualifier,
            },
        )
    }
    pub(crate) fn loan(&self, m: &BodyModel, b: &ModelBoundary, end: Option<&draw_model::EndOccurrence>,
        k: usize, predicate: fam1::P, local: Local, slot: &str) -> String {
        let matches_effect = |id| {
            let Some(e) = effect(m,id) else { return false };
            match end {
                Some(end) => end.effect.is_some_and(|ix| m.effect_ids.get(ix.0 as usize).is_some_and(|x| &x.0 == e)),
                None => e.role == effects::EffectKind::Borrow
                    && matches!(&e.slot, effects::EffectSlot::Loan(id) if id.loan == k),
            }
        };
        let mut marks: Vec<_> = b.sites.iter().copied().filter(|&id| matches_effect(id)).map(MarkRef::DotEffect).collect();
        // A folded dot may be on another column. The exact end effect
        // (or borrow slot) survives in the body even then.
        if marks.is_empty() {
            let sites = self.loan_sites.get_or_init(|| LoanSites::index(m));
            let first = match end {
                Some(end) => end.effect.and_then(|ix| m.effect_ids.get(ix.0 as usize))
                    .and_then(|(e, _)| sites.ends.get(e)),
                None => sites.starts.get(&k),
            };
            if let Some(&id) = first {
                marks.push(MarkRef::DotEffect(id));
            }
        }
        self.record(m, Request {
            template: Loan(k, predicate), local, marks, source_use: None, segment: None,
            leg: end.map_or_else(|| b.leg.clone(), |e| e.leg.clone()), slot: slot.into(),
            qualifier: Some(String::new()),
        })
    }
    pub(crate) fn already_over(&self, m: &BodyModel, b: &ModelBoundary, k: usize,
        local: Local, write: Location, slot: &str) -> String {
        let site = m.sites.sites.iter().find(|s|
            matches!(s.origin, SiteOrigin::Mir { point: SegmentPoint::Before(at), .. } if at == write));
        self.record(m, Request {
            template: Loan(k, fam1::P::AlreadyOver), local, source_use: None, segment: None,
            marks: site.map(|s| MarkRef::DotEffect(s.id)).into_iter().collect(),
            leg: b.leg.clone(), slot: slot.into(), qualifier: Some(String::new()),
        })
    }
    // Release notes can be drawn away from their original column.
    // Keep the exact contributing effect, even on a different lane.
    pub(crate) fn note(&self, m: &BodyModel, end: &draw_model::EndOccurrence,
        pred: fam1::P, local: Local, slot: &str, qualifier: Option<String>) -> String {
        let mark = end.effect.and_then(|ix| m.sites.sites.iter().find(|s|
            matches!(s.origin,SiteOrigin::Effect{effect,..} if effect == ix)
        )).map(|s| MarkRef::DotEffect(s.id));
        self.record(m, Request {template:Loan(end.loan,pred),local,marks:mark.into_iter().collect(),
            source_use:None,segment:None,leg:end.leg.clone(),slot:slot.into(),qualifier})
    }
    pub(crate) fn dot(
        &self,
        m: &BodyModel,
        b: &ModelBoundary,
        local: Local,
        template: Template,
        slot: &str,
        leg: &Leg,
        qualifier: Option<String>,
    ) -> String {
        let mut marks = vec![];
        for &s in &b.sites {
            let mark = MarkRef::DotEffect(s);
            let w = witness(m, mark).1;
            let chosen = match (&w, template) {
                (MarkWitness::Point(c), ScopeEnd) => {
                    self.access.get(&c.at()).is_some_and(|a| a.storage_dead == Some(local) || a.returns)
                        || effect(m, s).is_some_and(|e| e.role == effects::EffectKind::ScopeEnd)
                }
                _ => false,
            };
            if chosen && !marks.iter().any(|&p| witness(m, p).1 == w) {
                marks.push(mark);
            }
        }
        self.record(
            m,
            Request {
                template,
                local,
                marks,
                source_use: None,
                segment: None,
                leg: leg.clone(),
                slot: slot.into(),
                qualifier,
            },
        )
    }
}

// The value is present from ABI entry or a whole-local assignment until
// a move, drop, storage change or replacement. A call destination commits
// only on successful return. A staged event asks about completion of
// this particular let (ForLet), even if the MIR slot was filled earlier.
struct Owner<'a> {
    a: &'a Accesses,
    local: Local,
    argument: bool,
    completion: Option<Location>,
}
impl Monitor for Owner<'_> {
    type S = (bool, bool);
    fn init(&self) -> Self::S {
        (self.argument, false)
    }
    fn needs_via(&self, s: &Self::S) -> bool {
        s.1
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let mut has = s.0 || s.1 && via.is_some_and(|(_, v)| v.normal());
        if ph != Phase::Before {
            if let Some(at) = self.completion {
                if cut == Cut::At(at) {
                    return if has { Step::Yes } else { Step::No };
                }
            } else if ph == Phase::Inside && !has {
                return Step::No;
            }
        }
        let Cut::At(at) = cut else {
            return Step::Continue((has, false));
        };
        let e = &self.a[&at];
        let l = self.local;
        // A drop before replacement and its normal-edge store are
        // one change of value. An unwind never installs the new value.
        let replacing = e.dropped == Some(l) && e.replacement && has;
        if e.dead == Some(l) || e.dropped == Some(l) || e.moved.contains(&l) {
            has = false;
        }
        let writes = e.write == Some(l) || e.outputs.contains(&l);
        if writes && !e.call {
            has = true;
        }
        if self.completion.is_none() && ph == Phase::Inside && !has && !replacing && !(writes && e.call) {
            return Step::No;
        }
        Step::Continue((has, replacing || writes && e.call))
    }
    // "After the branches join" and "when the block ends" describe
    // normal completion. Unwinding before ForLet never observes that
    // event. A normal return bypassing it is still a counterexample.
    fn observes_interruption(&self) -> bool {
        self.completion.is_none()
    }
    fn at_end(&self, _: &Self::S) -> bool {
        self.completion.is_none()
    }
}

/// The displayed call may combine the source move into a temporary and
/// the handoff of that exact temporary. A sibling cut is evidence only
/// when the source move actually ran on this path, within this transfer.
struct Move<'a> {
    access: &'a Accesses,
    local: Local,
    sources: BTreeSet<Location>,
}
impl Monitor for Move<'_> {
    // The moved value, not the binding, reaches the consumer. StorageDead
    // of the source or its reinitialization cannot revoke a temporary.
    type S = Option<Local>;
    fn at_end(&self, _: &Self::S) -> bool {
        false
    }
    fn init(&self) -> Self::S {
        None
    }
    fn needs_via(&self, _: &Self::S) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let Cut::At(at) = cut else { return Step::Continue(*s) };
        let a = &self.access[&at];
        let direct = self.sources.contains(&at) && a.moved.contains(&self.local);
        let carried = s.is_some_and(|l| a.moved.contains(&l));
        if ph == Phase::Inside {
            return if direct || carried { Step::Yes } else { Step::No };
        }
        if a.from_move.is_some_and(|l| direct && l == self.local || Some(l) == *s) {
            return Step::Continue(a.write);
        }
        Step::Continue(s.filter(|&l| !carried && a.write != Some(l) && a.dead != Some(l) && !a.outputs.contains(&l)))
    }
}

// "can't be used after it" concerns the binding. A later use of a
// replacement is a counterexample. Stop at the end of this storage epoch.
struct UnusableAfter<'a>(&'a Accesses, Local);
impl Monitor for UnusableAfter<'_> {
    type S = ();
    fn init(&self) {}
    fn needs_via(&self, _: &()) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, _: &()) -> Step<()> {
        if let (Phase::After, Cut::At(at)) = (ph, cut) {
            let a = &self.0[&at];
            if a.reads.contains(&self.1) {
                return Step::No;
            }
            if a.dead == Some(self.1) {
                return Step::Yes;
            }
        }
        Step::Continue(())
    }
    fn at_end(&self, _: &()) -> bool {
        true
    }
}

struct Scope<'a>(&'a Accesses, Local, bool);
impl Monitor for Scope<'_> {
    type S = ();
    fn init(&self) {}
    fn needs_via(&self, _: &()) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, _: &()) -> Step<()> {
        if ph != Phase::Inside {
            return Step::Continue(());
        }
        let e = &self.0[&cut.at()];
        if e.storage_dead == Some(self.1) || self.2 && e.returns {
            Step::Yes
        } else {
            Step::No
        }
    }
    fn at_end(&self, _: &()) -> bool {
        false
    }
}

// Verify a read *at* the final home too. A folded-in bypass which
// doesn't read the subject isn't its last use, even with no later use.
struct Last<'a>(Used<'a>, Vec<&'a LoanInfo>);
impl Monitor for Last<'_> {
    type S = (<Used<'static> as Monitor>::S, BTreeSet<usize>);
    fn init(&self) -> Self::S {
        (self.0.init(), BTreeSet::new())
    }
    fn needs_via(&self, s: &Self::S) -> bool {
        self.0.needs_via(&s.0)
    }
    fn step(&self, c: Cut, v: Option<(Location, BranchValue)>, p: Phase, s: &Self::S) -> Step<Self::S> {
        if p == Phase::Inside && !matches!(c,Cut::At(at) if self.0.0[&at].reads.contains(&self.0.1)) {
            return Step::No;
        }
        // Earlier borrows can still be pending through arbitrarily many
        // carriers. Do not count the fresh result of the marked read as
        // a second use of its input (e.g. the argument to formatting).
        let mut active = s.1.clone();
        if let Cut::At(at) = c {
            for l in &self.1 {
                if !l.trace.live.contains(&at) || l.issue == Some(at) {
                    active.remove(&l.loan);
                }
                if p == Phase::Before && l.issue == Some(at) {
                    active.insert(l.loan);
                }
                if p == Phase::After && active.contains(&l.loan) && l.trace.uses.contains_key(&at) {
                    return Step::No;
                }
            }
        }
        match self.0.step(c, v, p, &s.0) {
            Step::Yes => Step::No,
            Step::No => Step::Yes,
            Step::Continue(next) => Step::Continue((next, active)),
        }
    }
    fn at_end(&self, s: &Self::S) -> bool {
        !self.0.at_end(&s.0)
    }
}

// Independent hooks, including the transfer combiner. None means this
// family cannot yet certify a subject. Keep its wording and unknowns.
impl Registry {
    fn dispatch(&self, f: &BodyFacts, m: &BodyModel, d: &Domain, q: &Request) -> Option<Support> {
        match q.template {
            // The simple issue/edge monitor cannot prove a statement
            // about a span, a sibling, or a condition as a whole.
            Loan(_, fam1::P::InUse | fam1::P::OtherPath | fam1::P::ChainOrigin
                | fam1::P::Received | fam1::P::AlreadyOver) => None,
            Loan(id, pred) => {
                let l = f.loan_origin(id)?;
                l.trace.place.as_ref()?;
                if matches!(pred, fam1::P::Held | fam1::P::LastHolderUse | fam1::P::Stops)
                    && !l.issue.is_some_and(|at| self.transfers.references.proves(&PlaceId::local(q.local), at)) {
                    return None;
                }
                Some(solve(f, d, &loans::Check(l, q.local, pred), Budget::default()))
            }
            LastUse | SomeLastUse | OneLastUse => self.borrow(f, d, q),
            Unusable => Some(solve(f, d, &UnusableAfter(&self.access, q.local), Budget::default())),
            Flow(i) => self.transfer_support(f, d, self.transfer_provenance(q, i)?),
            Moved(t) => self.transfer(f, d, self.provenance(m, q, t)?),
            ScopeEnd => self.scope(f, d, q),
            Init(completion) => self.staging(f, d, q, completion?),
            Owns => self.owner(f, d, q, None),
        }
    }
    fn argument(&self, l: Local) -> bool {
        l.index() > 0 && l.index() <= self.args
    }
    fn borrow(&self, f: &BodyFacts, d: &Domain, q: &Request) -> Option<Support> {
        let ids = f.loans_rooted_at(&PlaceId::local(q.local));
        let loans = f.loans.iter().filter(|l| ids.contains(&l.loan) && !l.trace.uses.is_empty()).collect();
        Some(solve(f, d, &Last(Used(&self.access, q.local), loans), Budget::default()))
    }

    // fam-2b. A displayed parent of a projected move is not its source.
    // Do not connect unrelated occurrences merely sharing an endpoint.
    fn provenance(&self, m: &BodyModel, q: &Request, t: TransferId) -> Option<Move<'_>> {
        let mut sources = BTreeSet::new();
        let representative = m.arrow_records.get(t.0)?;
        for mark in &q.marks {
            let MarkRef::Arrow(id) = mark else { return None };
            let r = m.arrow_records.get(id.0 as usize)?;
            if r.projected || r.source_place.as_ref().is_some_and(|p| !p.projection.is_empty()) {
                return None;
            }
            if t.0 != id.0 as usize && !draw_model::one_transfer(r, representative) {
                return None;
            }
            let at = r.at?;
            sources.extend(r.source_stores.iter().copied().filter(|l| self.access[l].moved.contains(&q.local)));
            // A break value can go straight to the call's MIR operand
            // without a separate drawn source arrow.
            if self.access[&at].call {
                sources.extend(self.access.iter().filter_map(|(&loc, a)| {
                    (a.from_move == Some(q.local) && a.write.is_some_and(|l| self.access[&at].moved.contains(&l)))
                        .then_some(loc)
                }));
            }
            if self.access[&at].moved.contains(&q.local) {
                sources.insert(at);
            }
        }
        (!sources.is_empty()).then_some(Move { access: &self.access, local: q.local, sources })
    }
    // fam-2a
    fn transfer(&self, f: &BodyFacts, d: &Domain, source: Move<'_>) -> Option<Support> {
        Some(solve(f, d, &source, Budget::default()))
    }
    fn scope(&self, f: &BodyFacts, d: &Domain, q: &Request) -> Option<Support> {
        Some(solve(f, d, &Scope(&self.access, q.local, self.argument(q.local)), Budget::default()))
    }
    fn staging(&self, f: &BodyFacts, d: &Domain, q: &Request, completion: Location) -> Option<Support> {
        self.owner(f, d, q, Some(completion))
    }
    fn owner(&self, f: &BodyFacts, d: &Domain, q: &Request, completion: Option<Location>) -> Option<Support> {
        let l = q.local;
        if self.access.values().any(|e| e.partial.contains(&l)) {
            return None;
        }
        Some(solve(
            f,
            d,
            &Owner { a: &self.access, local: l, argument: self.argument(l), completion },
            Budget::default(),
        ))
    }
}

/// Evaluate only guards that can be mapped unambiguously to committed
/// switch exits. An omitted split is not a wildcard for a conditional.
fn inside(f: &BodyFacts, a: &Atom, legs: &[Leg]) -> Option<bool> {
    let cfg = f.cfgs[View::Runtime as usize].as_ref()?;
    let mut uncertain = legs.is_empty();
    for leg in legs {
        let mut all = Some(true);
        for &(branch, index) in &leg.0 {
            let exits: Vec<_> =
                f.switches.iter().filter(|s| s.branch.map(draw_model::branch_key) == Some(branch)).collect();
            let mut outcomes = BTreeSet::new();
            for guard in &a.guards {
                let Guard::Edge { epoch: Epoch::Outside, at, value } = *guard else {
                    continue;
                };
                if cfg.loop_at(at).is_some() {
                    continue;
                }
                let (_, target) = cfg.successors(at).find(|e| e.0 == value)?;
                for e in exits.iter().filter(|s| s.edge.switch == at && s.edge.successor == target.block) {
                    if f.claim_guards.contains(&(e.edge, branch)) {
                        return None;
                    }
                    if let Some(arm) = e.arm {
                        outcomes.insert(arm);
                    }
                }
            }
            if outcomes.len() != 1 {
                all = None
            } else if !outcomes.contains(&index) {
                all = Some(false);
                break;
            }
        }
        if leg.is_empty() || all.is_none() {
            uncertain = true
        } else if all == Some(true) {
            return Some(true);
        }
    }
    (!uncertain).then_some(false)
}
fn judge(f: &BodyFacts, s: &Support, st: &Stated) -> (&'static str, Vec<usize>) {
    let mut selected = vec![];
    if s.atoms.is_empty() {
        return ("empty_domain", selected);
    }
    for (i, a) in s.atoms.iter().enumerate() {
        if st.asserted.is_empty() {
            selected.push(i);
            continue;
        }
        match inside(f, a, &st.asserted) {
            None => return ("unassessed", vec![]),
            Some(true) => selected.push(i),
            Some(false) => (),
        }
    }
    let any = |xs: &BitSet| selected.iter().any(|i| xs.contains(i));
    let existential = st.force == Force::Existential;
    let class = if selected.is_empty() {
        "empty_domain"
    } else if existential && any(&s.yes) {
        "supported"
    } else if !existential && any(&s.no) {
        "contradicted"
    } else if any(&s.unknown) {
        "unverified"
    } else if any(&s.maybe) {
        "model_maybe"
    } else if existential {
        "contradicted"
    } else {
        "supported"
    };
    (class, selected)
}

pub(crate) const LIMIT: usize = 160_000;
pub(crate) struct Audit {
    pub meter: Arc<Meter>,
    pub exhausted: usize,
    cache: BTreeMap<String, (Value, phrase::Form)>,
}
impl Audit {
    pub(crate) fn new(f: &crate::facts::CrateFacts) -> Self {
        let meter = Meter::new(LIMIT);
        for cfg in f.bodies.iter().flat_map(|b| b.cfgs.iter().flatten()) {
            meter.bind(cfg)
        }
        Self { meter, exhausted: 0, cache: BTreeMap::new() }
    }

    pub(crate) fn claim(
        &mut self,
        registry: &Registry,
        f: &BodyFacts,
        m: &BodyModel,
        id: u32,
        q: &Request,
        group: &[Request],
        qualified: bool,
        guard: bool,
        ambiguous: bool,
        words: impl Fn(Guard, &MarkWitness) -> Option<String>,
    ) -> (Value, phrase::Form) {
        let (template, pred, window) = q.template.frozen(registry);
        let dedup_leg = |leg: &Leg| -> Leg {
            let mut deduped = Vec::with_capacity(leg.0.len());
            for arm in &leg.0 {
                if !deduped.contains(arm) {
                    deduped.push(arm.clone());
                }
            }
            Leg(deduped)
        };
        let mut marks = q.marks.clone();
        let mut legs = if qualified { vec![dedup_leg(&q.leg)] } else { vec![] };
        let mut missing = q.marks.is_empty();
        for item in group {
            if item.template != q.template
                || item.local != q.local
                || item.source_use != q.source_use
                || item.slot != q.slot
                || ambiguous
                || item.segment != q.segment
            {
                continue;
            }
            missing |= item.marks.is_empty();
            for &mark in &item.marks {
                if !marks.contains(&mark) {
                    marks.push(mark)
                }
            }
            if qualified {
                let leg = dedup_leg(&item.leg);
                if !legs.contains(&leg) {
                    legs.push(leg);
                }
            }
        }
        let force = if matches!(q.template, SomeLastUse | OneLastUse) {
            Force::Existential
        } else if qualified {
            Force::Conditional
        } else {
            Force::Universal
        };
        let st = Stated { force, asserted: legs };
        let key = format!("{}:{id}/{marks:?}/{st:?}/{guard}/{ambiguous}/{missing}", m.body_id.def_index());
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let mut homes = vec![];
        for &mark in &marks {
            let w = if matches!(mark, MarkRef::Stroke { .. }) {
                q.segment
                    .as_ref()
                    .and_then(|piece| stroke(m, mark, View::Runtime, Some(piece)))
                    .unwrap_or(MarkWitness::Union(vec![]))
            } else {
                witness(m, mark).1
            };
            missing |= matches!(&w, MarkWitness::Union(xs) if xs.is_empty());
            if !homes.contains(&w) {
                homes.push(w)
            }
        }
        let home = union(homes);
        let window = stroke_window(window, &home);
        let before = self.meter.remaining();
        let s = if let Some(&mark) = marks.first() {
            let dom = Domain { body: m.body_id.clone(), mark, view: View::Runtime, window, witness: home.clone() };
            if missing || before == 0 {
                Support::missing(&dom)
            } else {
                registry.dispatch(f, m, &dom, q).unwrap_or_else(|| Support::missing(&dom))
            }
        } else {
            Support::unresolved()
        };
        let exhausted = !missing && self.meter.remaining() == 0 && (before == 0 || s.cutoffs != 0);
        self.exhausted += usize::from(exhausted);
        let last_use = matches!(q.template, LastUse | OneLastUse | SomeLastUse);
        let incomplete = missing
            || s.atoms.is_empty()
            || s.cutoffs != 0
            || s.invalid != 0
            || s.irreducible != 0
            || !s.unknown.is_empty()
            || (0..solver::observations(&home).len()).any(|i| !s.atoms.iter().any(|a| a.obs == i as u32));
        let (class, selected) =
            if ambiguous || guard || last_use && incomplete {
                ("unassessed", vec![])
            } else if missing {
                ("unresolved_mark", vec![])
            } else {
                judge(f, &s, &st)
            };
        let mut evidence = vec![];
        // Re-solve on the final union, so indices always refer to the
        // transported partition, never the source observation numbers.
        for (i, o) in solver::observations(&home).iter().enumerate() {
            let indices: Vec<_> = s
                .atoms
                .iter()
                .enumerate()
                .filter(|(j, a)| a.obs == i as u32 && !s.unknown.contains(j))
                .map(|(j, _)| j)
                .collect();
            if !indices.is_empty() {
                evidence.push(json!({"obs":i,"at":format!("{:?}",o.start),"incoming":o.incoming.map(|l|format!("{l:?}")),"atoms":indices,"local":q.local.index()}));
            }
        }
        let atoms: Vec<_> = s
            .atoms
            .iter()
            .map(|a| json!({"obs":a.obs,"guards":a.guards.iter().map(|g|format!("{g:?}")).collect::<Vec<_>>()}))
            .collect();
        let name = if guard && !matches!(q.template, Loan(..)) { "guard_edge" } else { template.1 };
        let mut subject = json!({"binding":q.local.index()});
        if let Predicate::Transfer(p) = &pred {
            if matches!(q.template, Flow(_)) {
                subject["flow"] = json!(p);
            }
        }
        if let Loan(k, _) = q.template {
            subject["loan"] = json!(k);
            if let Some(l) = f.loan_origin(k) {
                subject["origin"] = json!(l.trace.place);
                subject["source"] = json!(l.source);
                subject["issue"] = json!(l.issue.map(|p| format!("{p:?}")));
                subject["parents"] = json!(l.trace.parents);
                subject["holder"] = json!(l.initial_holder.as_ref().or(l.direct_holder.as_ref()));
            }
        }
        // Keep the v1 source-only predicate stable for existing consumers.
        let wire = match q.template {
            Moved(t) => format!("Transfer(Moved({t:?}))"),
            _ => format!("{pred:?}"),
        };
        let v = json!({
            "id":format!("{}:{id}",m.body_id.def_index()),"body":m.body_id.def_index(),"function":f.func,
            "template":name,"family":format!("{:?}",template.0),"subject":subject,
            "predicate":wire,"kind":format!("{:?}",pred.kind()),
            "segment":q.segment.as_ref().map(|(a,b,l)| (a.0,b.0,&l.0)),
            "marks":marks.iter().map(|x|format!("{x:?}")).collect::<Vec<_>>(),"witness":format!("{:?}",home),
            "view":"Runtime","window":format!("{window:?}"),"completion":if let Init(Some(l))=q.template{Some(format!("{l:?}"))}else{None},
            "stated":{"force":format!("{force:?}"),"asserted":st.asserted.iter().map(|l|l.0.iter().map(|(b,i)|(b.0,*i)).collect::<Vec<_>>()).collect::<Vec<_>>()},
            "support":{"atoms":atoms,"yes":s.yes,"no":s.no,"maybe":s.maybe,"unknown":s.unknown,"cutoffs":s.cutoffs,"invalid":s.invalid},
            "evidence":evidence,"audit":class,"selected":selected,"exhausted":exhausted
        });
        let form = if computed() && last_use && class != "unassessed" && !incomplete {
            phrase::phrase(&s, &pred, |g| words(g, &home))
        } else {
            phrase::Form::Suppress
        };
        self.cache.insert(key, (v.clone(), form.clone()));
        (v, form)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_edges() {
        use crate::facts::claims::tests::{fixture, loc};
        for (file, name, slot, drop, store) in [
            ("ctor_not_actor_873", "main", 10, loc(14, 1), loc(15, 0)),
            ("loop_break_reassign_drop", "main", 3, loc(9, 3), loc(11, 0)),
            ("destructuring_assign_loop_1253", "assign_loop_one", 2, loc(5, 3), loc(6, 0)),
        ] {
            fixture(file, name, |_, a| {
                let local = Local::from_usize(slot);
                let m = Owner { a, local, argument: false, completion: None };
                assert_eq!(a[&drop].dropped, Some(local));
                assert_eq!(a[&store].write, Some(local));
                let Step::Continue(s) = m.step(Cut::At(drop), None, Phase::Inside, &(true, false)) else {
                    panic!("replacement gap in {file}")
                };
                for (edge, installed) in [(BranchValue::Normal, true), (BranchValue::Unwind, false)] {
                    let next = m.step(Cut::Before(store), Some((drop, edge)), Phase::Inside, &s);
                    assert_eq!(matches!(next, Step::Continue((true, _))), installed);
                }
            });
        }
    }
}
