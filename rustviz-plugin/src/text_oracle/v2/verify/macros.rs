//! A comparison and the failure report are separate calls. In
//! particular, the second argument of the panic helper is its first
//! displayed operand. No equality between those ABI slots is assumed.
use super::*;

struct Input {
    mac: String,
    purpose: MacroUse,
    arg: usize,
    passed: PlaceId,
    route: Vec<Location>,
    failure: Option<(Location, Location)>,
}
impl<'tcx> Compiler<'_, 'tcx> {
    fn failure_input(&self, issue: Location, loan: &Loan, usage: &BorrowUse) -> Option<Input> {
        let &BorrowUse::Assertion {
            mac,
            operand,
            packed,
            unpacked,
            comparison,
            ..
        } = usage
        else {
            return None;
        };
        let (holder, _) = self.assignment(unpacked)?;
        let mut test = comparison;
        for _ in 0..12 {
            if matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. })) {
                break;
            }
            let &[next] = self.next.get(&test)?.as_slice() else {
                return None;
            };
            if self.prev.get(&next)?.as_slice() != [test] {
                return None;
            }
            test = next
        }
        let TerminatorKind::SwitchInt { .. } = self.term(test)? else {
            return None;
        };
        let targets = self.next.get(&test)?;
        let (leg, call) = targets
            .iter()
            .find_map(|leg| {
                let other = targets.iter().find(|&to| to != leg)?;
                let Cue::AssertSuccess { mac: other_mac, .. } =
                    self.assertion_success(test, *other)?
                else {
                    return None;
                };
                (mac == other_mac).then_some((leg, self.mir.terminator_loc(leg.block)))
            })
            .map(|(l, b)| (*l, b))?;
        if self.branch(call) != Some((test, leg))
            || !self.live_since(issue, loan.index, loan.region, call)
        {
            return None;
        }
        let TerminatorKind::Call {
            args, target: None, ..
        } = self.term(call)?
        else {
            return None;
        };
        let arg = operand + 1;
        let passed = args.get(arg)?.node.place()?;
        let mut slot = passed;
        let mut cursor = call;
        let mut route = vec![call];
        for _ in 0..2 {
            let &[at] = self.definitions.get(&slot.as_local()?)?.as_slice() else {
                return None;
            };
            let (dest, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(at)? else {
                return None;
            };
            if *dest != slot
                || q.projection[..] != [ProjectionElem::Deref]
                || (if cursor == call {
                    self.consumer(at, *dest) != Some(cursor)
                } else {
                    self.straight(at, cursor) != Some(1) || self.exposed.contains(&slot.local)
                })
                || self.run(leg, at).is_none()
            {
                return None;
            }
            route.push(at);
            cursor = at;
            slot = Place::from(q.local)
        }
        if *holder != slot {
            return None;
        }
        route.extend([unpacked, packed, issue]);
        route.reverse();
        Some(Input {
            mac: mac.into(),
            purpose: MacroUse::Failure,
            arg,
            passed: PlaceId::new(self.tcx, passed),
            route,
            failure: Some((test, leg)),
        })
    }

    pub(super) fn macro_inputs(
        &self,
        requests: &[Request],
        out: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        let mut calls = BTreeMap::new();
        let mut used = BTreeSet::new();
        let mut work = vec![];
        for p in out.iter() {
            if p.capture.is_some() {
                continue;
            }
            if let (
                Fact::Borrow {
                    loan,
                    usage: Some(BorrowUse::Assertion { .. }),
                    ..
                },
                MarkWitness::Point(Cut::At(at)),
            ) = (&p.fact, &p.domain.witness)
            {
                if used.insert(*at) {
                    work.push((*at, loan.clone(), None, p.node, p.domain.clone(), p.order, None));
                }
            }
            if let Fact::Result {
                via: ResultPath::ForFormatting { .. },
                ..
            } = &p.fact
            {
                if let MarkWitness::Edge(call, _) = p.domain.witness {
                    used.insert(call);
                }
            }
            let rank = match nodes.get(p.node).and_then(|n| n.attribute("data-rv-kind")) {
                Some("fn") => 0,
                Some("call") => 1,
                Some("arrow") => 2,
                Some("dot") if matches!(p.fact, Fact::Activate { .. } | Fact::End { .. }) => 3,
                _ => continue,
            };
            for at in p.route.iter().copied().chain(match p.domain.witness {
                MarkWitness::Edge(a, _) => Some(a),
                _ => None,
            }) {
                if !matches!(self.term(at), Some(TerminatorKind::Call { .. })) {
                    continue;
                }
                if calls.get(&at).is_none_or(|(r, _, _, _)| *r > rank) {
                    calls.insert(at, (rank, p.node, p.domain.clone(), p.order));
                }
            }
        }
        for r in requests {
            if let (Question::CallBoundary, MarkRef::Operand(at)) = (&r.question, r.domain.mark) {
                if self.reachable.contains(&at) {
                    calls
                        .entry(at)
                        .or_insert((0, r.node, r.domain.clone(), (0, 0, 0)));
                }
            }
        }
        for (call, (_, node, domain, order)) in calls {
            if used.contains(&call) {
                continue;
            }
            let Some(TerminatorKind::Call { destination, .. }) = self.term(call) else {
                continue;
            };
            let Some((dest, name, normal)) = self.temporary_result(call, destination.local) else {
                continue;
            };
            if !self.real_edge(call, normal) {
                continue;
            }
            let Some((issue, loan)) = self.lent_result(normal, &dest) else {
                continue;
            };
            if self.run(call, issue).is_none() || !used.insert(issue) {
                continue;
            }
            work.push((issue, loan, Some(name), node, domain, order, Some(call)))
        }
        for (issue, loan, producer, node, domain, order, produced) in work {
            let mut inputs = vec![];
            if let Some(
                a @ BorrowUse::Assertion {
                    mac,
                    operand,
                    packed,
                    unpacked,
                    read,
                    comparison,
                    reborrow,
                    ..
                },
            ) = self.assertion(issue, &loan)
            {
                if let Some(BorrowUse::Assertion { passed, .. }) = reborrow.then_some(&a) {
                    inputs.push(Input {
                        mac: mac.into(),
                        purpose: MacroUse::Comparison,
                        arg: operand,
                        passed: passed.clone(),
                        route: vec![issue, packed, unpacked, read, comparison],
                        failure: None,
                    });
                }
                if producer.is_none() {
                    if let Some(input) = self.failure_input(issue, &loan, &a) {
                        inputs.push(input)
                    }
                }
            } else if let Some(f) = self.formatting(issue, &loan) {
                inputs.push(Input {
                    mac: f.mac,
                    purpose: MacroUse::Formatting,
                    arg: 0,
                    passed: f.passed,
                    route: vec![issue, f.packed, f.reborrow, f.builder],
                    failure: None,
                });
            }
            for x in inputs {
                let at = *x.route.last().unwrap();
                let mut d = domain.clone();
                d.witness = MarkWitness::Point(Cut::At(at));
                let arm = x.failure.or_else(|| self.branch(at));
                let cue = if x.failure.is_some() {
                    Some(Cue::AssertFailure { mac: x.mac.clone() })
                } else {
                    arm.and_then(|(a, b)| self.cue(a, b))
                };
                let evidence = x
                    .route
                    .iter()
                    .map(|&at| format!("{at:?} {}", self.raw.mir.steps[&loc(at)].stmt))
                    .collect::<Vec<_>>()
                    .join(" → ");
                let fact = Fact::MacroInput {
                    mac: x.mac,
                    purpose: x.purpose,
                    loan: loan.clone(),
                    producer: producer.clone(),
                    source_call: produced.into_iter().collect(),
                    arg: x.arg,
                    passed: x.passed,
                };
                let phase = order.1 + 1 + usize::from(x.failure.is_some());
                out.push(Proven {
                    execution:Default::default(),
                    node,
                    domain: d,
                    order: (order.0, phase, x.arg),
                    fact,
                    arm,
                    cue,
                    context: produced.into_iter().map(Cut::At).chain([Cut::At(issue), Cut::At(at)]).collect(),
                    evidence,
                    route: x.route,
                    last_read: None,
                    contrast: None,
                    approach: None,
                    both: None,
                    departure: None,
                    expansion: None,
                    capture: None,
                });
            }
        }
    }
}

