//! Rebind printable witnesses after folding and protocol rewrites.
//! Start from rustc's operands (including implicit operations), not
//! the Site arena. Check the painter's separate column, samples and
//! occurrence tokens. A renderer-proposed bb, without the operation
//! that establishes the claim at that bb, cannot authorize text.
use super::*;
use rustc_middle::mir::visit::{PlaceContext, Visitor};
pub(super) struct Uses<'tcx> {
    pub(super) touches:BTreeMap<Local,BTreeSet<Location>>,
    drops:BTreeMap<Local,BTreeSet<Location>>,
    calls:BTreeSet<Location>,
    returns:BTreeSet<Location>,
    joins:BTreeSet<Location>,
    tcx: TyCtxt<'tcx>,
    places: BTreeMap<Location, Vec<PlaceId>>,
    refs: BTreeMap<String, (Location, u32, PlaceId, LoanKind)>,
    pub(super) storage: BTreeSet<(Local, Location)>,
    operands: BTreeMap<Location, Vec<(Option<PlaceId>, bool)>>,
}
impl<'tcx> Visitor<'tcx> for Uses<'tcx> {
    fn visit_operand(&mut self, op:&Operand<'tcx>,at:Location) {
        self.operands.entry(at).or_default().push((op.place().map(|p|PlaceId::new(self.tcx,p)),matches!(op,Operand::Move(_))));
        self.super_operand(op,at);
    }
    fn visit_place(&mut self, p: &Place<'tcx>, _: PlaceContext, at: Location) {
        self.places
            .entry(at)
            .or_default()
            .push(PlaceId::new(self.tcx, *p));
    }
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        if let StatementKind::StorageDead(local) = s.kind {
            self.storage.insert((local, at));
        }
        if let StatementKind::Assign(assign) = &s.kind {
            if let Rvalue::Ref(r, k, q) = assign.1 {
                if let ty::ReVar(v) = r.kind() {
                    let kind = match k {
                        BorrowKind::Shared => Some(LoanKind::Shared),
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        } if q.is_indirect() => Some(LoanKind::Mutable),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        self.refs.insert(
                            format!("{at:?}"),
                            (at, v.as_u32(), PlaceId::new(self.tcx, q), kind),
                        );
                    }
                }
            }
        }
        self.super_statement(s, at)
    }
}
impl<'tcx> Uses<'tcx> {
    // Catalogued before any marking request. The same location can be
    // a use of several places, and a place can have several occurrences.
    pub(super) fn read(tcx:TyCtxt<'tcx>,mir:&Body<'tcx>)->Self {
        let mut uses = Uses {
            refs: BTreeMap::new(),
            tcx,
            touches:BTreeMap::new(),drops:BTreeMap::new(),calls:BTreeSet::new(),returns:BTreeSet::new(),joins:BTreeSet::new(),
            places: BTreeMap::new(),
            storage: BTreeSet::new(),
            operands:BTreeMap::new(),
        };
        uses.visit_body(mir);

        for (&at,items) in &uses.places{
            for q in items{uses.touches.entry(q.local).or_default().insert(at);}
        }
        for &(l,at) in &uses.storage {uses.touches.entry(l).or_default().insert(at);}
        for (bb,block) in mir.basic_blocks.iter_enumerated(){
            let at=mir.terminator_loc(bb);
            match block.terminator().kind{
                TerminatorKind::Drop{place,..}=>{uses.drops.entry(place.local).or_default().insert(at);}
                TerminatorKind::Call{..}=>{uses.calls.insert(at);}
                TerminatorKind::Return=>{uses.returns.insert(at);}
                _=>{}
            }
            if mir.basic_blocks.predecessors()[bb].len()>1 {uses.joins.insert(bb.start_location());}
        }
        uses
    }
}
impl Compiler<'_, '_> {
    // Discover the operation on the compiler side. The proposed cut
    // can disambiguate repeated occurrences, but cannot add an
    // operation to a place, introduce a switch or select an imaginary
    // successor. Role-specific checks follow on the recovered visit.
    pub(super) fn operation(&self,r:&Request)->Option<Location>{
        let u=&self.uses;
        let (hint,edge)=match r.domain.witness {
            MarkWitness::Point(c)=>(origin(c),None),
            MarkWitness::Edge(x,y)=>(x,Some(y)),
            _=>return None,
        };
        let incident=|l:&Local|u.touches.get(l)?.get(&hint).copied();
        let touch=|p:&PlaceId|incident(&p.local);
        let target=|t:&Target|match t{
            Target::Place(q)=>touch(q),
            Target::Call(call)=>u.calls.get(call).copied().filter(|&x|x==hint),
            Target::Return=>incident(&RETURN_PLACE),
        };
        let join=||u.joins.get(&hint).copied();
        let incoming=||{
            let to=edge?;
            self.prev.get(&to)?.iter().copied().find(|&x|x==hint && self.real_edge(x,to))
        };
        let loan=|site:LoanSite| {
            let Some((issue,loan))=self.issued(site) else {
                // A shared reborrow through a temporary may have a
                // region but no entry in BorrowSet. It still must be
                // an actual MIR borrow, with a real outgoing cut.
                let at=site.issue?;
                let &(issued,vid,_,LoanKind::Shared)=u.refs.get(&format!("{at:?}"))? else{return None};
                let second=self.second_site(issued,vid)?;
                let to=edge?;
                if second.index.is_some()||issued!=at || !self.real_edge(hint,to)
                    || !self.live_since(at,None,vid,hint)
                    || self.raw.regions.get(&vid)?.contains(&loc(to)){return None}
                return Some(hint)
            };
            if issue==hint{return Some(issue)}
            if let Some((_,bd))=loan.index.and_then(|i|self.bwf.borrow_set.location_map().get_index(i)){
                if let TwoPhaseActivation::ActivatedAt(at)=bd.activation_location(){
                    if at==hint{return Some(at)}
                }
            }
            // Enumerate the borrow region's outgoing edges from the
            // compiler solution, not the renderer’s per-row end list.
            let to=edge?;
            let region=self.raw.regions.get(&loan.region)?;
            if region.contains(&loc(to)){return None}
            self.prev.get(&to)?.iter().copied().find(|&x|x==hint && region.contains(&loc(x)))
        };
        match &r.question {
            Question::Entry(_)=>(hint==Location::START).then_some(Location::START),
            Question::GuardDrop{guard:place,..}|Question::Destruction{place,..}|
            Question::ReplaceThrough{place,..}=>u.drops.get(&place.local)?.get(&hint).copied(),
            Question::Temporary(l)=>incident(l),
            Question::CallBoundary=>u.calls.get(&hint).copied(),
            Question::Change(p,site,_)=>touch(p).or_else(||loan((*site)?)),
            Question::Inline{loan:site,local,..}=>incident(local).or_else(||loan(*site)),
            Question::Transfer{from,to,..}=>target(from).or_else(||target(to)).or_else(||{
                // The selection call itself can touch only unnamed
                // temporaries. Its receiver starts at a named operand
                // and its result is consumed by a later reborrow.
                let normal=edge?;
                let Target::Place(q)=from else{return None};
                if !u.calls.contains(&hint){return None}
                u.touches.get(&q.local)?.iter().find_map(|&start|{
                    let (_,_,call,ret)=self.selection(start,from,to)?;
                    (call==hint && ret==normal).then_some(call)
                })
            }),
            Question::ReturnOperand(_)=>incident(&RETURN_PLACE),
            Question::Caller(p,_)|Question::CallerCopy(p,_)=>touch(p).or_else(incoming).or_else(||u.returns.get(&hint).copied()),
            Question::CallerAlias{parameter,alias,..}=>touch(parameter).or_else(||touch(alias)).or_else(incoming),
            Question::Join(p)|Question::Emptied(p)=>join().or_else(||touch(p)).or_else(incoming),
            Question::Access(..)|Question::MergedAccess(..)|Question::Meet(..)|Question::ExitJoin(..)=>None,
        }
    }

