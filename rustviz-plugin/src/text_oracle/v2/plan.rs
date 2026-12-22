//! The sole adapter for drawing identities. Never parse a label or
//! reverse engineer an arrow from its apparent ends.
use super::*;
use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
use crate::facts::draw_model::{sites::SiteOrigin, Arrow, BodyModel, Endpoint};
use claims::{ArrowId, LaneId, SiteId};
mod exit_dot;

fn target(e: &Endpoint) -> Option<Target> {
    match e {
        Endpoint::Place(p) | Endpoint::Temporary(p) => Some(Target::Place(p.clone())),
        Endpoint::Caller => Some(Target::Return),
        _ => e.call_at().map(Target::Call),
    }
}

fn ids(node: roxmltree::Node<'_, '_>, key: &str) -> Option<Vec<(u32, u32)>> {
    node.attribute(key)
        .unwrap_or("")
        .split_whitespace()
        .map(|s| {
            let (b, i) = s.split_once(':')?;
            Some((b.parse().ok()?, i.parse().ok()?))
        })
        .collect()
}

fn subject(model: &BodyModel, site: SiteId) -> Option<&PlaceId> {
    let site = model.sites.sites.get(site.0 as usize)?;
    let [p] = model
        .sites
        .places
        .get(site.place.0 as usize)?
        .typed
        .as_slice()
    else {
        return None;
    };
    Some(p)
}

pub(super) struct Plan<'a> {
    model: &'a BodyModel,
    body: &'a SingleBody,
    pub facts: &'a BodyFacts,
    issues: BTreeMap<usize, BTreeSet<Location>>,
    effects: BTreeMap<String, (&'a EffectId, Vec<Cut>)>,
    spans: BTreeMap<(SiteId, SiteId), Option<LaneId>>,
    pub requests: Vec<Request>,
    pub single: Vec<Single>,
}