impl Compiler<'_, '_> {
    // An interpolated expression keeps its call-site context. For
    // "let t = $e" the statement's target binding is in the expansion.
    // Verify the source span is inside that very invocation and that
    // rustc identifies a single binding initialization.
    pub(super) fn packed_borrow(&self, at:Location)->Option<BorrowUse>{
        let (temp,Rvalue::Ref(_,_,_))=self.assignment(at)? else{return None};
        let span=self.mir.source_info(at).span;
        let pack=self.consumer(at,*temp)?;
        let (_,Rvalue::Aggregate(kind,inputs))=self.assignment(pack)? else{return None};
        if span.from_expansion() || !self.mir.source_info(pack).span.source_callsite().contains(span)
            || !matches!(**kind,AggregateKind::Tuple){return None}
        let field=inputs.iter().position(|o|matches!(o,Operand::Move(p) if p==temp))?;
        Some(BorrowUse::MacroTuple{mac:self.expansion_site(pack)?.mac,pack,field})
    }
    pub(super) fn macro_field(&self, at:Location)->Option<MacroField>{
        let (_,Rvalue::Aggregate(k,inputs))=self.assignment(at)? else{return None};
        let AggregateKind::Adt(def,tag,_,_,None)=**k else{return None};
        let adt=self.tcx.adt_def(def);
        if !adt.is_struct() || self.mir.source_info(at).span.from_expansion(){return None}
        let mut supplied=inputs.iter().enumerate().filter_map(|(index,operand)|{
            let Operand::Move(p)=operand else{return None};
            let [produce]=self.definitions.get(&p.as_local()?)?.as_slice() else{return None};
            let span=self.mir.source_info(*produce).span;
            if !span.from_expansion() || !self.mir.source_info(at).span.contains(span.source_callsite())
                || self.consumer(*produce,*p)!=Some(at){return None}
            let mac=self.expansion_site(*produce)?.mac;
            let name=adt.variant(tag).fields.iter().nth(index)?.name.to_string();
            Some(MacroField{mac,produce:*produce,index,name,slot:PlaceId::new(self.tcx,*p)})
        });
        let field=supplied.next()?;
        supplied.next().is_none().then_some(field)
    }
    pub(super) fn macro_operands(&self,out:&mut [Proven]){
        for p in out {
            let MarkWitness::Point(Cut::At(at))=p.domain.witness else{continue};
            match &mut p.fact {
                Fact::Borrow{usage:usage@None,formatting:None,to:None,loan,..}
                    if loan.receiver.is_none() && loan.kind==LoanKind::Shared=>*usage=self.packed_borrow(at),
                Fact::Store{origin:Some(StoreOrigin::Aggregate{expanded,record_copy:Some(false),
                    form:Construction::Struct(_),..}),..}=>*expanded=self.macro_field(at),
                _=>{}
            }
        }
    }
    pub(super) fn expansion_site(&self,at:Location)->Option<MacroSite> {
        use rustc_span::hygiene::{ExpnKind,MacroKind};
        let source=self.mir.source_info(at).span;
        let mut span=source;
        if !source.from_expansion() {
            let (dst,_)=self.assignment(at)?;
            let l=dst.as_local()?;
            let decl=&self.mir.local_decls[l];
            if !decl.is_user_variable() || self.definitions.get(&l)?.as_slice()!=[at] {return None}
            span=decl.source_info.span;
            if !span.from_expansion() || !span.source_callsite().contains(source) {return None}
        }
        let mut selected=None;
        for data in span.macro_backtrace() {
            if let ExpnKind::Macro(MacroKind::Bang,sym)=data.kind {
                selected=Some(MacroSite{mac:sym.as_str().rsplit("::").next()?.to_owned(),
                    expansion:format!("{:?} at {:?}",data.macro_def_id,data.call_site),effect:at});
            }
        }
        selected
    }
    pub(super) fn expansion_sites(&self,proofs:&mut [Proven]){
        for p in proofs {
            let at=match p.domain.witness {
                MarkWitness::Point(c)=>origin(c),
                MarkWitness::Edge(a,_)=>a,
                _=>continue,
            };
            let slot=match &p.fact {
                Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Consumed{source,..}=>&source.id,
                Fact::Borrow{loan,..}|Fact::Reserve{loan,..}|Fact::End{loan,..}=>&loan.source.id,
                Fact::WriteThrough{dest,..}|Fact::Store{dest,..}=>&dest.id,
                Fact::Drop{place,..}=>&place.id,
                _=>continue,
            };
            if self.names.contains_key(&slot.local) &&
                !self.mir.local_decls[slot.local].source_info.span.from_expansion() {
                p.expansion=self.expansion_site(at);
            }
        }
    }
}