    pub(super) fn bind(
        &self,
        proofs: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        gaps: &mut Vec<Value>,
    ) {
        let uses=&self.uses;
        let mut normal = BTreeMap::new();
        for (bb, block) in self.mir.basic_blocks.iter_enumerated() {
            if let TerminatorKind::Call {
                target: Some(next), ..
            } = block.terminator().kind
            {
                normal.insert(self.mir.terminator_loc(bb), next.start_location());
            }
        }
        proofs.retain(|p|{

            let first=match &p.domain.witness{
                MarkWitness::Union(edges)=>edges.first().unwrap_or(&p.domain.witness),
                w=>w,
            };
            let (at,succ)=match first{
                MarkWitness::Edge(a,b)=>(*a,Some(*b)),
                MarkWitness::Point(c)=>(origin(*c),None),
                _=>return matches!(p.fact,Fact::Access{..}),
            };
            let present=|place:&PlaceId|uses.places.get(&at).is_some_and(|ps|ps.iter().any(|q|q==place));
            let loan_origin=|loan:&Loan|{
                if let Some(ref via)=loan.via{
                    if !matches!(self.assignment(via.issue),Some((_,Rvalue::Ref(_,BorrowKind::Shared,q)))
                        if PlaceId::new(self.tcx,*q)==loan.source.id && loan.issue==format!("{:?}",via.issue))
                        || !matches!(self.assignment(via.borrowed),Some((h,Rvalue::Ref(_,BorrowKind::Shared,q)))
                            if h.as_local()==Some(loan.source.id.local) && PlaceId::new(self.tcx,*q)==via.base.id){return false}
                }
                if let Some(k)=loan.index{
                    self.bwf.borrow_set.location_map().get_index(k).is_some_and(|(&bb,l)|
                        loan.issue==format!("{bb:?}") && loan.region==l.region().as_u32() &&
                        loan.source.id==PlaceId::new(self.tcx,l.borrowed_place()) &&
                        matches!((l.kind(),loan.kind),(BorrowKind::Shared,LoanKind::Shared) |
                            (BorrowKind::Mut{kind:MutBorrowKind::ClosureCapture},LoanKind::Unique) |
                            (BorrowKind::Mut{kind:MutBorrowKind::Default|MutBorrowKind::TwoPhaseBorrow},LoanKind::Mutable)))
                }else{
                    self.raw.regions.contains_key(&loan.region) &&
                        uses.refs.get(&loan.issue).is_some_and(|(issue,vid,source,kind)| *kind==loan.kind &&
                            *vid==loan.region && source==&loan.source.id && !self.bwf.borrow_set.location_map().contains_key(issue))
                }
            };
            let written=|x:Location,place:&PlaceId| {
                let dst=self.assignment(x).map(|a|a.0).or_else(||match self.term(x)? {
                    TerminatorKind::Call{destination,target:Some(_),..}=>Some(*destination),
                    _=>None,
                });
                dst.is_some_and(|q|PlaceId::new(self.tcx,q).contains(place))
            };
            let arg=|x:Location,i:usize,place:&PlaceId|matches!(self.term(x),Some(TerminatorKind::Call{args,..}) if
                args.get(i).and_then(|a|a.node.place()).is_some_and(|q|PlaceId::new(self.tcx,q)==*place));
            let touches=|x:Location,q:&PlaceId|uses.places.get(&x).is_some_and(|ps|ps.iter().any(|slot|q.contains(slot)||slot.contains(q)));
            // Follow a typed data dependency, including intermediate
            // tuple packing, reborrows and arithmetic. The caller of
            // this check separately proves the exact projection and
            // the selected route. Never substitute a sibling operand.
            let carries=|q:&PlaceId,from:Location,to:Location| {
                let mut slots=BTreeSet::from([q.clone()]);
                for &x in &p.route {
                    if x==from && matches!(self.term(x),Some(TerminatorKind::Call{..})) {continue}
                    let reads=uses.places.get(&x).into_iter().flatten().any(|a|
                        slots.iter().any(|v|a.contains(v)||v.contains(a)));
                    if x==to {return reads}
                    if reads {
                        if let Some((dst,_))=self.assignment(x){
                            slots.insert(PlaceId::new(self.tcx,*dst));
                        }
                    }
                }
                false
            };
            let valid=match &p.fact{
                Fact::Output{source,..}=>p.route.first().is_some_and(|read|
                    uses.places.get(read).is_some_and(|ps|ps.contains(&source.id)) &&
                    self.assignment(at).is_some_and(|(root,_)|root.as_local()==Some(RETURN_PLACE))),
                Fact::StaticCopy{source,..}=>present(source),
                Fact::StorageEnd{place}=>uses.storage.contains(&(place.id.local,at)),
                Fact::Drop{place,..}=>matches!(self.term(at),Some(TerminatorKind::Drop{place:q,..})
                    if PlaceId::new(self.tcx,*q).contains(&place.id)),
                Fact::Consumed{source,expansion_input:Some(d),macro_name,..}=> {
                    match (p.route.as_slice(),&d.destination,self.assignment(at)){
                        ([read,borrow,call],Recipient::Argument{slot,callee},Some((hidden,Rvalue::Use(Operand::Move(q))))) =>
                            *read==at && d.read==at && d.input.as_ref()==Some(&source.id)
                            && PlaceId::new(self.tcx,*q)==source.id
                            && macro_name.as_ref().is_some_and(|m|*callee==format!("{m}!"))
                            && self.assignment(*borrow).is_some_and(|(ptr,r)|
                                matches!(r,Rvalue::Ref(_,BorrowKind::Shared,from) if from==hidden) &&
                                arg(*call,*slot,&PlaceId::new(self.tcx,*ptr)) &&
                                self.definitions.get(&ptr.local).is_some_and(|defs|defs.as_slice()==[*borrow]) &&
                                self.definitions.get(&hidden.local).is_some_and(|defs|defs.as_slice()==[at]) &&
                                self.straight(at,*borrow).is_some() && self.straight(*borrow,*call).is_some()),
                        _=>false
                    }
                }
                Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Consumed{source,..}=>{
                    let moved=!matches!(p.fact,Fact::Copy{..});
                    let reads=uses.operands.get(&at).into_iter().flatten();
                    reads.into_iter().any(|(slot,mode)| *mode==moved && slot.as_ref()==Some(&source.id))
                },
                Fact::Borrow{loan,..}|Fact::Reserve{loan,..}=>loan_origin(loan)&&present(&loan.source.id)&&loan.issue==format!("{at:?}"),
                Fact::End{loan,..}|Fact::Activate{loan,..}|Fact::HeldThrough{loan,..}=>loan_origin(loan),
                Fact::LastUse{holder,..}=>uses.places.get(&at).is_some_and(|ps|ps.iter().any(|q|holder.id.contains(q))),
                Fact::Result{via:ResultPath::Portion{source,call,normal:returned,..},..}=>
                    normal.get(call)==Some(returned) && written(*call,&source.id) &&
                        p.route.first()==Some(call) && p.route.last()==Some(&at) && carries(&source.id,*call,at),
                Fact::Result{..}|Fact::Relay{..}=>normal.get(&at).is_some_and(|&b|succ.is_none_or(|to|to==b)),
                Fact::Parameter{part:None,dest,..}=>at==START_BLOCK.start_location() &&
                    self.mir.args_iter().any(|l|dest.id.local==l),
                Fact::Parameter{part:Some(field),dest,..}=>self.mir.args_iter().any(|l|l==field.source.local)
                    && written(at,&dest.id) && touches(at,&field.source),
                Fact::Store{dest,..}=>written(at,&dest.id),
                Fact::WriteThrough{dest,..}=>written(at,&dest.id) && dest.id.projection.iter().any(|q|matches!(q,crate::facts::EndProjection::Deref)),
                Fact::Duration{loan,holder,..}=>loan_origin(loan) && self.mir.local_decls.get(holder.id.local).is_some(),
                Fact::MacroInput{passed,loan,..}=>loan_origin(loan) && present(passed) && self.mir.source_info(at).span.from_expansion(),
                Fact::CheckedUse{place,moves,..}=>!moves.is_empty() &&
                    matches!(self.term(at),Some(TerminatorKind::Drop{place:root,replace:false,..})
                    if PlaceId::new(self.tcx,*root)==place.id && self.bwf.location_table.as_ref().zip(self.bwf.input_facts.as_ref()).is_some_and(|(t,f)|
                        f.var_dropped_at.iter().any(|&(l,k)|l==root.local&&t.to_location(k)==at))),
                Fact::NoPayload{subject,checked,..}=>*checked && matches!(self.term(at),Some(TerminatorKind::Drop{place,..})
                    if PlaceId::new(self.tcx,*place).contains(subject)),
                Fact::Yielded{dest,item,..}=>written(at,&dest.id) && touches(at,item),
                Fact::Signature{call,actual,argument,dest,second,..}=>argument.checked_sub(1).is_some_and(|i|arg(*call,i,actual))
                    && written(at,&dest.id) && second.as_ref().is_none_or(|(q,_)|arg(*call,1,q))
                    && (*call==at || normal.get(call).is_some_and(|&z| self.straight(z,at).is_some())) ,
                Fact::Constant{dest,operand}=>written(at,&dest.id) && self.assignment(at).is_some_and(|(_,rhs)|match rhs{
                    Rvalue::Aggregate(_,ops)=>ops.iter().nth(*operand).is_some_and(|v|self.primitive_constant(v)),
                    Rvalue::Use(op)=>*operand==0 && self.primitive_constant(op),
                    _=>false
                }),
                Fact::Join{place,incoming,..}=>{
                    // The cut may cross earlier nested merges. Every
                    // actual predecessor chain must hit a certified
                    // entry before a definition or use of this place.
                    let mut frontier:BTreeSet<_>=incoming.iter().map(|(k,_)|k.clone()).collect();
                    let mut seen=BTreeSet::new();
                    let mut work=vec![at];
                    let mut ok=at.statement_index==0 && frontier.len()>=2;
                    while let Some(to)=work.pop(){
                        if !seen.insert(to){continue}
                        if to==START_BLOCK.start_location(){ok=false;break}
                        for &x in self.prev.get(&to).into_iter().flatten(){
                            if self.real_edge(x,to) && !frontier.remove(&format!("{x:?} -> {to:?}")){
                                if written(x,&place.id){ok=false;break}
                                work.push(x)
                            }
                        }
                    }
                    ok && frontier.is_empty()
                },
                Fact::FieldsMoved{place,paths}=>!paths.is_empty() && paths.iter().all(|q|place.id.contains(q)) &&
                    uses.operands.get(&at).is_some_and(|ops|ops.iter().any(|(slot,moved)|*moved && slot.as_ref().is_some_and(|q|place.id.contains(q)))),
                Fact::CallerBoundary{holder,slot,boundary}=>self.input_slot(&holder.id,*slot).is_some() &&
                    succ.is_none_or(|z|self.real_edge(at,z) || matches!(boundary,Boundary::Unwind{..}|Boundary::Slot{unwind:true,..}) &&
                        matches!(self.term(at),Some(TerminatorKind::Call{target:None,unwind:UnwindAction::Cleanup(bb),..}) if bb.start_location()==z && self.mir[*bb].is_cleanup)) && (self.reachable.contains(&at)||self.mir[at.block].is_cleanup),
                Fact::Handoff{delivery:d}=>{
                    let destination=p.delivery().is_some_and(|last|match &d.destination{
                        Recipient::Binding{root,dest}=>written(last,root) && root.contains(&dest.id),
                        Recipient::Argument{slot,..}=>matches!(self.term(last),Some(TerminatorKind::Call{args,..}) if *slot<args.len()),
                    });
                    let issued=if let Some(Parcel::YieldLoan{index,region,kind})=d.parcel {
                        let issue=format!("{:?}",d.read);
                        uses.refs.get(&issue).is_some_and(|(at,vid,q,k)| *at==d.read && *vid==region &&
                            Some(q)==d.input.as_ref() && *k==kind && self.bwf.borrow_set.location_map().get_index_of(at)==index)
                    }else{true};
                    issued && destination && p.route.contains(&d.read) && d.input.as_ref().is_none_or(|q|touches(d.read,q)
                        || d.definitions.iter().any(|&x| p.route.contains(&x) && touches(x,q))
                        || matches!(d.parcel,Some(Parcel::Calculation{..})) &&
                            p.route.first().is_some_and(|&first|touches(first,q) && carries(q,first,d.read)))
                },
                Fact::Access{place,span,..}=>span.samples>0 && self.mir.local_decls.get(place.id.local).is_some()
                    && self.reachable.contains(&at) && succ.is_none_or(|z|self.real_edge(at,z)),
            };
            if !valid{
                gaps.push(json!({"node":p.node,"body":p.domain.body.def_index(),"reason":"compiler occurrence mismatch","witness":format!("{:?}",p.domain.witness),"fact":p.fact}));
                return false
            }
            let Some(n)=nodes.get(p.node) else{return matches!(p.domain.mark,MarkRef::Operand(_))};
            if n.attribute("data-rv-kind")!=Some("dot")||p.capture.is_some(){return true}
            let local=n.attribute("data-rv-v2-local").and_then(|v|v.parse::<u32>().ok()).map(Local::from_u32);
            let subject=match &p.fact{
                Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Output{source,..}=>&source.id,
                Fact::End{link:Some(EndLink::Shared{input,..}|EndLink::Signature{input,..}),..}=>&input.source.id,
                Fact::End{loan,..}|Fact::Reserve{loan,..}|Fact::Borrow{loan,..}=>loan.via.as_ref().map_or(&loan.source.id,|v|&v.base.id),
                Fact::Drop{place,temporary:false,..}|Fact::StorageEnd{place}=>&place.id,
                Fact::Drop{decision:DropDecision::Alongside{other,..},..}=>&other.id,
                Fact::Join{place,..}|Fact::FieldsMoved{place,..}=>&place.id,
                Fact::Store{dest,..}|Fact::WriteThrough{dest,..}=>&dest.id,
                _=>return true,
            };
            if local.is_some_and(|l|l!=subject.local){
                // A folded exit also carries the retiring participants
                // on that *same* selected edge. Rebind the printed
                // occurrence to the issue and both real endpoints.
                if let (Fact::End{loan,..},Some(to))=(&p.fact,succ){
                    if self.real_edge(at,to) && p.context.contains(&Cut::OnEdge(at,to)) &&
                        n.attribute("data-rv-effect").is_some_and(|tokens|{
                            let key=format!("BorrowEnd@{at:?}~{to:?}/loan");
                            tokens.split_whitespace().filter_map(|x|x.strip_prefix(&key))
                                .filter_map(|x|x.parse::<usize>().ok()).any(|k|loan.index.is_none_or(|i|i==k))
                        }){return true}
                }
                gaps.push(json!({"node":p.node,"body":p.domain.body.def_index(),"reason":"column mismatch","column":local.map(Local::as_u32),"witness":format!("{:?}",p.domain.witness),"fact":p.fact}));
                return false;
            }
            true
        });
    }
}