impl<'a> Plan<'a> {
    pub fn new(body: &'a SingleBody, facts: &'a BodyFacts) -> Self {
        let model = &body.model;
        let mut spans = BTreeMap::new();
        let mut identities = BTreeMap::new();
        for (i, lane) in claims::lanes(model).enumerate() {
            for s in &lane.spans {
                if let (Some(a), Some(b)) = (s.sites.from, s.sites.to) {
                    // The same lane is indexed by place and local. Reuse
                    // identical domains, refuse competing leg/boundary sets.
                    let value = spans.entry((a, b)).or_insert(Some(LaneId(i as u32)));
                    let first = identities.entry((a, b)).or_insert((&s.leg, lane));
                    let bounds =
                        |s: &crate::facts::draw_model::LaneSpan| (s.sites.from, s.sites.to);
                    if *first.0 != s.leg
                        || !first
                            .1
                            .spans
                            .iter()
                            .map(bounds)
                            .eq(lane.spans.iter().map(bounds))
                    {
                        *value = None;
                    }
                }
            }
        }
        let mut issues = BTreeMap::<_, BTreeSet<_>>::new();
        let mut effects = BTreeMap::new();
        // Folded operand notes can carry the precise transfer ID
        // without introducing a new sample. Resolve them as additional
        // anchors. The renderer cannot supply a new loan identity here.
        let extra = model
            .transfer_inventory
            .iter()
            .map(|item| &item.id)
            .chain(model.arrow_records.iter().filter_map(|a| a.effect.as_ref()))
            .filter(|e| {
                matches!(e.slot, EffectSlot::Operand(_))
                    && e.body == model.body_id
                    && matches!(
                        e.role,
                        EffectKind::Move | EffectKind::Copy | EffectKind::Borrow
                    )
            });
        let mut ambiguous = BTreeSet::new();
        for e in model.effect_ids.iter().map(|(e, _)| e).chain(extra) {
            let occ = &e.occurrence;
            let token = crate::facts::draw_model::sites::effect_token(e);
            let (prior, cuts) = effects.entry(token).or_insert_with(|| (e, Vec::new()));
            if *prior != e {
                ambiguous.insert(crate::facts::draw_model::sites::effect_token(e));
                continue;
            }
            // Equal effect identities share one occurrence, even when
            // several sampled columns contribute the same token.
            if cuts.is_empty() {
                if let Some(exit) = occ.exit {
                    cuts.push(Cut::At(exit));
                }
                cuts.push(
                    occ.successor
                        .map_or(Cut::At(occ.at), |b| Cut::OnEdge(occ.at, b)),
                );
            }
            if let (EffectKind::Borrow, EffectSlot::Loan(id)) = (e.role, &e.slot) {
                issues.entry(id.loan).or_default().insert(e.occurrence.at);
            }
        }
        for key in ambiguous {
            effects.remove(&key);
        }
        Self {
            model,
            body,
            facts,
            spans,
            issues,
            effects,
            requests: vec![],
            single: vec![],
        }
    }
    // Only a lookup key. Verification checks the actual MIR assignment
    // and BorrowIndex or reborrow region at this exact issue.
    fn loan(&self, e: &crate::facts::effects::EffectId) -> Option<LoanSite> {
        let EffectSlot::Loan(id) = &e.slot else {
            return None;
        };
        if id.origin != "borrowck" || !matches!(e.role, EffectKind::Borrow | EffectKind::BorrowEnd)
        {
            return None;
        }
        let issue = self
            .issues
            .get(&id.loan)
            .filter(|s| s.len() == 1)
            .and_then(|s| s.first().copied());
        Some(LoanSite {
            slot: id.loan,
            issue,
        })
    }
    fn domain(&self, mark: MarkRef) -> Domain {
        let window = if matches!(mark, MarkRef::Stroke { .. }) {
            Window::Throughout
        } else {
            Window::At
        };
        claims::domain(self.facts, self.model, mark, View::Borrowck, window)
    }
    fn exit_point(&self, site: SiteId) -> Option<Location> {
        match self.model.sites.get(site).origin {
            SiteOrigin::Terminal {
                point: crate::facts::SegmentPoint::Before(at),
                ..
            } => Some(at),
            SiteOrigin::Derived {
                rule: "never_returns",
                ..
            } => {
                let points: BTreeSet<_> = self
                    .model
                    .places
                    .values()
                    .chain(self.model.places_by_local.values())
                    .chain(self.model.places_by_locals.values())
                    .flat_map(|m| &m.boundaries)
                    .filter(|d| d.sites.contains(&site))
                    .filter_map(|d| d.never_returns.map(|(at, _)| at))
                    .collect();
                (points.len() == 1).then(|| *points.first().unwrap())
            }
            _ => None,
        }
    }
    fn terminal(
        &mut self,
        node: usize,
        n: roxmltree::Node<'_, '_>,
        sites: &[(u32, u32)],
    ) -> Option<()> {
        let model = self.model;
        let local = n.attribute("data-rv-v2-local")?.parse::<u32>().ok()?;
        let mut terminals = BTreeSet::new();
        let mut places = BTreeSet::new();
        for &(_, i) in sites {
            let site = SiteId(i);
            let at = self.exit_point(site)?;
            terminals.insert(at);
            if let Some(p) = subject(model, site).filter(|p| p.local.as_u32() == local) {
                places.insert(p);
            }
        }
        // An expression ending in a call can contribute several
        // terminal samples along its normal continuation. Select the
        // exact exit carried by the destructor, keep *every* sample
        // as a placement constraint. A second exit (or an alternate
        // arm) cannot lend its drop to this one.
        let mut selected = None;
        for token in n.attribute("data-rv-effect")?.split_whitespace() {
            let (e, _) = self.effects.get(token)?;
            if matches!(e.role, EffectKind::Drop | EffectKind::TempDrop) {
                let x = e.occurrence.exit?;
                if !terminals.contains(&x) || selected.replace(x).is_some_and(|a| a != x) {
                    return None;
                }
            }
        }
        let exit = selected?;
        if places.len() != 1 {
            return None;
        }
        let p = *places.first()?;
        let mut events = vec![];
        let mut folded = vec![];
        let mut anchors: Vec<_> = terminals.into_iter().map(Cut::Before).collect();
        for token in n.attribute("data-rv-effect")?.split_whitespace() {
            let &(e, ref cuts) = self.effects.get(token)?;
            if matches!(
                e.role,
                EffectKind::Copy
                    | EffectKind::Move
                    | EffectKind::Borrow
                    | EffectKind::BorrowEnd
                    | EffectKind::HoldEnd
                    | EffectKind::Init
            ) {
                // A source operand can be folded into a terminal even
                // without a corresponding sample. Require a straight
                // run between it and the selected exit. An operation
                // from a sibling arm must not filter down to this one.
                match cuts.as_slice() {
                    [cut] => anchors.push(*cut),
                    [Cut::At(x), Cut::OnEdge(a, b)]
                        if *x == exit
                            && matches!(e.role, EffectKind::BorrowEnd | EffectKind::HoldEnd) =>
                    {
                        anchors.push(Cut::OnEdge(*a, *b))
                    }
                    _ => return None,
                }
                continue;
            }
            if matches!(e.role, EffectKind::ScopeEnd | EffectKind::StorageDead) {
                let at = match cuts.as_slice() {
                    [Cut::At(at)] => at,
                    [Cut::At(x), Cut::At(at)] if *x == exit => at,
                    _ => return None,
                };
                if !matches!(&e.slot,EffectSlot::Place(id) if sites.iter().any(|&(_,i)|subject(model,SiteId(i))==Some(id)))
                {
                    return None;
                }
                anchors.push(Cut::At(*at));
                continue;
            }
            let (x, at) = match cuts.as_slice() {
                [Cut::At(x), Cut::At(at)] => (x, at),
                [Cut::At(x), Cut::OnEdge(at, entry)] => {
                    // The successor of an unwind drop records the
                    // landing pad of the *exit*, not of the drop.
                    anchors.push(Cut::OnEdge(*x, *entry));
                    (x, at)
                }
                _ => return None,
            };
            if *x != exit {
                return None;
            }
            if !folded.contains(&Cut::At(*at)) {
                folded.push(Cut::At(*at));
            }
            if !matches!(e.role, EffectKind::Drop | EffectKind::TempDrop) {
                return None;
            }
            if !matches!(&e.slot,EffectSlot::Place(id) if id==p) {
                continue;
            }
            events.push((
                self.domain(MarkRef::Operand(*at)),
                Question::Destruction {
                    place: p.clone(),
                    temporary: e.role == EffectKind::TempDrop,
                    exit: Some(exit),
                },
            ));
        }
        for (domain, question) in events {
            self.requests.push(Request {
                node,
                question,
                domain,
                ends: vec![],
                arm_edge: None,
                terminal_edge: None,
                departure: Some(exit),
                after_join: None,
                folded: folded.clone(),
                anchors: anchors.clone(),
            });
        }
        Some(())
    }
    /// A closure's code can be drawn on its captured binding's
    /// column. The occurrence list belongs to the closure, never to
    /// the body that constructs it. All cuts constrain placement.
    pub fn inline(
        &mut self,
        node: usize,
        outer: rustc_hir::def_id::LocalDefId,
        local: u32,
        events: &[crate::facts::schema::Occurrence],
    ) -> Option<()> {
        let local = rustc_middle::mir::Local::from_u32(local);
        let mut folded = vec![];
        for e in events {
            if e.exit.is_some() {
                return None;
            }
            let cut = e.successor.map_or(Cut::At(e.at), |z| Cut::OnEdge(e.at, z));
            if !folded.contains(&cut) {
                folded.push(cut);
            }
        }
        let old = self.requests.len();
        for cut in &folded {
            let at = match *cut {
                Cut::OnEdge(a, _) => a,
                c => c.at(),
            };
            for (id, _) in self
                .model
                .effect_ids
                .iter()
                .filter(|(id, _)| id.occurrence.at == at && events.contains(&id.occurrence))
            {
                if id.occurrence.successor
                    != match *cut {
                        Cut::OnEdge(_, z) => Some(z),
                        _ => None,
                    }
                {
                    continue;
                }
                let Some(loan) = self.loan(id) else { continue };
                let mut domain = self.domain(MarkRef::Operand(at));
                if let Cut::OnEdge(a, z) = *cut {
                    domain.witness = MarkWitness::Edge(a, z);
                }
                self.requests.push(Request {
                    node,
                    domain,
                    question: Question::Inline { outer, local, loan },
                    folded: folded.clone(),
                    anchors: vec![],
                    ends: vec![],
                    arm_edge: None,
                    terminal_edge: None,
                    departure: None,
                    after_join: None,
                })
            }
        }
        (self.requests.len() > old).then_some(())
    }
    pub fn accept(&self, i: usize, p: &verify::Proven) -> bool {
        self.model
            .transfers
            .get(i)
            .is_some_and(|t| census::delivered(t, p))
    }
    pub fn required(&self, proofs: &[verify::Proven]) -> Vec<Demand> {
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::v2_transport;
        let mut supplied = BTreeMap::<_, Vec<_>>::new();
        // An arrow can explain a read while the receiving dot still
        // owes a statement about installing it. Allocate certificates
        // only once, including for identical endpoint pairs.
        let mut used = BTreeSet::new();
        for (i, p) in proofs.iter().enumerate() {
            if let Some(at) = p.delivery() {
                supplied.entry(at).or_default().push((i, p));
            }
        }
        self.model
            .transfers
            .iter()
            .enumerate()
            .filter_map(|(index, t)| {
                let p = &t.proof;
                let at = p.final_at?;
                if !v2_transport(self.body, t)
                    || supplied.get(&at).is_some_and(|ps| {
                        ps.iter().any(|&(i, v)| {
                            if !census::delivered(t, v) {
                                return false;
                            }
                            let slot = match v.fact() {
                                Fact::Store {
                                    origin:
                                        Some(
                                            StoreOrigin::Aggregate {
                                                constants: true, ..
                                            }
                                            | StoreOrigin::Vector { list: Some(_), .. },
                                        ),
                                    ..
                                } if t.how == "copy" => p.operand,
                                _ => None,
                            };
                            used.insert((i, slot))
                        })
                    })
                {
                    return None;
                }
                let receipt = p.read.is_none();
                let read = p.read.or(p.producer)?;
                Some(Demand {
                    staged: t.staged,
                    alternative: t.alternative,
                    boxed: None,
                    carried: (t.how == "carried").then(|| p.store.clone()).flatten(),
                    selection: p.selected_by.clone(),
                    index,
                    row: t.row,
                    read,
                    at,
                    operand: p.operand,
                    argument: p.argument,
                    source_side: t.source_side,
                    receipt,
                })
            })
            .collect()
    }
    // A producer in a body with no drawn locals still needs a call
    // boundary proof. Ask directly, without emitting an invisible icon.
    pub fn producers(&mut self, extra:&mut marks::Extra<'_>) {
        let body=self.model.body_id.def_index();
        if !extra.timeline || self.requests.iter().any(|r|matches!(r.domain.mark, MarkRef::DotEffect(_)|MarkRef::DotInput(_)|MarkRef::DotOutput(_))) { return }
        let mut seen=BTreeSet::new();
        for t in &self.model.transfers {
            let Some(at)=t.producer.filter(|_|t.how=="argument" && t.proof.producer.is_none()) else{continue};
            let Some(call)=self.model.calls.get(&at).filter(|c|!c.is_macro) else{continue};
            if !seen.insert(at) {continue}
            let Some(node)=extra.reserve(body,at,t.row,"fn","result",call.name.clone()) else{continue};
            self.requests.push(Request{node,domain:self.domain(MarkRef::Operand(at)),question:Question::CallBoundary,
                folded:vec![Cut::At(at)],anchors:vec![],ends:vec![],arm_edge:None,terminal_edge:None,departure:None,after_join:None});
        }
    }
    pub fn unplaced(&self) -> Unplaced {
        let start = rustc_middle::mir::START_BLOCK.start_location();
        let params = self
            .model
            .params
            .values()
            .filter(|p| p.whole)
            .map(|p| p.place.clone())
            .chain(
                self.body
                    .wild_params
                    .iter()
                    .map(|(i, _, _)| PlaceId::local(rustc_middle::mir::Local::from_usize(*i))),
            )
            .collect();
        let mut calls = BTreeSet::new();
        let mut uses = BTreeMap::<_, Vec<_>>::new();
        let mut portions = vec![];
        let mut successes = vec![];
        let painted = self
            .requests
            .iter()
            .filter_map(|r| match r.domain.mark {
                MarkRef::Arrow(a) => Some((a.0, r.node)),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        for (i, r) in self.model.arrow_records.iter().enumerate() {
            if let (Some(e), Some(src)) = (&r.effect, &r.source_place) {
                if r.body == self.model.body_id
                    && e.body == r.body
                    && src.projection.is_empty()
                    && self.body.try_payloads.contains_key(&src.local)
                    && r.at == Some(e.occurrence.at)
                {
                    let (to, row) = match &r.arrow {
                        Arrow::Copy { to, row, .. } | Arrow::Move { to, row, .. } => {
                            (target(to), *row)
                        }
                        Arrow::Return { row, .. } => (Some(Target::Return), *row),
                        _ => (None, 0),
                    };
                    let read = self.model.records_of(&r.arrow).find_map(|s| {
                        let id = s.effect.as_ref()?;
                        (id.role == e.role
                            && id.slot == EffectSlot::Place(src.clone())
                            && id.body == e.body)
                            .then_some(id.occurrence.at)
                    });
                    if let (Some(to @ (Target::Return | Target::Call(_))), Some(read)) = (to, read)
                    {
                        let call = if let Target::Call(x) = to {
                            Some(x)
                        } else {
                            None
                        };
                        let arrival = match e.slot {
                            EffectSlot::Place(_) if read == e.occurrence.at => None,
                            EffectSlot::Operand(i) if call == r.at && r.consumer == r.at => {
                                Some((i, e.occurrence.successor.unwrap_or(read)))
                            }
                            _ => continue,
                        };
                        if matches!(e.role, EffectKind::Move | EffectKind::Copy) {
                            successes.push(SuccessGoal {
                                arrow: i,
                                source: src.clone(),
                                read,
                                call,
                                arrival,
                                copy: e.role == EffectKind::Copy,
                                row,
                            });
                        }
                    }
                }
            }
            let Some(call) = &r.call_result else { continue };
            let Some(e) = &r.effect else {
                let Some(read) = r.at else { continue };
                let (from, to, row) = match &r.arrow {
                    Arrow::Copy { from, to, row } | Arrow::Move { from, to, row } => {
                        (from, target(to), *row)
                    }
                    Arrow::Return { from, row, .. } => (from, Some(Target::Return), *row),
                    _ => continue,
                };
                let Some(to) = to else { continue };
                if r.body != self.model.body_id
                    || from.call_at() != Some(call.at)
                    || read == call.at
                {
                    continue;
                }
                let arrow = i as u32;
                portions.push(Portion {
                    arrow,
                    call: call.at,
                    read,
                    selected: call.place.clone(),
                    borrow: call.borrow,
                    target: to,
                    row,
                    node: painted.get(&arrow).copied(),
                });
                continue;
            };
            if !matches!(e.slot, EffectSlot::Result)
                || e.occurrence.at != call.at
                || e.body != self.model.body_id
            {
                continue;
            }
            if call.projection.is_empty() {
                calls.insert(call.at);
            }
            uses.entry(call.at).or_default().push(ResultUse {
                consumer: r.consumer,
                store: r.result_store,
                selected: call.place.clone(),
                borrow: call.borrow,
            });
        }
        let mut drops:Vec<_> = self
            .model
            .drop_records
            .iter()
            .filter(|r| !r.temporary || r.column.is_none() && r.lent_with.is_empty())
            .map(|r| {
                (
                    r.place.clone(),
                    r.id.occurrence.at,
                    r.id.occurrence.exit,
                    r.temporary,
                    r.row,
                    r.id.occurrence.successor,
                )
            })
            .collect();
        // A replacement through a captured reference may have no
        // separate drawing record. Keep the original drop occurrence.
        for row in &self.facts.rows {
            for event in &row.facts {
                if !matches!(event.fact,crate::facts::Fact::Drop{at_reassign:true,..}) {continue}
                let Some(q)=&event.place else {continue};
                let o=event.occurrence;
                if !drops.iter().any(|(p,at,exit,_,_,leg)| p==q && *at==o.at && *exit==o.exit && *leg==o.successor){
                    drops.push((q.clone(),o.at,o.exit,false,row.line,o.successor));
                }
            }
        }
        let mut events = vec![];
        for item in &self.model.transfer_inventory {
            let e = &item.id;
            let o = &e.occurrence;
            if e.body != self.model.body_id
                || (o.exit.is_some() && e.role != EffectKind::BorrowEnd)
                || !item.runs
            {
                continue;
            }
            let kind = match (e.role, &e.slot) {
                (EffectKind::BorrowEnd, EffectSlot::Loan(l)) if l.origin == "caller" => {
                    let Some(local) = self
                        .facts
                        .loans
                        .iter()
                        .find(|x| {
                            x.loan == l.loan && x.source == crate::facts::schema::LoanSource::Caller
                        })
                        .and_then(|x| x.lender_local)
                    else {
                        continue;
                    };
                    Candidate::Caller(l.loan, PlaceId::local(local))
                }
                (EffectKind::Borrow | EffectKind::BorrowEnd, _) => {
                    if (e.role == EffectKind::BorrowEnd) != o.successor.is_some() {
                        continue;
                    }
                    let Some(site) = self.loan(e) else { continue };
                    Candidate::Loan(site)
                }
                (EffectKind::Move | EffectKind::Copy, EffectSlot::Place(q)) => {
                    Candidate::Read(SourceSlot::Place(q.clone()))
                }
                (EffectKind::Move | EffectKind::Copy, EffectSlot::Operand(i)) => {
                    Candidate::Read(SourceSlot::Operand(*i))
                }
                (EffectKind::Init, EffectSlot::Place(q)) => Candidate::Pattern(q.clone()),
                _ => continue,
            };
            let mut domain = self.domain(MarkRef::Operand(o.at));
            domain.witness = o.successor.map_or(MarkWitness::Point(Cut::At(o.at)), |b| {
                MarkWitness::Edge(o.at, b)
            });
            let unused = match kind {
                Candidate::Loan(site) if o.successor.is_some() => self
                    .model
                    .ends
                    .iter()
                    .filter(|x| x.loan == site.slot && x.occurrence == *o)
                    .flat_map(|x| {
                        x.holders
                            .iter()
                            .filter(|h| h.unused_store)
                            .map(|h| h.place.id())
                    })
                    .collect(),
                _ => Vec::new(),
            };
            events.push(Proposal {
                exit: o.exit,
                unused,
                domain,
                kind,
                token: crate::facts::draw_model::sites::effect_token(e),
                row: item.row,
            });
        }
        let retained = self
            .model
            .drop_records
            .iter()
            .filter(|r| r.static_use || r.how != crate::facts::schema::DropHow::NothingToDrop)
            .map(|r| (r.id.occurrence.at, r.place.clone()))
            .collect();
        Unplaced {
            references:self.facts.reference_limits.clone(),
            successes,
            detached: None,
            retained,
            portions,
            uses,
            transports: !self.model.transfers.is_empty(),
            events,
            base: self.domain(MarkRef::Operand(start)),
            entry: self.body.fn_line,
            params,
            calls,
            drops,
        }
    }
    pub fn results(&self) -> BTreeSet<Location> {
        self.model
            .arrow_records
            .iter()
            .filter_map(|a| a.call_result.as_ref().map(|r| r.at))
            .chain(
                self.model
                    .transfer_inventory
                    .iter()
                    .filter(|x| matches!(x.id.slot, EffectSlot::Result))
                    .map(|x| x.id.occurrence.at),
            )
            .collect()
    }
    // All possible bindings on this physical column. This is a
    // layout index only, never proof of a particular occurrence.
    pub fn painted(&self, n: roxmltree::Node<'_, '_>) -> BTreeSet<PlaceId> {
        let b = self.model.body_id.def_index();
        ids(n, "data-rv-site")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, i)| {
                (b == id)
                    .then(|| subject(self.model, SiteId(i)).cloned())
                    .flatten()
            })
            .collect()
    }
    // A terminal can have no text, or already hold an earlier operand
    // on a different visit. Only offer an identified end (or its MIR
    // drop) of the actual binding registered on this dot. The compiler
    // must still establish the exact StorageDead and source jump.
    pub fn scope_sites(
        &self,
        node: usize,
        n: roxmltree::Node<'_, '_>,
        extra: &mut marks::Extra<'_>,
    ) {
        if let Some(q) = self.exit_dot(node, n, extra) {
            extra.exit_dots.push(q);
        }
        let Some(hash) = n.attribute("data-hash").and_then(|x| x.parse().ok()) else {
            return;
        };
        let Some((owner, places)) = extra.columns.get(&hash) else {
            return;
        };
        if self.model.body_id.def_index() != *owner {
            return;
        }
        let subjects = self.painted(n);
        for token in n
            .attribute("data-rv-effect")
            .unwrap_or("")
            .split_whitespace()
        {
            let Some((id, _)) = self.effects.get(token) else {
                continue;
            };
            let EffectSlot::Place(place) = &id.slot else {
                continue;
            };
            // A terminal can represent several distinct bindings.
            // Require the registered typed set, the exact terminal
            // cut and an unambiguous effect for this local.
            let identified = || {
                ids(n, "data-rv-site").is_some_and(|sites| {
                    sites.into_iter().any(|(body, i)| {
                        if body != *owner {
                            return false;
                        }
                        let Some(site) = self.model.sites.sites.get(i as usize) else {
                            return false;
                        };
                        let Some(column) = self.model.sites.places.get(site.place.0 as usize)
                        else {
                            return false;
                        };
                        column.typed.len() > 1
                            && column.typed.len() == places.len()
                            && column.typed.iter().all(|p| places.contains(p))
                            && column.typed.contains(place)
                            && matches!(site.origin, SiteOrigin::Terminal {
                        point: crate::facts::SegmentPoint::Before(at), ..
                    } if Some(at) == id.occurrence.exit)
                    })
                })
            };
            if !matches!(
                id.role,
                EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop
            ) || !place.projection.is_empty() {
                continue;
            }
            if places.contains(place) && (subjects.contains(place) || identified()) {
                extra
                    .scope_sites
                    .entry((*owner, place.clone()))
                    .or_default()
                    .insert((node, id.occurrence));
            } else if let [child] = places.as_slice() {
                // A field with a separate column can share the
                // parent's drop. Never use this to prove a drop of
                // the field itself, only to relocate its scope text.
                if place.contains(child) && !child.projection.is_empty()
                    && subjects.contains(child) && subjects.len() == 1
                {
                    extra
                        .scope_sites
                        .entry((*owner, child.clone()))
                        .or_default()
                        .insert((node, id.occurrence));
                }
            }
        }
    }
    pub fn tagged(&mut self, node: usize, n: roxmltree::Node<'_, '_>) {
        if n.attribute("data-rv-kind") != Some("dot") || n.has_attribute("data-rv-v2-capture") {
            return;
        }
        let Some(local) = n
            .attribute("data-rv-v2-local")
            .and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let typed = self.painted(n);
        let mut candidates = typed.iter().filter(|p| p.local.as_u32() == local);
        let Some(p) = candidates.next() else { return };
        if candidates.next().is_some() {
            return;
        }
        for token in n
            .attribute("data-rv-effect")
            .unwrap_or_default()
            .split_whitespace()
        {
            let Some(&(e, _)) = self.effects.get(token) else {
                continue;
            };
            if e.body != self.model.body_id {
                continue;
            }
            let o = &e.occurrence;
            let question = match (e.role, &e.slot) {
                (EffectKind::BorrowEnd | EffectKind::HoldEnd, EffectSlot::Loan(l))
                    if l.origin == "caller" =>
                {
                    let Some(local) = self
                        .facts
                        .loans
                        .iter()
                        .find(|x| {
                            x.loan == l.loan && x.source == crate::facts::schema::LoanSource::Caller
                        })
                        .and_then(|x| x.lender_local)
                    else {
                        continue;
                    };
                    if p.local == local {
                        Question::Caller(PlaceId::local(local), l.loan)
                    } else {
                        Question::CallerAlias {
                            parameter: PlaceId::local(local),
                            alias: p.clone(),
                            slot: l.loan,
                        }
                    }
                }
                (EffectKind::Borrow | EffectKind::BorrowEnd, _) => {
                    let Some(k) = self.loan(e) else { continue };
                    if (e.role == EffectKind::BorrowEnd) != o.successor.is_some() {
                        continue;
                    }
                    Question::Change(p.clone(), Some(k), None)
                }
                (EffectKind::Drop | EffectKind::TempDrop, EffectSlot::Place(q))
                    if p.contains(q) =>
                {
                    Question::Destruction {
                        place: q.clone(),
                        temporary: e.role == EffectKind::TempDrop,
                        exit: o.exit,
                    }
                }
                (EffectKind::Move | EffectKind::Copy, EffectSlot::Place(q)) if p.contains(q) => {
                    Question::Change(p.clone(), None, Some(SourceSlot::Place(q.clone())))
                }
                (EffectKind::Move | EffectKind::Copy, EffectSlot::Operand(i)) => {
                    Question::Change(p.clone(), None, Some(SourceSlot::Operand(*i)))
                }
                _ => continue,
            };
            if o.exit.is_some() && !matches!(question, Question::Destruction { .. }) {
                continue;
            }
            let mut domain = self.domain(MarkRef::Operand(o.at));
            let mut folded = vec![];
            if let Some(exit) = o.exit {
                folded.push(Cut::At(exit))
            }
            if let Some(to) = o.successor {
                domain.witness = MarkWitness::Edge(o.at, to);
                folded.push(Cut::OnEdge(o.at, to));
            } else {
                folded.push(Cut::At(o.at));
            }
            self.single.push(Single {
                token: token.to_owned(),
                request: Request {
                    node,
                    domain,
                    question,
                    folded,
                    ends: vec![],
                    anchors: vec![],
                    arm_edge: None,
                    terminal_edge: None,
                    departure: None,
                    after_join: None,
                },
            });
        }
    }
    pub fn ask(&mut self, node: usize, n: roxmltree::Node<'_, '_>) -> Option<()> {
        if self.anchored(node,n).is_some(){return Some(())}
        // The ends of a split lane can have the same unique type
        // even if one has no path cut. Ask only for that identity.
        if !matches!(n.attribute("data-rv-kind"),Some("line"|"branch_line")) || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state").is_some_and(|s|s.ends_with("_gray")){return None}
        let locate=|key|{
            let points=ids(n,key)?;
            let &[(b,i)]=points.as_slice() else{return None};
            (b==self.model.body_id.def_index()).then_some(SiteId(i))
        };
        let from=locate("data-rv-from-site")?;
        let to=locate("data-rv-to-site")?;
        let group=|id:SiteId|{
            let site=self.model.sites.sites.get(id.0 as usize)?;
            Some(&self.model.sites.places.get(site.place.0 as usize)?.typed)
        };
        let ids=group(from)?;
        if ids.is_empty() || group(to)?!=ids{return None}
        let mut domain=self.domain(MarkRef::Piece{from,to});
        domain.witness=match (claims::endpoints(self.model,from,2,View::Borrowck),claims::endpoints(self.model,to,0,View::Borrowck)){
            (Some(from),Some(to))=>MarkWitness::Span{from,to},
            _=>MarkWitness::Union(vec![]),
        };
        self.requests.push(Request{node,domain,question:Question::Column(ids.clone()),ends:vec![],arm_edge:None,
            terminal_edge:None,departure:None,after_join:None,folded:vec![],anchors:vec![]});
        Some(())
    }
    fn anchored(&mut self, node: usize, n: roxmltree::Node<'_, '_>) -> Option<()> {
        let model = self.model;
        let b = model.body_id.def_index();
        let mut events = vec![];
        let mut anchors = vec![];
        let mut arm_edge = None;
        let mut terminal_edge = None;
        let mut after_join = None;
        let mut departure = None;
        match n.attribute("data-rv-kind")? {
            "fn" => {
                let mut token = n.attribute("data-rv-v2-call")?.split(':');
                if token.next()?.parse::<u32>().ok()? != b {
                    return None;
                }
                let at = Location {
                    block: rustc_middle::mir::BasicBlock::from_u32(token.next()?.parse().ok()?),
                    statement_index: token.next()?.parse().ok()?,
                };
                if token.next().is_some() || model.calls.get(&at)?.is_macro {
                    return None;
                }
                events.push((self.domain(MarkRef::Operand(at)), Question::CallBoundary));
            }
            "arrow" | "call" => {
                let records = ids(n, "data-rv-v2")?;
                if n.has_attribute("data-rv-v2-return") {
                    if !records.is_empty() || n.attribute("data-rv-kind") != Some("arrow") {
                        return None;
                    }
                    let mut store = None;
                    for (body, i) in ids(n, "data-rv-v2-return")? {
                        let t = model.transfers.get(i as usize)?;
                        let at = t.proof.final_at?;
                        if body != b
                            || !t.returned
                            || t.alternative
                            || t.proof.selected_by.is_some()
                            || t.proof.store
                                != Some(PlaceId::local(rustc_middle::mir::RETURN_PLACE))
                            || store.is_some_and(|other| other != at)
                        {
                            return None;
                        }
                        store = Some(at);
                        events.push((
                            self.domain(MarkRef::Operand(at)),
                            Question::ReturnOperand(t.proof.operand),
                        ));
                    }
                } else if n.has_attribute("data-rv-v2-temp") {
                    let keys = ids(n, "data-rv-v2-temp")?;
                    let &[(body, local)] = keys.as_slice() else {
                        return None;
                    };
                    if b != body
                        || !records.is_empty()
                        || n.attribute("data-rv-kind") != Some("arrow")
                    {
                        return None;
                    }
                    let t = model.temporaries.get(&(local as usize))?;
                    if t.local != local as usize || t.iterator {
                        return None;
                    }
                    let at = t.returned_by_call?;
                    let mut d = self.domain(MarkRef::Operand(at));
                    d.witness = MarkWitness::Point(Cut::AfterNormal(at));
                    events.push((
                        d,
                        Question::Temporary(rustc_middle::mir::Local::from_u32(local)),
                    ));
                } else if records.is_empty() && n.attribute("data-rv-kind") == Some("arrow") {
                    let sites = ids(n, "data-rv-site")?;
                    let [(body, i)] = sites.as_slice() else {
                        return None;
                    };
                    if *body != b {
                        return None;
                    }
                    let id = SiteId(*i);
                    if !matches!(
                        model.sites.get(id).origin,
                        SiteOrigin::Structural {
                            what: "fn_entry",
                            effect: None
                        }
                    ) {
                        return None;
                    }
                    events.push((
                        self.domain(MarkRef::DotInput(id)),
                        Question::Entry(subject(model, id)?.clone()),
                    ));
                }
                for (body, i) in records {
                    if b != body {
                        return None;
                    }
                    let rec = model.arrow_records.get(i as usize)?;
                    let (from, to) = match &rec.arrow {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => {
                            (target(from)?, target(to)?)
                        }
                        Arrow::Return { from, .. } => (target(from)?, Target::Return),
                        Arrow::Borrow { lender, holder, .. } => (target(lender)?, target(holder)?),
                        Arrow::Release { .. } => return None, // end belongs to a dot
                    };
                    let operand = rec.effect.as_ref().and_then(|e| match e.slot {
                        EffectSlot::Operand(i) => Some(i),
                        _ => None,
                    });
                    events.push((
                        self.domain(MarkRef::Arrow(ArrowId(i))),
                        Question::Transfer {
                            from,
                            to,
                            operand,
                            call_marker: n.attribute("data-rv-kind") == Some("call"),
                        },
                    ));
                }
            }
            "dot" => {
                if let Some(s) = n.attribute("data-rv-v2") {
                    let tags: Vec<_> = s
                        .split(':')
                        .map(str::parse::<u32>)
                        .collect::<Result<_, _>>()
                        .ok()?;
                    let &[body, branch, arm] = tags.as_slice() else {
                        return None;
                    };
                    if body != b {
                        return None;
                    }
                    let key = (crate::facts::draw_model::BranchId(branch), arm as usize);
                    let map = &model.sites.arm_edges;
                    if let Some(&[edge]) = map.get(&key).map(Vec::as_slice) {
                        if !map.iter().any(|(other, v)| {
                            other.0 == key.0 && *other != key && v.contains(&edge)
                        }) {
                            arm_edge = Some(edge);
                        }
                    }
                }
                let sites = ids(n, "data-rv-site")?;
                // The output sample and a projected move on this dot
                // independently identify the operation and its owner.
                // Ask about that output even on a coalesced mark.
                if let Some(tokens) = n.attribute("data-rv-effect") {
                    for &(body, i) in &sites {
                        if body != b {
                            continue;
                        }
                        let id = SiteId(i);
                        let Some(p) = subject(model, id) else {
                            continue;
                        };
                        let d = self.domain(MarkRef::DotOutput(id));
                        let MarkWitness::Point(Cut::AfterNormal(at)) = d.witness else {
                            continue;
                        };
                        if !tokens.split_whitespace().filter_map(|t|self.effects.get(t)).any(|(e,_)|
                            e.role==EffectKind::Move && e.occurrence.at==at &&
                            matches!(&e.slot, EffectSlot::Place(x) if p!=x && p.contains(x))){continue}
                        self.requests.push(Request {
                            node,
                            domain: d,
                            question: Question::Emptied(p.clone()),
                            folded: vec![Cut::AfterNormal(at)],
                            anchors: vec![],
                            ends: vec![],
                            arm_edge: None,
                            terminal_edge: None,
                            departure: None,
                            after_join: None,
                        });
                    }
                }
                // A scope note can be folded onto a terminal, with
                // no ordinary sample of the destructor. Bind it to
                // the actual column, terminal and exact effect token.
                if sites.iter().all(|&(body, i)| {
                    body == b
                        && matches!(
                            model.sites.get(SiteId(i)).origin,
                            SiteOrigin::Terminal { .. }
                                | SiteOrigin::Derived {
                                    rule: "never_returns",
                                    ..
                                }
                        )
                }) {
                    return self.terminal(node, n, &sites);
                }
                let &(body, i) = sites.first()?;
                if b != body {
                    return None;
                }
                let p = subject(model, SiteId(i))?;
                // A scope note from a sibling column can repeat a
                // terminal already present on this column.
                let terminals: BTreeSet<_> = sites
                    .iter()
                    .filter_map(|&(body, i)| {
                        if body != b || subject(model, SiteId(i))? != p {
                            return None;
                        }
                        match model.sites.get(SiteId(i)).origin {
                            SiteOrigin::Terminal {
                                terminal,
                                point: crate::facts::SegmentPoint::Before(at),
                            } => Some((terminal, at)),
                            _ => None,
                        }
                    })
                    .collect();
                if terminals.len() == 1
                    && sites.iter().all(|&(_, i)| {
                        !matches!(
                            model.sites.get(SiteId(i)).origin,
                            SiteOrigin::Terminal { .. }
                        ) || self.exit_point(SiteId(i)) == Some(terminals.first().unwrap().1)
                    })
                {
                    departure = Some(terminals.first()?.1);
                }
                // Empty bodies often fold entry and exit together.
                // Preserve their distinct observations even on one dot.
                let structural = |id: u32, role: &str| {
                    subject(model, SiteId(id)) == Some(p)
                        && matches!(model.sites.get(SiteId(id)).origin,SiteOrigin::Structural{what,effect:None} if what==role)
                };
                let exit = match sites.as_slice() {
                    [(_, x)] if structural(*x, "fn_exit") => Some((*x, None)),
                    [(_, e), (bb, x)]
                        if *bb == b && structural(*e, "fn_entry") && structural(*x, "fn_exit") =>
                    {
                        Some((*x, Some(*e)))
                    }
                    [(_, x), (bb, e)]
                        if *bb == b && structural(*e, "fn_entry") && structural(*x, "fn_exit") =>
                    {
                        Some((*x, Some(*e)))
                    }
                    _ => None,
                };
                if let Some((exit, entry)) = exit {
                    let d = self.domain(MarkRef::DotInput(SiteId(exit)));
                    if let MarkWitness::Point(Cut::Before(at)) = d.witness {
                        for l in self.facts.loans.iter().filter(|l| {
                            l.source == crate::facts::schema::LoanSource::Caller
                                && l.lender_local == Some(p.local)
                        }) {
                            let end = crate::facts::effects::EffectId {
                                body: model.body_id.clone(),
                                occurrence: crate::facts::schema::Occurrence {
                                    at,
                                    successor: None,
                                    exit: None,
                                },
                                slot: EffectSlot::Loan(crate::facts::effects::LoanId {
                                    body: model.body_id.clone(),
                                    loan: l.loan,
                                    origin: "caller",
                                }),
                                role: EffectKind::BorrowEnd,
                            };
                            if n.attribute("data-rv-effect")
                                == Some(
                                    crate::facts::draw_model::sites::effect_token(&end).as_str(),
                                )
                            {
                                let mut request = Request {
                                    node,
                                    domain: d,
                                    question: Question::Caller(p.clone(), l.loan),
                                    folded: vec![Cut::Before(at)],
                                    anchors: vec![],
                                    ends: vec![],
                                    arm_edge,
                                    terminal_edge,
                                    departure,
                                    after_join,
                                };
                                if let Some(id) = entry {
                                    let domain = self.domain(MarkRef::DotInput(SiteId(id)));
                                    let MarkWitness::Point(Cut::Before(start)) = domain.witness
                                    else {
                                        return None;
                                    };
                                    request.folded.insert(0, Cut::Before(start));
                                    self.requests.push(Request {
                                        domain,
                                        question: Question::Entry(p.clone()),
                                        ..request.clone()
                                    });
                                }
                                self.requests.push(request);
                                return Some(());
                            }
                        }
                    }
                }
                // A renderer exit note may serve several retiring
                // bindings. Accept another participant only if *all*
                // of its terminals are exactly the primary column's
                // terminals. Every effect still contributes a cut.
                let mut group = BTreeSet::new();
                if !terminals.is_empty()
                    && n.attribute("data-rv-v2-local")?.parse::<u32>().ok()? == p.local.as_u32()
                {
                    let mut exits = BTreeMap::<_, BTreeSet<_>>::new();
                    for &(body, i) in &sites {
                        if body != b {
                            return None;
                        }
                        let id = SiteId(i);
                        let place = subject(model, id)?;
                        if let SiteOrigin::Terminal {
                            terminal,
                            point: crate::facts::SegmentPoint::Before(at),
                        } = model.sites.get(id).origin
                        {
                            exits.entry(place).or_default().insert((terminal, at));
                        }
                    }
                    for (place, t) in exits {
                        if t == terminals {
                            group.insert(place);
                        }
                    }
                }
                let folded_exit = sites.iter().any(|&(body, i)| {
                    body == b
                        && matches!(
                            model.sites.get(SiteId(i)).origin,
                            SiteOrigin::Structural {
                                what: "fn_exit",
                                effect: None
                            }
                        )
                });
                let mut join = None;
                let mut unplaced = BTreeSet::new();
                let mut located = BTreeSet::new();
                for &(body, i) in &sites {
                    let id = SiteId(i);
                    if b != body {
                        return None;
                    }
                    let site = model.sites.get(id);
                    let subject = subject(model, id)?;
                    if subject != p && !group.contains(subject) {
                        if matches!(site.origin,SiteOrigin::Terminal{terminal,point:crate::facts::SegmentPoint::Before(at)} if terminals.contains(&(terminal,at)))
                        {
                            continue;
                        }
                        return None;
                    }
                    if subject != p
                        && !matches!(
                            site.origin,
                            SiteOrigin::Terminal { .. }
                                | SiteOrigin::Mir { .. }
                                | SiteOrigin::Effect { .. }
                        )
                    {
                        return None;
                    }
                    match site.origin {
                        SiteOrigin::Effect { effect, .. }
                        | SiteOrigin::Structural {
                            effect: Some(effect),
                            ..
                        } => {
                            let e = &model.effect_ids.get(effect.0 as usize)?.0;
                            if subject != p
                                && !matches!(
                                    e.role,
                                    EffectKind::ScopeEnd
                                        | EffectKind::StorageDead
                                        | EffectKind::HoldEnd
                                        | EffectKind::BorrowEnd
                                )
                            {
                                return None;
                            }
                            if e.role == EffectKind::ScopeEnd && e.occurrence.exit.is_some() {
                                let at = e.occurrence.exit?;
                                if !terminals.iter().any(|&(_, x)| x == at) {
                                    return None;
                                }
                                anchors.extend([Cut::At(at), Cut::At(e.occurrence.at)]);
                                continue;
                            }
                            if matches!(e.role, EffectKind::BorrowEnd | EffectKind::HoldEnd)
                                && e.occurrence.exit.is_some()
                            {
                                // A destructor can be the last user of
                                // a loan on another column. The exit and
                                // the precise outgoing normal edge both
                                // constrain the proposed drop here.
                                let exit = e.occurrence.exit?;
                                if Some(exit) != departure {
                                    return None;
                                }
                                anchors.extend([
                                    Cut::Before(exit),
                                    Cut::OnEdge(e.occurrence.at, e.occurrence.successor?),
                                ]);
                                continue;
                            }
                            if subject != p {
                                let (_, cuts) = self
                                    .effects
                                    .get(&crate::facts::draw_model::sites::effect_token(e))?;
                                anchors.extend(cuts);
                                // A sibling contributes no free-standing
                                // claim. Loan endpoints below also need
                                // the precise coalesced effect token.
                                continue;
                            }
                            let k = self.loan(e);
                            let source = match (e.role, &e.slot) {
                                (EffectKind::Move | EffectKind::Copy, EffectSlot::Place(src))
                                    if p.contains(src) =>
                                {
                                    Some(SourceSlot::Place(src.clone()))
                                }
                                (EffectKind::Move | EffectKind::Copy, EffectSlot::Operand(i)) => {
                                    Some(SourceSlot::Operand(*i))
                                }
                                _ => None,
                            };
                            let mut d = self.domain(MarkRef::DotEffect(id));
                            if matches!(e.role, EffectKind::Drop | EffectKind::TempDrop) {
                                let exit = e.occurrence.exit;
                                // An exit selects a particular traversal of
                                // the destructor. The normal claims API does
                                // not collapse this pair into a point. Keep
                                // both and require a unique run between them.
                                if let Some(a) = exit {
                                    if e.occurrence.successor.is_some() {
                                        return None;
                                    }
                                    d.witness = MarkWitness::Point(Cut::At(e.occurrence.at));
                                    anchors.push(Cut::At(a));
                                }
                                events.push((
                                    d,
                                    Question::Destruction {
                                        place: p.clone(),
                                        temporary: e.role == EffectKind::TempDrop,
                                        exit,
                                    },
                                ));
                            } else {
                                // The last copy of a reference parameter may stage
                                // an operand. Its consumer can end this use even
                                // when the folded exit has no effect of its own.
                                if folded_exit && e.role == EffectKind::Copy && source.is_some() {
                                    for l in self.facts.loans.iter().filter(|l| {
                                        l.source == crate::facts::schema::LoanSource::Caller
                                            && l.lender_local == Some(p.local)
                                    }) {
                                        events.push((
                                            d.clone(),
                                            Question::CallerCopy(p.clone(), l.loan),
                                        ));
                                    }
                                }
                                events.push((d, Question::Change(p.clone(), k, source)));
                            }
                        }
                        SiteOrigin::Derived {
                            rule: "loop_exit_join",
                            ..
                        } => {
                            let mut d = self.domain(MarkRef::DotInput(id));
                            if let MarkWitness::Point(Cut::AfterNormal(anchor)) = d.witness {
                                d.mark = MarkRef::JoinSummary(id);
                                self.requests.push(Request {
                                    node,
                                    domain: d,
                                    question: Question::ExitJoin(p.clone(), anchor),
                                    folded: vec![],
                                    anchors: vec![],
                                    ends: vec![],
                                    arm_edge: None,
                                    terminal_edge: None,
                                    departure: None,
                                    after_join: None,
                                });
                            }
                        }
                        SiteOrigin::Structural {
                            what: "fn_entry",
                            effect: None,
                        } => {
                            events.push((
                                self.domain(MarkRef::DotInput(id)),
                                Question::Entry(p.clone()),
                            ));
                        }
                        SiteOrigin::Control {
                            branch,
                            role: role @ ("join" | "entry_join"),
                            point: Some(crate::facts::SegmentPoint::Before(at)),
                        } => {
                            if let Some(key) = branch {
                                located.insert((key, role));
                            }
                            let mut d = self.domain(MarkRef::DotInput(id));
                            d.mark = MarkRef::JoinSummary(id);
                            d.witness = MarkWitness::Point(Cut::Before(at));
                            if join
                                .as_ref()
                                .is_some_and(|x: &Domain| x.witness != d.witness)
                            {
                                return None;
                            }
                            join = Some(d);
                        }
                        // A fork or an adjacent MIR sample folded into a
                        // dot must be on the same run as its effects.
                        SiteOrigin::Mir { point, .. }
                        | SiteOrigin::Terminal { point, .. }
                        | SiteOrigin::Point { point, .. }
                        | SiteOrigin::Control {
                            point: Some(point), ..
                        } => {
                            use crate::facts::SegmentPoint::*;
                            let cut = match point {
                                Before(a) => Cut::Before(a),
                                After(a) => Cut::AfterNormal(a),
                                Edge { from, to } => Cut::OnEdge(from, to),
                            };
                            if !anchors.contains(&cut) {
                                anchors.push(cut)
                            }
                        }
                        SiteOrigin::Control {
                            point: None,
                            branch: Some(key),
                            role,
                        } => {
                            if role=="join" && !sites.iter().any(|&(_,j)|
                                matches!(model.sites.get(SiteId(j)).origin,SiteOrigin::Control{branch:Some(k),role:"join",point:Some(_)} if k==key)){
                                let edges=model.sites.arm_edges.iter().filter(|((k,_),_)|*k==key).flat_map(|(_,v)|v.iter().copied()).collect();
                                self.requests.push(Request{node,domain:self.domain(MarkRef::JoinSummary(id)),question:Question::Meet(p.clone(),edges),
                                    folded:vec![],anchors:vec![],ends:vec![],arm_edge:None,terminal_edge:None,departure:None,after_join:None});
                            }
                            unplaced.insert((key, role));
                        }
                        SiteOrigin::Control { point: None, .. } => return None,
                        _ => {}
                    }
                }
                if let Some(d) = join {
                    // A join describes its incoming states only. A dot
                    // can also carry a replacement on the common suffix.
                    // Keep the join independent of any one predecessor.
                    let MarkWitness::Point(Cut::Before(at)) = d.witness else {
                        return None;
                    };
                    self.requests.push(Request {
                        node,
                        domain: d,
                        question: Question::Join(p.clone()),
                        folded: vec![Cut::Before(at)],
                        anchors: vec![],
                        ends: vec![],
                        arm_edge: None,
                        terminal_edge: None,
                        departure: None,
                        after_join: None,
                    });
                    after_join = Some(JoinInput::Point(at));
                    anchors.push(Cut::Before(at));
                }
                // A second copy of the very same control anchor may
                // lack a sample. A different, unresolved control role
                // cannot select any further operation on the mark.
                for &(branch, role) in unplaced.difference(&located) {
                    // All mapped arms must begin at the same split.
                    if !matches!(role, "fork" | "join") {
                        return None;
                    }
                    let splits: BTreeSet<_> = model
                        .sites
                        .arm_edges
                        .iter()
                        .filter(|((key, _), _)| *key == branch)
                        .flat_map(|(_, edges)| edges.iter().map(|&(a, _)| a))
                        .collect();
                    if splits.len() != 1 {
                        return None;
                    }
                    let split = *splits.first()?;
                    if role == "join" {
                        if after_join.is_some() || departure.is_some() || arm_edge.is_some() {
                            return None;
                        }
                        after_join = Some(JoinInput::Split(split));
                    } else {
                        anchors.push(Cut::Before(split));
                    }
                }
                {
                    // A folded note can add an effect without an extra
                    // sample site. Resolve its complete opaque identity.
                    // A token can constrain a home but never prove text.
                    for key in n
                        .attribute("data-rv-effect")
                        .unwrap_or("")
                        .split_whitespace()
                    {
                        let &(e, ref cuts) = self.effects.get(key)?;
                        for cut in cuts {
                            if !anchors.contains(cut) {
                                anchors.push(*cut)
                            }
                        }
                        if let (
                            [Cut::At(exit), Cut::At(at)],
                            EffectKind::Drop | EffectKind::TempDrop,
                            EffectSlot::Place(id),
                        ) = (cuts.as_slice(), e.role, &e.slot)
                        {
                            // The terminal may be the only site for a
                            // folded destructor. Reject a sibling's or
                            // another terminal's drop on this column.
                            if terminals.iter().any(|&(_, x)| x == *exit) && id == p {
                                let mut d = self.domain(MarkRef::Operand(*at));
                                d.witness = MarkWitness::Point(Cut::At(*at));
                                events.push((
                                    d,
                                    Question::Destruction {
                                        place: p.clone(),
                                        temporary: e.role == EffectKind::TempDrop,
                                        exit: Some(*exit),
                                    },
                                ));
                            }
                        }
                        // An effect carried by a folded clause need not
                        // have won the sample site for the column. Keep
                        // its full occurrence instead of substituting the
                        // sample's loan, reordering it or losing it.
                        let [cut] = cuts.as_slice() else { continue };
                        // A series of assignments on one dot can keep
                        // just the Init sites and the actual drop IDs.
                        // Recover every destructor on the same column.
                        // Never invent an intervening occurrence.
                        if let (
                            EffectKind::Drop | EffectKind::TempDrop,
                            EffectSlot::Place(id),
                            Cut::At(at),
                        ) = (e.role, &e.slot, *cut)
                        {
                            if id == p
                                && e.occurrence.exit.is_none()
                                && !events.iter().any(|(d, q)| {
                                    d.witness == MarkWitness::Point(*cut)
                                        && matches!(q,Question::Destruction{place,..} if place==id)
                                })
                            {
                                let mut d = self.domain(MarkRef::Operand(at));
                                d.witness = MarkWitness::Point(*cut);
                                events.push((
                                    d,
                                    Question::Destruction {
                                        place: id.clone(),
                                        temporary: e.role == EffectKind::TempDrop,
                                        exit: None,
                                    },
                                ));
                            }
                        }
                        if let (EffectKind::Drop, EffectSlot::Place(id), Cut::At(at)) =
                            (e.role, &e.slot, *cut)
                        {
                            if p.contains(id)
                                && p.projection.is_empty()
                                && matches!(
                                    id.projection[..],
                                    [
                                        crate::facts::EndProjection::Downcast(_),
                                        crate::facts::EndProjection::Field(_)
                                    ]
                                )
                            {
                                let mut d = self.domain(MarkRef::Operand(at));
                                d.witness = MarkWitness::Point(*cut);
                                events.push((
                                    d,
                                    Question::Destruction {
                                        place: id.clone(),
                                        temporary: false,
                                        exit: None,
                                    },
                                ));
                            }
                            if p.contains(id)
                                && p != id
                                && id.projection == [crate::facts::EndProjection::Deref]
                            {
                                let mut d = self.domain(MarkRef::Operand(at));
                                d.witness = MarkWitness::Point(*cut);
                                events.push((
                                    d,
                                    Question::ReplaceThrough {
                                        column: p.clone(),
                                        place: id.clone(),
                                    },
                                ));
                            }
                            continue;
                        }
                        if let (EffectKind::TempDrop, EffectSlot::Place(guard), Cut::At(at)) =
                            (e.role, &e.slot, *cut)
                        {
                            if guard != p {
                                let mut d = self.domain(MarkRef::Operand(at));
                                d.witness = MarkWitness::Point(*cut);
                                events.push((
                                    d,
                                    Question::GuardDrop {
                                        column: p.clone(),
                                        guard: guard.clone(),
                                    },
                                ));
                            }
                            continue;
                        }
                        let EffectSlot::Loan(id) = &e.slot else {
                            continue;
                        };
                        let who = if matches!(e.role, EffectKind::HoldEnd | EffectKind::BorrowEnd) {
                            let local = self
                                .facts
                                .loans
                                .iter()
                                .find(|l| l.loan == id.loan)
                                .and_then(|l| l.lender_local);
                            group
                                .iter()
                                .copied()
                                .find(|q| q.projection.is_empty() && Some(q.local) == local)
                                .unwrap_or(p)
                        } else {
                            p
                        };
                        let question = if let Some(k) = self.loan(e) {
                            Question::Change(who.clone(), Some(k), None)
                        } else if id.origin == "caller"
                            && matches!(e.role, EffectKind::HoldEnd | EffectKind::BorrowEnd)
                        {
                            let Some(local) = self
                                .facts
                                .loans
                                .iter()
                                .find(|l| l.loan == id.loan)
                                .and_then(|l| l.lender_local)
                            else {
                                continue;
                            };
                            if who.local == local {
                                Question::Caller(who.clone(), id.loan)
                            } else {
                                Question::CallerAlias {
                                    parameter: PlaceId::local(local),
                                    alias: who.clone(),
                                    slot: id.loan,
                                }
                            }
                        } else {
                            continue;
                        };
                        let mut d = self.domain(MarkRef::Operand(e.occurrence.at));
                        d.witness = match *cut {
                            Cut::OnEdge(a, z) => MarkWitness::Edge(a, z),
                            point => MarkWitness::Point(point),
                        };
                        if !events.iter().any(|(other,q)| other.witness == d.witness
                            && matches!((q, &question),
                            (Question::Change(x, Some(a), _), Question::Change(y, Some(b), _)) if a.slot == b.slot && x==y)) {
                            events.push((d,question));
                        }
                    }
                }
                // A shared exit may have no separate branch lane. Its
                // incoming edge is only a proposal. The checker must
                // still prove unique entry, exclusive tails, and every
                // other site after this edge.
                if arm_edge.is_none() && !group.is_empty() {
                    let edges: BTreeSet<_> = events
                        .iter()
                        .filter_map(|(d, _)| match d.witness {
                            MarkWitness::Edge(a, z)
                                if a.block != z.block
                                    && terminals.iter().any(|&(_, x)| x.block == z.block) =>
                            {
                                Some((a, z))
                            }
                            _ => None,
                        })
                        .collect();
                    if edges.len() == 1 {
                        terminal_edge = edges.first().copied();
                    }
                }
            }
            "line" | "branch_line" => {
                // A hollow stroke's sides, bevels and hover polygon
                // describe one segment. Print once on its hit target.
                if n.has_attribute("data-rv-part") {
                    return None;
                }
                let (a, z) = (ids(n, "data-rv-from-site")?, ids(n, "data-rv-to-site")?);
                // A loop latch can end at a brace with no outgoing
                // drawing site. Request only the input identity. A
                // permission needs a separate compiler cut at the end
                // of the body, not an invented second endpoint.
                if let ([(owner, from)], []) = (a.as_slice(), z.as_slice()) {
                    if *owner == b && n.attribute("data-rv-rule") == Some("latch")
                        && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                    {
                        let site=SiteId(*from);
                        let p=subject(model,site)?.clone();
                        self.requests.push(Request{node,domain:self.domain(MarkRef::JoinSummary(site)),
                            question:Question::Access(p),folded:vec![],anchors:vec![],
                            ends:vec![],arm_edge:None,terminal_edge:None,departure:None,after_join:None});
                        return Some(());
                    }
                }
                let ([(x, i)], [(y, j)]) = (a.as_slice(), z.as_slice()) else {
                    return None;
                };
                if *x != b || *y != b {
                    return None;
                }
                let (from, to) = (SiteId(*i), SiteId(*j));
                let p = subject(model, from)?;
                if subject(model, to)? != p {
                    return None;
                }
                let d = if let Some(&Some(lane)) = self.spans.get(&(from, to)) {
                    self.domain(MarkRef::Stroke { lane, from, to })
                } else {
                    self.domain(MarkRef::Piece { from, to })
                };
                if matches!(&d.witness,MarkWitness::Union(ws) if ws.is_empty()) {
                    // A lane might split at a different point from the
                    // visible segment. Query the stronger, unfiltered
                    // invariant between the actual physical endpoints.
                    let end = claims::endpoints(model, to, 0, View::Borrowck)?;
                    let mut piece = self.domain(MarkRef::Piece { from, to });
                    piece.window = Window::Throughout;
                    let begin =
                        claims::endpoints(model, from, 2, View::Borrowck).unwrap_or_default();
                    let question = if begin.is_empty() {
                        let SiteOrigin::Control {
                            branch: Some(key),
                            role,
                            point: None,
                        } = model.sites.get(from).origin
                        else {
                            return None;
                        };
                        let edges = model
                            .sites
                            .arm_edges
                            .iter()
                            .filter(|((k, i), _)| {
                                *k == key
                                    && (role == "join"
                                        || role == "entry_join"
                                            && n.attribute("data-rv-leg").is_some_and(|s| {
                                                s.split('/')
                                                    .any(|pair| pair == format!("{key}.{i}"))
                                            }))
                            })
                            .flat_map(|(_, v)| v.iter().copied())
                            .collect();
                        Question::MergedAccess(p.clone(), edges)
                    } else {
                        Question::Access(p.clone())
                    };
                    piece.witness = MarkWitness::Span {
                        from: begin,
                        to: end,
                    };
                    events.push((piece, question));
                } else {
                    // A zero-length run has a punctual domain. Its single
                    // state is checked as such, never stretched to a span.
                    events.push((d, Question::Access(p.clone())));
                }
            }
            _ => return None,
        }
        let mut folded = vec![];
        for (d, q) in &events {
            if matches!(q, Question::Access(_) | Question::MergedAccess(..)) {
                continue;
            }
            let cut = match d.witness {
                MarkWitness::Point(c) => c,
                MarkWitness::Edge(a, b) => Cut::OnEdge(a, b),
                _ => return None,
            };
            if !folded.contains(&cut) {
                folded.push(cut)
            }
        }
        let mut exits = BTreeMap::<_, BTreeSet<_>>::new();
        for (d, q) in &events {
            if let MarkWitness::Edge(a, z) = d.witness {
                let slot = match q {
                    Question::Change(_, Some(k), _) => k.slot,
                    Question::Caller(_, slot) => *slot,
                    _ => continue,
                };
                exits.entry(slot).or_default().insert((a, z));
            }
        }
        for (domain, question) in events {
            let ends = match &question {
                Question::Change(_, Some(k), _) => {
                    exits.get(&k.slot).into_iter().flatten().copied().collect()
                }
                Question::Caller(_, slot) => {
                    exits.get(slot).into_iter().flatten().copied().collect()
                }
                _ => vec![],
            };
            self.requests.push(Request {
                node,
                domain,
                question,
                ends,
                arm_edge,
                terminal_edge,
                departure,
                after_join,
                folded: folded.clone(),
                anchors: anchors.clone(),
            });
        }
        Some(())
    }
}

