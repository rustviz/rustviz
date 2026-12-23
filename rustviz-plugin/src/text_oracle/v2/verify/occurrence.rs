//! A physical dot can host several different occurrences. This pass
//! handles an individually tagged change, never a state inferred from
//! co-location. The key is a compiler point (edge for a region exit),
//! its operation, and the full projected participant. The producer
//! doesn't get to select a convenient neighbouring read or region.
use super::*;

#[derive(Default)]
struct Spoken {
    issues: BTreeSet<Location>,
    ends: BTreeSet<(String, Location, Location)>,
    callers: BTreeSet<(usize, Location, Option<Location>)>,
    drops: BTreeSet<(PlaceId, Location, Option<(u32, u32)>)>,
    reads: BTreeSet<(PlaceId, Location, usize)>,
    activations: BTreeSet<(String, Location)>,
}
impl Spoken {
    fn record(&mut self, p: &Proven) {
        let ws = match &p.domain.witness {
            MarkWitness::Union(ws) => ws.as_slice(),
            w => std::slice::from_ref(w),
        };
        for (i, w) in ws.iter().enumerate() {
            let (at, to) = match *w {
                MarkWitness::Edge(a, b) => (a, Some(b)),
                MarkWitness::Point(c) => (origin(c), None),
                _ => continue,
            };
            match &p.fact {
                Fact::Borrow { usage, .. } => {
                    self.issues.insert(at);
                    if let Some(
                        BorrowUse::Argument {
                            second: Some(q), ..
                        }
                        | BorrowUse::Return {
                            second: Some(q), ..
                        },
                    ) = usage
                    {
                        self.issues.insert(q.at);
                    }
                }
                Fact::Reserve { .. } => {
                    self.issues.insert(at);
                }
                Fact::Activate { loan, .. } => {
                    self.activations.insert((loan.issue.clone(), at));
                }
                Fact::Duration { loan, .. } => {
                    if let Some(b) = to {
                        self.ends.insert((loan.issue.clone(), at, b));
                    }
                }
                Fact::End {
                    loan, secondary, ..
                } => {
                    if let Some(b) = to {
                        let l = p
                            .both
                            .as_ref()
                            .filter(|_| i == 1)
                            .map_or(loan, |x| &x.second);
                        self.ends.insert((l.issue.clone(), at, b));
                        if let Some(q) = secondary {
                            self.ends.insert((format!("{:?}", q.site.at), at, b));
                        }
                    }
                }
                Fact::CallerBoundary { slot, boundary, .. } => {
                    self.callers.insert((*slot, at, to));
                    if let Boundary::ThroughTry(f) = boundary {
                        self.ends.insert((f.reborrow.issue.clone(), f.end, f.after));
                        self.callers.insert((*slot, f.end, Some(f.after)));
                    }
                }
                Fact::Drop { place, exit, .. } => {
                    self.drops.insert((place.id.clone(), at, *exit));
                }
                Fact::Copy {
                    source, operand, ..
                }
                | Fact::Move {
                    source, operand, ..
                } => {
                    self.reads.insert((source.id.clone(), at, *operand));
                }
                Fact::PartTaken { temporary:true, part, .. } => {
                    // This proof requires a single Move operand of a
                    // Use assignment. Preserve a different occurrence.
                    self.reads.insert((part.id.clone(), at, 0));
                }
                _ => (),
            }
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A diverging call has no normal destination. Its cleanup is
    // absent from the normal-flow graph. Check that exact unwind
    // successor in borrowck MIR, plus continuity and the loss of the
    // same region there. Never infer that the callee must unwind.
    fn unwind_end(&self, issue: Location, loan: &Loan, at: Location, to: Location) -> bool {
        if !self.diverging(at, to)
            || !self.reachable.contains(&at)
            || !self.reachable.contains(&issue)
            || !self.live_since(issue, loan.index, loan.region, at)
            || !self
                .raw
                .regions
                .get(&loan.region)
                .is_some_and(|r| !r.contains(&loc(to)))
        {
            return false;
        }
        if let Some(i) = loan.index {
            let Some((&start, data)) = self.bwf.borrow_set.location_map().get_index(i) else {
                return false;
            };
            if start != issue || data.region().as_u32() != loan.region {
                return false;
            }
            if matches!(
                data.kind(),
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow
                }
            ) {
                let TwoPhaseActivation::ActivatedAt(cut) = data.activation_location() else {
                    return false;
                };
                if self.run(cut, at).is_none() {
                    return false;
                }
            }
        }
        true
    }

    fn unwind_boundary(
        &mut self,
        event: &Proposal,
        at: Location,
        to: Location,
    ) -> Option<(Fact, Named, String)> {
        let cleanup = format!("{to:?}");
        match &event.kind {
            Candidate::Loan(site) => {
                let start = site.issue?;
                let loan = self.occurrence_loan(*site)?;
                if !self.unwind_end(start, &loan, at, to) {
                    return None;
                }
                let subject = loan.via.as_ref().map_or(&loan.source, |v| &v.base).clone();
                let ev = format!(
                    "loan {start:?}, region '?{} leaves on cleanup {at:?} -> {to:?}",
                    loan.region
                );
                let fact = Fact::End {
                    loan,
                    returning: None,
                    link: Some(EndLink::Unwind { cleanup }),
                    possible: None,
                    purpose: None,
                    guard_end: None,
                    secondary: None,
                    operand: None,
                };
                Some((fact, subject, ev))
            }
            Candidate::Caller(slot, p) => {
                let holder = self.incoming(p, *slot)?;
                if self.definitions.contains_key(&p.local) || !self.dead_on_entry(to, p.local) {
                    return None;
                }
                let issue=self.reachable.iter().copied().find(|&a|{
                    matches!(self.assignment(a),Some((_,Rvalue::Ref(_,_,q))) if q.local==p.local &&
                        (q.projection.is_empty() || q.projection.first()==Some(&ProjectionElem::Deref))) &&
                        self.at_issue(a).is_some_and(|loan|self.unwind_end(a,&loan,at,to))
                })?;
                let boundary = Boundary::Unwind {
                    cleanup,
                    issue: format!("{issue:?}"),
                };
                let ev = format!(
                    "parameter {:?}, borrow {issue:?} leaves at {at:?}, dead at {to:?}",
                    p.local
                );
                Some((
                    Fact::CallerBoundary {
                        holder: holder.clone(),
                        slot: *slot,
                        boundary,
                    },
                    holder,
                    ev,
                ))
            }
            _ => None,
        }
    }

    // D53 asks separately about a co-binding. Prove the two
    // concurrent observations without assuming one caused the other:
    // the same loan exits, and the reference just stored in this
    // binding is dead immediately after its assignment. Do not infer
    // non-use from a leading underscore or an absent drawn read.
    // A co-holder has to carry this particular loan. Merely being
    // unused at the point where some loan dies proves no connection.
    // Replay the loan from its exact rustc issuing point and match an
    // origin that would be made live by using the proposed holder.
    fn stores_loan(&self, issue: Location, loan: &Loan, local: Local, store: Location) -> Option<()> {
        use polonius_engine::{Algorithm, Output};
        use rustc_borrowck::consumers::BorrowIndex;
        let table = self.bwf.location_table.as_ref()?;
        let mut facts = crate::loan_flow::in_full(self.bwf.input_facts.as_ref()?);
        let token = if let Some(id) = loan.index {
            let token = BorrowIndex::from_usize(id);
            facts.loan_issued_at.iter().find(|&&(r,k,pt)|
                k == token && r.as_u32() == loan.region && table.to_location(pt)==issue)?;
            token
        } else {
            let (_,Rvalue::Ref(r,_,_))=self.assignment(issue)? else {return None};
            let ty::ReVar(vid)=r.kind() else {return None};
            let token=BorrowIndex::from_usize(self.bwf.borrow_set.location_map().len() + facts.placeholder.len());
            facts.loan_issued_at.push((vid.into(),token,table.mid_index(issue)));
            token
        };
        let check=table.start_index(store.successor_within_block());
        facts.var_used_at.push((local,check));
        let output=Output::compute(&facts,Algorithm::Naive,true);
        let contains=output.origin_contains_loan_at.get(&check)?;
        facts.use_of_var_derefs_origin.iter().find(|&&(l,r)|
            l==local && contains.get(&r).is_some_and(|set|set.contains(&token)))?;
        Some(())
    }

    fn unused_holder(
        &mut self,
        site: LoanSite,
        at: Location,
        to: Location,
        id: &PlaceId,
    ) -> Option<(Fact, String, Location)> {
        let local = id.local;
        if !id.projection.is_empty()
            || self.exposed.contains(&local)
            || to != at.successor_within_block()
            || !self.real_edge(at, to)
        {
            return None;
        }
        let (issue, loan) = self.issued(site)?;
        if !self.ends(issue, &loan, at, to) {
            return None;
        }
        let holder = self.named(Place::from(local))?;
        let store = (0..at.statement_index)
            .rev()
            .map(|statement_index| Location {
                block: at.block,
                statement_index,
            })
            .find(|&a| {
                self.assignment(a)
                    .is_some_and(|(dst, _)| dst.as_local() == Some(local))
            })?;
        let captured = match &self.assignment(store)?.1 {
            Rvalue::Aggregate(k,ops) if matches!(**k,AggregateKind::Closure(..)) && !ops.is_empty() => true,
            _ if self.mir.local_decls[local].ty.is_ref() => false,
            _ => return None,
        };
        self.stores_loan(issue,&loan,local,store)?;
        let after = store.successor_within_block();
        // FakeRead(ForLet) checks the binding without consuming the
        // reference. There must be no real use up to the cut and no
        // liveness after it.
        if !self.dead_on_entry(to, local) || !self.live_since(issue, loan.index, loan.region, store)
        {
            return None;
        }
        // Exclude storage reuse, including a second store at the boundary.
        for i in after.statement_index..=at.statement_index {
            let pos = Location {
                block: at.block,
                statement_index: i,
            };
            let step = self.raw.mir.steps.get(&loc(pos))?;
            if matches!(&self.mir[at.block].statements.get(i)?.kind,
                StatementKind::FakeRead(r) if matches!(r.0,FakeReadCause::ForLet(None)) && r.1.as_local()==Some(local))
            {
                continue;
            }
            if step.defs.contains(&local.as_u32())
                || step.uses.contains(&local.as_u32())
                || matches!(self.mir[at.block].statements.get(i)?.kind,
                    StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==local)
            {
                return None;
            }
        }
        let place = holder.name.clone();
        let link = Some(EndLink::Unused {
            captured,
            holder,
            store: format!("{store:?}"),
        });
        let fact = Fact::End {
            loan,
            returning: None,
            link,
            possible: None,
            purpose: None,
            guard_end: None,
            secondary: None,
            operand: None,
        };
        Some((fact, place, store))
    }

    // Before allocating any new geometry, reconstruct the exact
    // subject from the native operation. Only unmatched occurrences
    // can ask for additional space. Run the same proofs on a proposed
    // mark as on a physical one.
    pub(super) fn propose(
        &mut self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
        out: &mut Vec<Proven>,
    ) {
        let mut spoken = Spoken::default();
        let mut patterns = vec![];
        for p in out.iter() {
            spoken.record(p);
            if let Fact::Parameter {
                dest,
                part: Some(_),
                ..
            } = &p.fact
            {
                patterns.push((dest.id.clone(), p.domain.witness.clone()));
            }
        }
        let body = w.base.body.def_index();
        let mut unanswered = vec![];
        for event in &w.events {
            let domain = event.domain.clone();
            if let MarkWitness::Edge(a, b) = domain.witness {
                if self.diverging(a, b) {
                    // A prior union proof may already cover cleanup.
                    match &event.kind {
                        Candidate::Loan(site)
                            if site.issue.is_some_and(|x| {
                                spoken.ends.contains(&(format!("{x:?}"), a, b))
                            }) =>
                        {
                            continue
                        }
                        Candidate::Caller(slot, _)
                            if spoken.callers.contains(&(*slot, a, Some(b))) =>
                        {
                            continue
                        }
                        _ => (),
                    }
                    let Some((fact, subject, ev)) =
                        self.unwind_boundary(event, a, b).or_else(||{
                            let Candidate::Loan(site)=&event.kind else {return None};
                            let (_,l)=self.issued(*site)?;
                            let (f,e)=state.split_end(self,&l.source.id,*site,a,b)
                                .or_else(|| state.merged_exit(self,&l.source.id,*site,a,b))?;
                            Some((f,l.source,e))
                        }).or_else(|| {
                            let Candidate::Caller(slot, p) = &event.kind else {
                                return None;
                            };
                            let (fact, ev) = self.slot_boundary(p, *slot, a, b, true)?;
                            Some((fact, self.input_slot(p, *slot)?, ev))
                        })
                    else {
                        continue;
                    };
                    let label = if matches!(fact, Fact::End { .. }) {
                        "loan_end"
                    } else {
                        "hold_end"
                    };
                    let Some(node) = extra.reserve(body, a, event.row, "dot", label, subject.name)
                    else {
                        continue;
                    };
                    let arm = self.branch(a);
                    out.push(Proven {
                        execution:Default::default(),
                        node,
                        domain,
                        fact,
                        context: vec![Cut::OnEdge(a, b)],
                        route: vec![a],
                        order: (0, 5, 0),
                        arm,
                        cue: arm.and_then(|(x, y)| self.cue(x, y)),
                        evidence: format!("{}; {ev}", event.token),
                        both: None,
                        expansion: None,
                        capture: None,
                        departure: None,
                        last_read: None,
                        approach: None,
                        contrast: None,
                    });
                    continue;
                }
            }
            let (at, to, cut) = match domain.witness {
                MarkWitness::Edge(a, b) if self.real_edge(a, b) => (a, Some(b), Cut::OnEdge(a, b)),
                MarkWitness::Point(Cut::At(a)) if self.reachable.contains(&a) => {
                    (a, None, Cut::At(a))
                }
                _ => continue,
            };
            if let Some(exit) = event.exit {
                let Some(route) = self.destruction_route(Some(exit), None, at) else {
                    continue;
                };
                // An exit in the token is a required predecessor of
                // this visit. Keep distinct returns sharing cleanup
                // separate even when the final Return block is shared.
                let (fact, role, subject, ev) = match (&event.kind, to) {
                    (Candidate::Loan(site), Some(z)) => {
                        let Some((a, loan)) = self.issued(*site) else {
                            continue;
                        };
                        if !self.ends(a, &loan, at, z)
                            || !matches!(self.term(at),Some(TerminatorKind::Drop{target,..}) if target.start_location()==z)
                        {
                            continue;
                        }
                        let subject = loan.source.name.clone();
                        let ev =
                            format!("region '?{} of {a:?} leaves at {at:?}->{z:?}", loan.region);
                        let link = Some(EndLink::Departure { exit: loc(exit) });
                        (
                            Fact::End {
                                loan,
                                link,
                                possible: None,
                                returning: None,
                                purpose: None,
                                guard_end: None,
                                secondary: None,
                                operand: None,
                            },
                            "loan_end",
                            subject,
                            ev,
                        )
                    }
                    (Candidate::Caller(slot, p), Some(z)) => {
                        if !matches!(self.term(at), Some(TerminatorKind::Drop{target,..}) if target.start_location()==z) {continue}
                        let Some((Fact::CallerBoundary{holder,boundary:Boundary::Slot{before,during,unwind:false},..},ev))
                            =self.slot_boundary(p,*slot,at,z,false) else {continue};
                        let subject=holder.name.clone();
                        let boundary=Boundary::CleanupRead{exit:loc(exit),before,during};
                        (Fact::CallerBoundary{holder,slot:*slot,boundary},"hold_end",subject,ev)
                    }
                    (Candidate::Caller(slot, p), None) => {
                        let Some((
                            Fact::CallerBoundary {
                                holder,
                                boundary: Boundary::Unused,
                                ..
                            },
                            ev,
                        )) = self.caller_boundary(p, *slot, &domain.witness)
                        else {
                            continue;
                        };
                        let subject = holder.name.clone();
                        let boundary = Boundary::UnusedReturn { exit: loc(exit) };
                        (
                            Fact::CallerBoundary {
                                holder,
                                slot: *slot,
                                boundary,
                            },
                            "hold_end",
                            subject,
                            ev,
                        )
                    }
                    _ => continue,
                };
                let Some(node) = extra.reserve(body, exit, event.row, "dot", role, subject) else {
                    continue;
                };
                let arm = self.branch(exit);
                let evidence = format!("{}; {route:?}; {ev}", event.token);
                out.push(Proven {
                    execution:Default::default(),
                    node,
                    domain,
                    fact,
                    context: vec![Cut::At(exit), cut],
                    route,
                    order: (0, 5, 0),
                    arm,
                    cue: arm.and_then(|(x, y)| self.cue(x, y)),
                    evidence,
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: Some(exit),
                    last_read: None,
                    approach: None,
                    contrast: None,
                });
                continue;
            }
            let (question, subject, role) = match &event.kind {
                Candidate::Loan(site) => {
                    // An arm excluded by FalseEdge can still be
                    // checked by rustc. There is no executed Borrow
                    // to look up. Ask the native BorrowSet for its
                    // index and validate the separate static claim.
                    let derived;
                    let site = if site.issue.is_none() && to.is_some() {
                        let Some((&issue, _)) =
                            self.bwf.borrow_set.location_map().get_index(site.slot)
                        else {
                            continue;
                        };
                        if self.reachable.contains(&issue) {
                            continue;
                        }
                        derived = LoanSite {
                            slot: site.slot,
                            issue: Some(issue),
                        };
                        &derived
                    } else {
                        site
                    };
                    let Some(issue) = site.issue else { continue };
                    if let Some(z) = to {
                        for holder in &event.unused {
                            let Some((fact, place, store)) =
                                self.unused_holder(*site, at, z, holder)
                            else {
                                continue;
                            };
                            let Some(node) =
                                extra.reserve(body, at, event.row, "dot", "loan_end", place)
                            else {
                                continue;
                            };
                            let arm = self.branch(at);
                            let evidence = format!(
                                "{}; {}; {:?} dead after {store:?} at exit {at:?}->{z:?}",
                                event.token,
                                self.raw.mir.steps[&loc(store)].stmt,
                                holder.local
                            );
                            out.push(Proven {
                                execution:Default::default(),
                                node,
                                domain: domain.clone(),
                                fact,
                                context: vec![cut],
                                route: vec![store, at],
                                order: (0, 5, site.slot),
                                arm,
                                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                                evidence,
                                both: None,
                                expansion: None,
                                capture: None,
                                departure: None,
                                last_read: None,
                                approach: None,
                                contrast: None,
                            });
                        }
                    }
                    if to.map_or_else(
                        || spoken.issues.contains(&at),
                        |b| spoken.ends.contains(&(format!("{issue:?}"), at, b)),
                    ) {
                        continue;
                    }
                    let Some(l) = self.occurrence_loan(*site) else {
                        continue;
                    };
                    let source = l.via.map_or(l.source, |v| v.base);
                    (
                        Question::Change(source.id.clone(), Some(*site), None),
                        source,
                        if to.is_some() { "loan_end" } else { "borrow" },
                    )
                }
                Candidate::Caller(slot, p) => {
                    if spoken.callers.contains(&(*slot, at, to)) {
                        continue;
                    }
                    let Some(subject) = self.parameter(p.local) else {
                        continue;
                    };
                    (Question::Caller(p.clone(), *slot), subject, "hold_end")
                }
                Candidate::Read(slot) => {
                    if to.is_some() {
                        continue;
                    }
                    let root = match slot {
                        SourceSlot::Place(p) => p.clone(),
                        SourceSlot::Operand(i) => {
                            let Some(TerminatorKind::Call { args, .. }) = self.term(at) else {
                                continue;
                            };
                            let Some(p) = args.get(*i).and_then(|a| a.node.place()) else {
                                continue;
                            };
                            PlaceId::new(self.tcx, p)
                        }
                    };
                    if spoken.reads.iter().any(|(p, a, k)| {
                        a == &at && *p == root && !matches!(slot,SourceSlot::Operand(i) if i!=k)
                    }) {
                        continue;
                    }
                    let Some((Fact::Move { source, .. } | Fact::Copy { source, .. }, _)) =
                        self.outgoing(at, &root, slot)
                    else {
                        continue;
                    };
                    (
                        Question::Change(source.id.clone(), None, Some(slot.clone())),
                        source,
                        "read",
                    )
                }
                Candidate::Pattern(p) => {
                    if to.is_some() || patterns.contains(&(p.clone(), domain.witness.clone())) {
                        continue;
                    }
                    let Some((q, rv)) = self.assignment(at) else {
                        continue;
                    };
                    let Some(dest) = self.named(*q).filter(|d| d.id == *p) else {
                        continue;
                    };
                    let Some(part) = self.pattern(at, &dest, rv) else {
                        continue;
                    };
                    let Some(node) =
                        extra.reserve(body, at, event.row, "dot", "parameter", dest.name.clone())
                    else {
                        continue;
                    };
                    let arm = self.branch(at);
                    out.push(Proven {
                        execution:Default::default(),
                        node,
                        domain,
                        context: vec![cut],
                        fact: Fact::Parameter {
                            dest,
                            part: Some(part),
                            wild: false,
                        },
                        arm,
                        cue: arm.and_then(|(x, y)| self.cue(x, y)),
                        route: vec![at],
                        order: (0, 2, 0),
                        evidence: self.raw.mir.steps[&loc(at)].stmt.clone(),
                        both: None,
                        expansion: None,
                        capture: None,
                        departure: None,
                        last_read: None,
                        approach: None,
                        contrast: None,
                    });
                    continue;
                }
            };
            let Some(node) = extra.reserve(body, at, event.row, "dot", role, subject.name) else {
                continue;
            };
            unanswered.push(Single {
                token: event.token.clone(),
                request: Request {
                    node,
                    domain,
                    question,
                    folded: vec![cut],
                    anchors: vec![],
                    ends: vec![],
                    arm_edge: None,
                    terminal_edge: None,
                    departure: None,
                    after_join: None,
                },
            });
        }
        self.occurrences(&unanswered, state, out, &[]);
    }

    pub(super) fn occurrences(
        &mut self,
        singles: &[Single],
        state: &mut state::State<'_, 'tcx>,
        out: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        if singles.is_empty() {
            return;
        }
        let mut spoken = Spoken::default();
        for p in out.iter() {
            spoken.record(p);
        }
        let mut pending = vec![];
        for s in singles {
            let r = &s.request;
            let (at, to) = match r.domain.witness {
                MarkWitness::Edge(a, b) if self.real_edge(a, b) => (a, Some(b)),
                MarkWitness::Point(Cut::At(a)) if self.reachable.contains(&a) => (a, None),
                _ => continue,
            };
            if matches!((&r.question, to), (Question::Change(id, Some(_), None), Some(_)) if state.behind_ended(id, at)) {
                continue;
            }
            if !nodes.is_empty() {
                let n = nodes[r.node];
                if n.attribute("data-rv-kind") != Some("dot")
                    || !n
                        .attribute("data-rv-effect")
                        .is_some_and(|v| v.split_whitespace().any(|t| t == s.token))
                {
                    continue;
                }
            }
            let arm = if let Some(b) =
                to.filter(|_| matches!(self.term(at), Some(TerminatorKind::SwitchInt { .. })))
            {
                Some((at, b))
            } else {
                self.branch(at)
            };
            let cue = arm.and_then(|(a, b)| self.cue(a, b));
            let mut add = |fact: Fact, phase: usize, slot: usize, evidence: String| {
                let route = match &fact {
                    Fact::Borrow {
                        usage:
                            Some(BorrowUse::Assertion {
                                packed,
                                unpacked,
                                read,
                                comparison,
                                ..
                            }),
                        ..
                    } => vec![at, *packed, *unpacked, *read, *comparison],
                    Fact::Borrow {
                        usage: Some(BorrowUse::Loop { into, .. }),
                        ..
                    } => vec![at, *into],
                    Fact::Borrow {
                        formatting: Some(f),
                        ..
                    } => vec![at, f.packed, f.reborrow, f.builder],
                    _ => vec![at],
                };
                pending.push(Proven {
                    execution:Default::default(),
                    node: r.node,
                    domain: r.domain.clone(),
                    fact,
                    order: (0, phase, slot),
                    context: r.folded.clone(),
                    arm,
                    cue: cue.clone(),
                    route,
                    evidence: format!("{}; {evidence}", s.token),
                    departure: None,
                    contrast: None,
                    both: None,
                    approach: None,
                    expansion: None,
                    capture: None,
                    last_read: None,
                });
            };
            match &r.question {
                Question::Change(p, Some(site), _) => {
                    let Some(issue) = site.issue else { continue };
                    if to.map_or_else(
                        || spoken.issues.contains(&at),
                        |b| spoken.ends.contains(&(format!("{issue:?}"), at, b)),
                    ) {
                        continue;
                    }
                    let Some(loan) = self.occurrence_loan(*site) else {
                        continue;
                    };
                    let subject = loan.via.as_ref().map_or(&loan.source.id, |v| &v.base.id);
                    if !p.contains(subject) {
                        continue;
                    }
                    let physical = self.issued(*site).is_none();
                    if let Some(b) = to {
                        if let Some((fact, evidence)) = state
                            .split_end(self, p, *site, at, b)
                            .or_else(|| state.merged_exit(self, p, *site, at, b))
                            .or_else(|| state.tracked_cut(self, p, *site, at, b))
                            .or_else(|| state.analysis_only(self, p, *site, at, b))
                        {
                            add(fact, 5, site.slot, evidence);
                            continue;
                        }
                        let possible = if !self.ends(issue, &loan, at, b) {
                            let Some(path) = self.selected_end(issue, &loan, at, b) else {
                                if let Some((fact, evidence)) =
                                    self.demand_exit(issue, &loan, at, b)
                                {
                                    add(fact, 5, site.slot, evidence)
                                }
                                continue;
                            };
                            Some(path)
                        } else {
                            None
                        };
                        if physical || possible.is_some() {
                            let ev = format!(
                                "region '?{} at {issue:?} exits {at:?} -> {b:?}; {possible:?}",
                                loan.region
                            );
                            let f = Fact::End {
                                loan,
                                returning: None,
                                link: None,
                                possible,
                                purpose: None,
                                guard_end: None,
                                secondary: None,
                                operand: None,
                            };
                            add(f, 5, site.slot, ev);
                            continue;
                        }
                    } else if issue != at {
                        continue;
                    } else if let Some(via) = &loan.via {
                        let ev = format!(
                            "{}; {}",
                            self.raw.mir.steps[&loc(via.borrowed)].stmt,
                            self.raw.mir.steps[&loc(at)].stmt
                        );
                        add(
                            Fact::Borrow {
                                loan,
                                to: None,
                                formatting: None,
                                usage: None,
                            },
                            1,
                            site.slot,
                            ev,
                        );
                        continue;
                    } else if physical {
                        // YieldLoan carries the exact projection, producer,
                        // issue and binding, including the mutable form.
                        if self.item_loan(at).is_some() {
                            continue;
                        }
                        let ev = self.raw.mir.steps[&loc(at)].stmt.clone();
                        add(
                            Fact::Borrow {
                                loan,
                                to: None,
                                formatting: None,
                                usage: None,
                            },
                            1,
                            site.slot,
                            ev,
                        );
                        continue;
                    }
                    self.changes(r,at,p,Some(*site),&mut |fact,phase,slot,ev|{
                        if matches!(fact,Fact::Borrow{..}|Fact::Reserve{..}|Fact::End{..}) ||
                            matches!(&fact,Fact::Activate{loan,..} if !spoken.activations.contains(&(loan.issue.clone(),at))){
                            add(fact,phase,slot,ev);
                        }
                    });
                }
                Question::Change(p, None, Some(slot)) if to.is_none() => {
                    // Each alternative can have its own hole in the
                    // very same temporary. Prove each one at its own
                    // effect, never at the neighbouring arm's cut.
                    if matches!(slot,SourceSlot::Place(root) if root==p) &&
                        s.token.starts_with("Move@") {
                        if let Some((fact,proof))=state.taken_part(self,p,p,at) {
                            add(fact,2,1,proof);
                            continue;
                        }
                    }
                    if let Some((f, index)) = self.outgoing(at, p, slot) {
                        let source = match &f {
                            Fact::Copy { source, .. } if s.token.starts_with("Copy@") => source,
                            Fact::Move { source, .. } if s.token.starts_with("Move@") => source,
                            _ => continue,
                        };
                        if !spoken.reads.contains(&(source.id.clone(), at, index)) {
                            add(f, 1, index, self.raw.mir.steps[&loc(at)].stmt.clone())
                        }
                    }
                }
                Question::Caller(p, slot) if !spoken.callers.contains(&(*slot, at, to)) => {
                    if let Some((f, ev)) = self
                        .caller_boundary(p, *slot, &r.domain.witness)
                        .or_else(|| self.carried_boundary(p, p, *slot, &r.domain.witness))
                        .or_else(|| self.input_boundary(p, *slot, &r.domain.witness))
                        .or_else(|| self.slot_boundary(p, *slot, at, to?, false))
                    {
                        add(f, 6, *slot, ev)
                    }
                }
                Question::CallerAlias {
                    parameter,
                    alias,
                    slot,
                } if !spoken.callers.contains(&(*slot, at, to)) => {
                    if let Some((f, ev)) = self
                        .caller_alias(parameter, alias, *slot, &r.domain.witness)
                        .or_else(|| {
                            self.carried_boundary(parameter, alias, *slot, &r.domain.witness)
                        })
                    {
                        add(f, 6, *slot, ev)
                    }
                }
                Question::Destruction {
                    place,
                    temporary,
                    exit,
                } => {
                    if spoken.drops.contains(&(place.clone(), at, exit.map(loc))) {
                        continue;
                    }
                    if let Some(x) = *exit {
                        if self.run(x, at).is_none() {
                            continue;
                        }
                    }
                    if let Some((f, ev)) =
                        state.destruction(self, place, at, *temporary, *exit, &r.domain.witness)
                    {
                        add(f, 2, 0, ev)
                    }
                }
                _ => (),
            }
        }
        if pending.is_empty() {
            return;
        }
        // Preserve the old local phase order. For separate occurrences
        // on one dot, reverse postorder puts every strict predecessor
        // first. Opposite arms have no order relative to each other.
        let nodes: BTreeSet<_> = pending.iter().map(|p| p.node).collect();
        let mut positions = BTreeMap::new();
        for (i, (bb, _)) in traversal::reverse_postorder(self.mir).enumerate() {
            positions.insert(bb, i);
        }
        out.append(&mut pending);
        let mut ranked = BTreeMap::<_, BTreeSet<_>>::new();
        let key = |p: &Proven| {
            let at = match p.domain.witness {
                MarkWitness::Point(c) => origin(c),
                MarkWitness::Edge(a, _) => a,
                _ => return None,
            };
            Some((*positions.get(&at.block)?, at.statement_index))
        };
        for p in out.iter().filter(|p| nodes.contains(&p.node)) {
            if let Some(k) = key(p) {
                ranked.entry(p.node).or_default().insert(k);
            }
        }
        for p in out.iter_mut().filter(|p| nodes.contains(&p.node)) {
            if let Some(k) = key(p) {
                p.order.0 = ranked[&p.node].range(..k).count();
            }
        }
    }
}

impl Compiler<'_, '_> {
    // A short-lived intermediate can reborrow a named value for
    // injection into a tuple or variant. Keep both physical sources
    // and both region variables. No cast or reassignment may intervene.
    fn intermediate(&self, site: LoanSite) -> Option<Loan> {
        let at = site.issue?;
        let (holder, Rvalue::Ref(r, BorrowKind::Shared, p)) = self.assignment(at)? else {
            return None;
        };
        if p.projection[..] != [ProjectionElem::Deref]
            || self.named(Place::from(p.local)).is_some()
            || self.mir.local_decls[p.local].is_user_variable()
            || self.exposed.contains(&p.local)
        {
            return None;
        }
        let &[borrowed] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        let (q, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(borrowed)? else {
            return None;
        };
        let parent = self.at_issue(borrowed)?;
        if q.as_local() != Some(p.local)
            || self.run(borrowed, at) != Some(1)
            || !self.live_since(borrowed, parent.index, parent.region, at)
        {
            return None;
        }
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        let index = self.issues.get(&at).copied();
        if let Some(k) = index {
            let (&point, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
            if k != site.slot
                || point != at
                || bd.assigned_place() != *holder
                || bd.borrowed_place() != *p
                || bd.region() != region
                || !self.raw.issued.contains(&(k as u32, loc(at)))
            {
                return None;
            }
        }
        let base = self.named(*src)?;
        let source = Named {
            name: base.name.clone(),
            ty: base.ty,
            id: PlaceId::new(self.tcx, *p),
            components: vec![],
        };
        Some(Loan {
            reborrow_through:None,
            needs_mut: None,
            source,
            index,
            region: region.as_u32(),
            receiver: self.named(*holder),
            kind: LoanKind::Shared,
            issue: format!("{at:?}"),
            via: Some(Box::new(Intermediate {
                issue: at,
                borrowed,
                base,
                region: parent.region,
            })),
        })
    }

    // BorrowSet omits harmless shared reborrows. For such a Ref,
    // prove two different reaching histories in the real CFG. One
    // predecessor is dominated by this issuance inside its NLL region.
    // The other cannot even be reached from that issuance. Require a
    // common, in-region suffix all the way to the exit edge.
    fn selected_end(
        &self,
        issue: Location,
        loan: &Loan,
        at: Location,
        to: Location,
    ) -> Option<SplitLoan> {
        if loan.index.is_some() || loan.kind != LoanKind::Shared || !self.real_edge(at, to) {
            return None;
        }
        let region = self.raw.regions.get(&loan.region)?;
        if region.contains(&loc(to)) {
            return None;
        }
        let mut cursor = at;
        let mut seen = BTreeSet::new();
        while seen.insert(cursor) {
            if cursor == issue || !region.contains(&loc(cursor)) {
                return None;
            }
            let incoming: Vec<_> = self
                .prev
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&x| self.real_edge(x, cursor))
                .collect();
            if let &[only] = incoming.as_slice() {
                cursor = only;
                continue;
            }
            let &on = incoming
                .iter()
                .find(|&&x| self.live_since(issue, None, loan.region, x))?;
            let mut reached = BTreeSet::new();
            let mut work = vec![issue];
            while let Some(p) = work.pop() {
                if reached.insert(p) {
                    work.extend(
                        self.next
                            .get(&p)?
                            .iter()
                            .copied()
                            .filter(|&z| self.real_edge(p, z)),
                    );
                }
            }
            let &off = incoming.iter().find(|&x| !reached.contains(x))?;
            return Some(SplitLoan {
                join: format!("{cursor:?}"),
                present: format!("{on:?}"),
                absent: format!("{off:?}"),
            });
        }
        None
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A product or literal in fresh scratch storage is itself the
    // source. Naming the place does not assert which variant is live.
    // Identity-only fallback for a projected operand. A caller that
    // needs the origin or a later holder must independently establish
    // its reaching definition. The type and exact projection suffice
    // to describe a move from the actual anonymous slot.
    pub(super) fn anonymous_component(&self, p: Place<'tcx>) -> Option<Named> {
        if p.local.index()<=self.mir.arg_count || p.is_indirect() || p.projection.is_empty()
            || self.mir.local_decls[p.local].is_user_variable()
            || self.raw.mir.names.contains_key(&p.local.as_u32()) {return None}
        let desc=match self.mir.local_decls[p.local].ty.kind() {
            ty::Adt(adt,_) if !adt.is_union()=>format!("a temporary {}",self.tcx.item_name(adt.did())),
            ty::Tuple(_)=>"a temporary tuple".to_owned(),
            ty::Array(..)=>"a temporary array".to_owned(),
            _=>return None,
        };
        self.name_projection(p,0,desc)
    }

    pub(super) fn anonymous_storage(&self, at: Location, p: Place<'tcx>) -> Option<Named> {
        let root = Place::from(p.local);
        // A sibling may already have been removed. Require the
        // reaching whole-product definition for this exact component.
        let def = self.prior(p, at)?;
        let (d, r) = self.assignment(def)?;
        if *d != root {
            return None;
        }
        let desc = match r {
            Rvalue::Aggregate(k, _) => match &**k {
                AggregateKind::Array(_) => "a temporary array",
                AggregateKind::Tuple => "a temporary tuple",
                AggregateKind::Adt(..) => "a temporary value",
                _ => return None,
            },
            Rvalue::Use(Operand::Constant(_)) => "a temporary value",
            _ => return None,
        };
        if let [ProjectionElem::Index(_)] = &p.projection[..] {
            return self.name_projection(p, 1, format!("the indexed element of {desc}"));
        }
        self.name_projection(p, 0, desc.into())
    }

    pub(super) fn borrow_subject(&self, at: Location, p: Place<'tcx>) -> Option<Named> {
        let l = p.local;
        if !p.is_indirect() {
            return self.anonymous_storage(at, p).or_else(||self.anonymous_component(p));
        }
        let decl = &self.mir.local_decls[l];
        if decl.ty.is_raw_ptr() && p.projection[..] == [ProjectionElem::Deref] {
            let ptr = self.named(Place::from(l))?;
            return self.name_projection(p, 1, format!("*{}", ptr.name));
        }
        if decl.is_ref_for_guard() && matches!(p.projection.first(), Some(ProjectionElem::Deref)) {
            let &[def] = self.definitions.get(&l)?.as_slice() else {
                return None;
            };
            let (slot, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(def)? else {
                return None;
            };
            if slot.as_local() != Some(l) || self.run(def, at).is_none() {
                return None;
            }
            let key = base.as_local()?;
            let name = self.raw.mir.names.get(&l.as_u32())?;
            if self.raw.mir.names.get(&key.as_u32()) != Some(name)
                || !self.mir.var_debug_info.iter().any(|v| {
                    matches!(v.value,VarDebugInfoContents::Place(q) if q.as_local()==Some(key))
                        && v.name.as_str() == name
                })
            {
                return None;
            }
            return self.name_projection(p, 1, name.to_owned());
        }
        if !decl.ty.is_ref() {
            return None;
        }
        let def = self.prior_value(Place::from(l), at, true)?;
        let (slot, Rvalue::Ref(r, BorrowKind::Shared, q)) = self.assignment(def)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        if slot.as_local() != Some(l)
            || !self.live_since(def, self.issues.get(&def).copied(), vid.as_u32(), at)
        {
            return None;
        }
        let base = self.named(*q)?;
        if p.projection[..] == [ProjectionElem::Deref, ProjectionElem::Deref]
            && q.ty(self.mir, self.tcx).ty.is_ref()
        {
            return self.name_projection(p, 2, format!("the value behind {}", base.name));
        }
        None
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Local to occurrence proofs. Naming this physical place does
    // not establish a route from any earlier producer, a capability
    // on the whole root, or which alias might subsequently carry it.
    fn physical_subject(&self, at: Location, p: Place<'tcx>) -> Option<Named> {
        let l = p.local;
        let decl = &self.mir.local_decls[l];
        if let Some(root) = self.named(Place::from(l)) {
            if let [ProjectionElem::Field(f, _)] = &p.projection[..] {
                let ty::Adt(adt, _) = decl.ty.kind() else {
                    return None;
                };
                if !adt.is_union() {
                    return None;
                }
                return self.name_projection(
                    p,
                    1,
                    format!("{}.{}", root.name, adt.non_enum_variant().fields[*f].name),
                );
            }
            if let Some((base, ProjectionElem::Deref)) = p.iter_projections().last() {
                if base.ty(self.mir, self.tcx).ty.is_raw_ptr() {
                    let ptr = self.named(Place {
                        local: l,
                        projection: self.tcx.mk_place_elems(base.projection),
                    })?;
                    return self.name_projection(p, p.projection.len(), format!("*{}", ptr.name));
                }
            }
            return None;
        }
        if decl.is_ref_for_guard()
            && p.projection[..] == [ProjectionElem::Deref, ProjectionElem::Deref]
        {
            let def = (0..at.statement_index)
                .rev()
                .map(|statement_index| Location {
                    block: at.block,
                    statement_index,
                })
                .find(|&a| {
                    self.assignment(a)
                        .is_some_and(|(dst, _)| dst.as_local() == Some(l))
                })?;
            let (dest, Rvalue::Ref(_, BorrowKind::Shared, holder)) = self.assignment(def)? else {
                return None;
            };
            let name = self.raw.mir.names.get(&l.as_u32())?;
            if dest.as_local() != Some(l)
                || !holder.ty(self.mir, self.tcx).ty.is_ref()
                || !self.mir.var_debug_info.iter().any(|v| {
                    matches!(v.value,VarDebugInfoContents::Place(q) if q.as_local()==Some(l))
                        && v.name.as_str() == name
                })
                || !self
                    .mir
                    .var_debug_info
                    .iter()
                    .any(|v| matches!(v.value,VarDebugInfoContents::Place(q) if q==*holder))
            {
                return None;
            }
            // This is the reference rustc assigned to the guard
            // binding. Its source may have a different name.
            return self.name_projection(p, 2, format!("*{name}"));
        }
        if self.mir.args_iter().any(|a| a == l) {
            use rustc_hir::def::DefKind;
            let def = self.mir.source.def_id();
            if !matches!(self.tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn)
                || self.mir.spread_arg.is_some()
                || self
                    .tcx
                    .hir_maybe_body_owned_by(def.expect_local())?
                    .params
                    .len()
                    != self.mir.arg_count
            {
                return None;
            }
            return self.name_projection(p, 0, format!("parameter {}", l.index()));
        }
        if let Some((delivery, _)) = self.item_loan(at) {
            if let ItemOrigin::Projection { part, .. } = delivery.origin {
                if part.id == PlaceId::new(self.tcx, p) {
                    return Some(part);
                }
            }
        }
        if l == RETURN_PLACE
            || decl.is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self
                .mir
                .var_debug_info
                .iter()
                .any(|v| matches!(v.value,VarDebugInfoContents::Place(q) if q.local==l))
        {
            return None;
        }
        if let Some((def,input))=self.adjacent_ref(l,at) {
            if let Some((_,Rvalue::Ref(_,BorrowKind::Shared,_)))=self.assignment(def){
                if let Some(origin)=self.named(input){
                    if p.projection[..]==[ProjectionElem::Deref]{
                        return self.name_projection(p,1,origin.name)
                    }
                    if p.as_local().is_some(){
                        return self.name_projection(p,0,format!("the temporary reference to {}",origin.name))
                    }
                }
            }
        }
        let desc = match decl.ty.kind() {
            ty::Ref(_, _, m) => {
                if p.projection.first() == Some(&ProjectionElem::Deref) {
                    return self.name_projection(p, 1, "the target of a temporary reference".into());
                }
                if m.is_mut() {
                    "a temporary mutable reference"
                } else {
                    immutable!("a temporary "," reference")
                }
            }
            ty::Array(..) => "a temporary array",
            ty::Tuple(..) => "a temporary tuple",
            _ => "a temporary value",
        };
        self.name_projection(p, 0, desc.into())
    }

    fn occurrence_loan(&self, site: LoanSite) -> Option<Loan> {
        if let Some(l) = self
            .issued(site)
            .map(|(_, l)| l)
            .or_else(|| self.intermediate(site))
        {
            return Some(l);
        }
        let at = site.issue?;
        let (slot, Rvalue::Ref(r, k, p)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        let ty::Ref(_, _, m) = slot.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let kind = match k {
            BorrowKind::Shared if !m.is_mut() => LoanKind::Shared,
            BorrowKind::Mut {
                kind: MutBorrowKind::Default,
            } if m.is_mut() => LoanKind::Mutable,
            _ => return None,
        };
        let index = self.issues.get(&at).copied();
        if let Some(i) = index {
            let (&a, bd) = self.bwf.borrow_set.location_map().get_index(i)?;
            if i != site.slot
                || a != at
                || bd.region() != region
                || bd.borrowed_place() != *p
                || bd.assigned_place() != *slot
                || bd.kind() != *k
                || !self.raw.issued.contains(&(i as u32, loc(at)))
            {
                return None;
            }
        } else if kind != LoanKind::Shared
            && !p.iter_projections().any(|(base, e)| {
                e == ProjectionElem::Deref && base.ty(self.mir, self.tcx).ty.is_raw_ptr()
            })
        {
            return None;
        }
        let source = self.physical_subject(at, *p)?;
        Some(Loan {
            reborrow_through:None,
            needs_mut: None,
            via: None,
            source,
            index,
            kind,
            receiver: self.named(*slot),
            region: region.as_u32(),
            issue: format!("{at:?}"),
        })
    }
}


impl Compiler<'_, '_> {
    // A returned slice may keep a newer reborrow alive. Identify the
    // older loan by its complete checked issue, never just its lender.
    pub(super) fn byte_view_ends(&self, proofs: &mut [Proven]) {
        let mut reads = Vec::new();
        for p in proofs.iter() {
            let Fact::Borrow { loan, to: Some(Destination::Call { callee, argument: 1, .. }), .. } =
                p.fact() else { continue };
            let [issue, call] = p.route() else { continue };
            if callee != "as_bytes" || loan.kind != LoanKind::Shared || loan.reborrow_through.is_none()
                || loan.issue != format!("{issue:?}") || loan.receiver.is_some()
            {
                continue;
            }
            let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, place))) = self.assignment(*issue)
                else { continue };
            let Some(TerminatorKind::Call { args, func, destination, .. }) = self.term(*call)
                else { continue };
            let [arg] = args.as_ref() else { continue };
            if !matches!(arg.node, Operand::Move(q) | Operand::Copy(q) if q == *tmp)
                || self.callee(*call, func).as_deref() != Some("as_bytes")
                || PlaceId::new(self.tcx, *place) != loan.source.id
                || !matches!(place.projection[..], [ProjectionElem::Deref])
            {
                continue;
            }
            match place.ty(self.mir, self.tcx).ty.kind() {
                ty::Str => (),
                ty::Adt(d, _) if self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String) => (),
                _ => continue,
            }
            let ty::Ref(_, slice, mutability) = destination.ty(self.mir, self.tcx).ty.kind()
                else { continue };
            if !mutability.is_mut() && matches!(slice.kind(), ty::Slice(t) if *t == self.tcx.types.u8) {
                reads.push((loan.clone(), *call));
            }
        }
        if reads.is_empty() { return }
        for p in proofs {
            let Fact::End { loan, secondary: None, operand: None, returning: None, link: None,
                possible: None, purpose: None, guard_end: None } = p.fact() else { continue };
            let mut matches = reads.iter().filter_map(|(l, at)| (l == loan).then_some(*at));
            let Some(call) = matches.next() else { continue };
            if matches.all(|other| other == call) {
                p.evidence.push_str(&format!(" | same reborrow issued at {} for as_bytes at {call:?}", loan.issue));
                p.execution.byte_view = Some(call);
            }
        }
    }
}