// A compiler local is the identity, even when two loops or two
// mutually exclusive arms use the same spelling. A depth suffix
// already separates lexical shadows. For duplicate display names
// require distinct sibling debug scopes or one identical HIR binding
// lowered more than once. A source line never disambiguates a name.
pub(super) fn separate(mir: &Body<'_>, locals: &[Local]) -> bool {
    let mut proven = Vec::new();
    for &l in locals {
        let decl = &mir.local_decls[l];
        let LocalInfo::User(BindingForm::Var(var)) = decl.local_info() else {
            return false;
        };
        let mut debug = mir.var_debug_info.iter().filter(|d| {
            matches!(d.value,
            VarDebugInfoContents::Place(p) if p.as_local()==Some(l))
        });
        let Some(d) = debug.next() else { return false };
        if debug.next().is_some() || d.source_info.span.is_dummy() {
            return false;
        }
        let mut scopes = Vec::new();
        let scope = d.source_info.scope;
        let mut current = Some(scope);
        while let Some(a) = current {
            scopes.push(a);
            current = mir.source_scopes[a].parent_scope;
        }
        let alias = (!var.pat_span.is_dummy()
            && !var.pat_span.from_expansion()
            && !d.source_info.span.from_expansion())
        .then_some((d.name, d.source_info.span, var.pat_span));
        proven.push((scope, scopes, alias));
    }
    proven.iter().enumerate().all(|(i, (a, anc, alias))| {
        proven[..i].iter().all(|(b, other, peer)| {
            (!anc.contains(b) && !other.contains(a)) || (alias.is_some() && alias == peer)
        })
    })
}