// The contract also covers drops in checked bodies with no lane
// model. Request the original NLL places, never a display column
// borrowed from some other function.
pub(super) fn detached(
    f: &BodyFacts,
    visible: &[rustc_hir::def_id::LocalDefId],
) -> Option<Unplaced> {
    let mut drops = vec![];
    let mut retained = BTreeSet::new();
    for row in &f.rows {
        for e in &row.facts {
            let o = e.occurrence;
            if o.exit.is_some() || o.successor.is_some() {
                continue;
            }
            let crate::facts::Fact::Drop { how, .. } = &e.fact else {
                continue;
            };
            if *how == crate::facts::DropHow::NothingToDrop {
                continue;
            }
            let Some(p) = e.place.clone() else { continue };
            if retained.insert((o.at, p.clone())) {
                drops.push((p, o.at, None, false, row.line, None));
            }
        }
    }
    if drops.is_empty() {
        return None;
    }
    let start = rustc_middle::mir::START_BLOCK.start_location();
    let base = Domain {
        body: crate::facts::effects::BodyId::new(f.def_id, f.func.clone()),
        mark: MarkRef::Operand(start),
        view: View::Borrowck,
        window: Window::At,
        witness: MarkWitness::Point(Cut::Before(start)),
    };
    Some(Unplaced {
        references:f.reference_limits.clone(),
        base,
        entry: f.first_line,
        detached: Some(visible.to_vec()),
        retained,
        drops,
        params: Default::default(),
        calls: Default::default(),
        uses: Default::default(),
        events: vec![],
        portions: vec![],
        successes: vec![],
        transports: false,
    })
}
