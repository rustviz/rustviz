//! The sole adapter for drawing identities. Never parse a label or
//! reverse engineer an arrow from its apparent ends.
use super::*;
use crate::facts::draw_model::{
    sites::SiteOrigin, Arrow, BodyModel, EffectKind, EffectSlot, Endpoint,
};
use claims::{ArrowId, LaneId, SiteId};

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
    pub facts: &'a BodyFacts,
    issues: BTreeMap<usize, BTreeSet<Location>>,
    effects: BTreeMap<String, (usize, Vec<Cut>)>,
    spans: BTreeMap<(SiteId, SiteId), Option<LaneId>>,
    pub requests: Vec<Request>,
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
        for (i, (e, _)) in model.effect_ids.iter().enumerate() {
            let occ = &e.occurrence;
            let token = crate::facts::draw_model::sites::effect_token(e);
            let (_, cuts) = effects.entry(token).or_insert_with(|| (i, Vec::new()));
            if let Some(exit) = occ.exit {
                cuts.push(Cut::At(exit));
            }
            cuts.push(
                occ.successor
                    .map_or(Cut::At(occ.at), |b| Cut::OnEdge(occ.at, b)),
            );
            if let (EffectKind::Borrow, EffectSlot::Loan(id)) = (e.role, &e.slot) {
                issues.entry(id.loan).or_default().insert(e.occurrence.at);
            }
        }
        Self {
            model,
            facts,
            spans,
            issues,
            effects,
            requests: vec![],
        }
    }
    fn domain(&self, mark: MarkRef) -> Domain {
        let window = if matches!(mark, MarkRef::Stroke { .. }) {
            Window::Throughout
        } else {
            Window::At
        };
        claims::domain(self.facts, self.model, mark, View::Borrowck, window)
    }
    fn terminal(
        &mut self,
        node: usize,
        n: roxmltree::Node<'_, '_>,
        sites: &[(u32, u32)],
    ) -> Option<()> {
        let model = self.model;
        let local = n.attribute("data-rv-v2-local")?.parse::<u32>().ok()?;
        let mut terminal = None;
        let mut places = BTreeSet::new();
        for &(_, i) in sites {
            let site = SiteId(i);
            let SiteOrigin::Terminal {
                point: crate::facts::SegmentPoint::Before(at),
                ..
            } = model.sites.get(site).origin
            else {
                return None;
            };
            if terminal.replace(at).is_some_and(|x| x != at) {
                return None;
            }
            if let Some(p) = subject(model, site).filter(|p| p.local.as_u32() == local) {
                places.insert(p);
            }
        }
        let exit = terminal?;
        if places.len() != 1 {
            return None;
        }
        let p = *places.first()?;
        let mut events = vec![];
        let mut folded = vec![];
        for token in n.attribute("data-rv-effect")?.split_whitespace() {
            let (idx, cuts) = self.effects.get(token)?;
            let [Cut::At(x), Cut::At(at)] = cuts.as_slice() else {
                return None;
            };
            if *x != exit {
                return None;
            }
            if !folded.contains(&Cut::At(*at)) {
                folded.push(Cut::At(*at));
            }
            let (e, _) = model.effect_ids.get(*idx)?;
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
                arm_edge: None,
                after_join: None,
                folded: folded.clone(),
                anchors: vec![Cut::Before(exit)],
            });
        }
        Some(())
    }
    pub fn ask(&mut self, node: usize, n: roxmltree::Node<'_, '_>) -> Option<()> {
        let model = self.model;
        let b = model.body_id.def_index();
        let mut events = vec![];
        let mut anchors = vec![];
        let mut arm_edge = None;
        let mut after_join = None;
        match n.attribute("data-rv-kind")? {
            "arrow" | "call" => {
                let records = ids(n, "data-rv-v2")?;
                if records.is_empty() && n.attribute("data-rv-kind") == Some("arrow") {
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
                        Question::Transfer { from, to, operand },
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
                // A scope note can be folded onto a terminal, with
                // no ordinary sample of the destructor. Bind it to
                // the actual column, terminal and exact effect token.
                if sites.iter().all(|&(body, i)| {
                    body == b
                        && matches!(
                            model.sites.get(SiteId(i)).origin,
                            SiteOrigin::Terminal { .. }
                        )
                }) {
                    return self.terminal(node, n, &sites);
                }
                let &(body, i) = sites.first()?;
                if b != body {
                    return None;
                }
                let p = subject(model, SiteId(i))?;
                let mut join = None;
                let mut unplaced = BTreeSet::new();
                let mut located = BTreeSet::new();
                for (body, i) in sites {
                    let id = SiteId(i);
                    if b != body || subject(model, id)? != p {
                        return None;
                    }
                    let site = model.sites.get(id);
                    match site.origin {
                        SiteOrigin::Effect { effect, .. }
                        | SiteOrigin::Structural {
                            effect: Some(effect),
                            ..
                        } => {
                            let e = &model.effect_ids.get(effect.0 as usize)?.0;
                            let k = match &e.slot {
                                EffectSlot::Loan(id)
                                    if id.origin == "borrowck"
                                        && matches!(
                                            e.role,
                                            EffectKind::Borrow | EffectKind::BorrowEnd
                                        ) =>
                                {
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
                                _ => None,
                            };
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
                                events.push((d, Question::Change(p.clone(), k, source)));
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
                        arm_edge: None,
                        after_join: None,
                    });
                    after_join = Some(at);
                    anchors.push(Cut::Before(at));
                }
                // A second copy of the very same control anchor may
                // lack a sample. A different, unresolved control role
                // cannot select any further operation on the mark.
                if !unplaced.is_subset(&located) {
                    return None;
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
                        for cut in &self.effects.get(key)?.1 {
                            if !anchors.contains(cut) {
                                anchors.push(*cut)
                            }
                        }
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
                let lane = (*self.spans.get(&(from, to))?)?;
                let d = self.domain(MarkRef::Stroke { lane, from, to });
                if d.window != Window::Throughout {
                    return None;
                }
                events.push((d, Question::Access(p.clone())));
            }
            _ => return None,
        }
        let mut folded = vec![];
        for (d, q) in &events {
            if matches!(q, Question::Access(_)) {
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
        for (domain, question) in events {
            self.requests.push(Request {
                node,
                domain,
                question,
                arm_edge,
                after_join,
                folded: folded.clone(),
                anchors: anchors.clone(),
            });
        }
        Some(())
    }
}
