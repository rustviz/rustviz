//! Rebind printable witnesses after folding and protocol rewrites.
//! Start from rustc's operands (including implicit operations), not
//! the Site arena. Check the painter's separate column, samples and
//! occurrence tokens. A renderer-proposed bb, without the operation
//! that establishes the claim at that bb, cannot authorize text.
use super::*;
use rustc_middle::mir::visit::{PlaceContext, Visitor};
pub(super) struct Uses<'tcx> {
    // One body, one set of HIR identities for the registered columns.
    pub(super) shadow_sites: std::cell::OnceCell<BTreeMap<Local, (rustc_hir::HirId, captions::shadow::Site)>>,
    // A closure can use a captured binding on many marks. Cache only
    // its root label, keyed by the original HIR binding in this proof.
    pub(super) captured_labels: std::cell::RefCell<std::collections::HashMap<rustc_hir::HirId, String>>,
    pub(super) touches:BTreeMap<Local,BTreeSet<Location>>,
    pub(super) drops:BTreeMap<Local,BTreeSet<Location>>,
    pub(super) calls:BTreeSet<Location>,
    returns:BTreeSet<Location>,
    joins:BTreeSet<Location>,
    tcx: TyCtxt<'tcx>,
    places: BTreeMap<Location, Vec<PlaceId>>,
    pub(super) environment: BTreeMap<PlaceId, Place<'tcx>>,
    pub(super) refs: BTreeMap<String, (Location, u32, PlaceId, LoanKind)>,
    pub(super) storage: BTreeSet<(Local, Location)>,
    pub(super) operands: BTreeMap<Location, Vec<(Option<PlaceId>, bool)>>,
}
impl<'tcx> Visitor<'tcx> for Uses<'tcx> {
    fn visit_operand(&mut self, op:&Operand<'tcx>,at:Location) {
        self.operands.entry(at).or_default().push((op.place().map(|p|PlaceId::new(self.tcx,p)),matches!(op,Operand::Move(_))));
        self.super_operand(op,at);
    }
    fn visit_place(&mut self, p: &Place<'tcx>, _: PlaceContext, at: Location) {
        if p.local.index()==1 && !p.projection.is_empty(){
            self.environment.insert(PlaceId::new(self.tcx,*p), *p);
        }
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
            shadow_sites: Default::default(),
            captured_labels: Default::default(),
            refs: BTreeMap::new(),
            tcx,
            touches:BTreeMap::new(),drops:BTreeMap::new(),calls:BTreeSet::new(),returns:BTreeSet::new(),joins:BTreeSet::new(),
            places: BTreeMap::new(),
            environment: BTreeMap::new(),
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
            Question::Column(..)|Question::Access(..)|Question::MergedAccess(..)|Question::Meet(..)|Question::ExitJoin(..)=>None,
        }
    }

    pub(super) fn guard_binding(&self,at:Location,source:&PlaceId)->Option<(PlaceId,String)>{
        let (tmp,Rvalue::Ref(_,BorrowKind::Shared,q))=self.assignment(at)? else{return None};
        let l=tmp.as_local()?;
        if !self.mir.local_decls[l].is_ref_for_guard() || PlaceId::new(self.tcx,*q)!=*source{return None}
        let name=self.mir.var_debug_info.iter().find_map(|d|
             matches!(d.value,VarDebugInfoContents::Place(v) if v==*tmp).then(||d.name.to_string()))?;
        Some((PlaceId::local(l),name))
    }
    pub(super) fn invalid_choice(&self, to:Location)->bool{
        let b=&self.mir[to.block];
        matches!(b.terminator().kind,TerminatorKind::Unreachable) &&
          b.statements.iter().all(|s|matches!(s.kind,StatementKind::FakeRead(_)|StatementKind::PlaceMention(_)|StatementKind::Nop))
    }
    pub(super) fn bind(
        &self,
        proofs: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        extra:&marks::Extra<'_>,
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
        let mut live=proofs.iter().any(|p|matches!(p.fact,Fact::DirectLimit{..}|Fact::LastUse{..}|Fact::CallerBoundary{boundary:Boundary::Demand{..}|Boundary::Both,..})).then(||
            MaybeLiveLocals.iterate_to_fixpoint(self.tcx,self.mir,None).into_results_cursor(self.mir));
        let input=proofs.iter().any(|p|matches!(p.fact,Fact::CallerBoundary{boundary:Boundary::Demand{..},..}))
            .then(||self.local_demands(None)).flatten();
        proofs.retain(|p|{

            if let Fact::ReferenceType{place}=&p.fact {
                // Reproject the actual declaration. A type fact cannot
                // certify an access, a lifetime, or a loan endpoint.
                return matches!(p.domain.mark,MarkRef::Stroke{..}|MarkRef::Piece{..})
                    && self.mir.local_decls.get(place.id.local).is_some()
                    && state::State::product_place(self,&place.id).is_some_and(|q|
                        matches!(q.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                        && self.named(q).is_none_or(|name|name==*place))
            }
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
                if let Some(h)=&loan.reborrow_through{
                    if loan.index.is_some() || h.ty==Category::Value || !h.id.projection.is_empty() ||
                       h.id.local!=loan.source.id.local || loan.source.id.projection.as_slice()!=[crate::facts::EndProjection::Deref] ||
                       !self.mir.local_decls[h.id.local].ty.is_ref() || self.named(Place::from(h.id.local)).as_ref()!=Some(h){return false}
                }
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
            if let Some(label)=&p.execution.result_type{
                let slot=match p.fact(){
                    Fact::Store{dest,..}|Fact::Result{dest,via:ResultPath::Scratch,..}=>&dest.id,
                    Fact::Result{via:ResultPath::Prepared{slot,..},..}=>slot,
                    _=>return false
                };
                let Some(dst)=self.assignment(at).map(|a|a.0).or_else(||match self.term(at)?{
                    TerminatorKind::Call{destination,target:Some(_),..}=>Some(*destination),_=>None
                }) else{return false};
                if !PlaceId::new(self.tcx,dst).contains(slot) ||
                    !state::State::product_place(self,slot)
                        .or_else(||(PlaceId::new(self.tcx,dst)==*slot).then_some(dst))
                        .is_some_and(|q|self.value_label(q).as_ref()==Some(label)){return false}
            }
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
            if let Some(input)=&p.execution.mutable_input{
                let Some((issue,bd))=self.bwf.borrow_set.location_map().get_index(input.loan) else{return false};
                if *issue!=input.reserve || !matches!(bd.activation_location(),TwoPhaseActivation::ActivatedAt(x) if x==input.activation)
                    || normal.get(&input.activation)!=Some(&input.after) || !written(input.reserve,&input.passed)
                    || !arg(input.activation,0,&input.passed) || self.mutable_input(p).as_ref()!=Some(input){return false}
            }
            let supplied=|build:Location,passed:&Passed| {
                let Some((slot,_))=self.assignment(build) else{return false};
                let Some(call)=self.consumer(build,*slot) else{return false};
                let Some(TerminatorKind::Call{func,args,..})=self.term(call) else{return false};
                passed.at==format!("{call:?}") && self.callee(call,func).as_ref()==Some(&passed.callee) &&
                    passed.argument.checked_sub(1).and_then(|i|args.get(i))
                        .is_some_and(|a|matches!(a.node,Operand::Move(q) if q==*slot)) &&
                    build.dominates(call,self.mir.basic_blocks.dominators())
            };
            if let (Fact::Borrow{to:Some(Destination::Call{callee,argument,at:end,..}),usage:None,..},[a,b])=(&p.fact,p.route.as_slice()){
                if *a!=at || end!=&format!("{b:?}") ||
                    !supplied(at,&Passed{at:end.clone(),callee:callee.clone(),argument:*argument}){return false}
            }
            if let Fact::Store{origin:Some(StoreOrigin::Aggregate{expanded:Some(field),..}),..}=&p.fact{
                if self.macro_field(at).as_ref()!=Some(field){return false}
            }
            if let Fact::Borrow{usage:Some(u@BorrowUse::MacroTuple{..}),..}=&p.fact{
                if self.packed_borrow(at).as_ref()!=Some(u){return false}
            }
            if let Some(receipt)=&p.execution.called {
                if self.called_result(p).as_ref()!=Some(receipt){return false}
            }
            if let Some(input)=&p.execution.supplied {
                if !input.build.dominates(at,self.mir.basic_blocks.dominators()) ||
                    input.argument==0 || !arg(at,input.argument-1,&input.slot) ||
                    self.empty_input(p).as_ref()!=Some(input){return false}
            }
            let valid=match &p.fact{
                Fact::StaticInit{dest,hash,mutable,value}=>self.check_static_initializer(p, dest, *hash, *mutable, value, extra),
                Fact::StaticAccess{..}=>self.check_static_access(p, at, extra, nodes),
                Fact::Caption{label}=>self.check_caption(label,at,nodes.get(p.node).copied(),extra),
                Fact::Constructed{passed,slot,adt,tag,variant,fields,tuple}=>{
                    matches!(p.route.as_slice(),[build,call] if *call==at && succ.is_none() &&
                        passed.at==format!("{at:?}") && supplied(*build,passed) && present(slot) &&
                        matches!(self.assignment(*build),Some((s,Rvalue::Aggregate(k,ops))) if PlaceId::new(self.tcx,*s)==*slot &&
                            ops.len()==*fields && matches!(**k,AggregateKind::Adt(def,t,_,_,None) if t.index()==*tag &&
                            self.tcx.item_name(def).as_str()==adt && {
                                let v=self.tcx.adt_def(def).variant(t);
                                v.ctor.is_some()==*tuple && v.name.as_str()==variant && v.fields.len()==*fields
                            })))
                }
                Fact::Borrow{loan,usage:Some(BorrowUse::Environment{aggregate,passed:Some(passed),owner,field,..}),..}=>
                    loan_origin(loan) && present(&loan.source.id) && loan.issue==format!("{at:?}") &&
                    supplied(*aggregate,passed) && matches!(self.assignment(*aggregate),Some((_,Rvalue::Aggregate(k,ops)))
                        if matches!(**k,AggregateKind::Closure(id,_) if id.index.as_u32()==*owner) &&
                            self.assignment(at).is_some_and(|(temp,_)|ops.iter().nth(*field).and_then(Operand::place)==Some(*temp))),
                Fact::Activate{loan,site:ActivationSite::SavedArgument(arg),method:None}=>loan_origin(loan) &&
                    loan.index.and_then(|i|self.bwf.borrow_set.location_map().get_index(i)).is_some_and(|(&start,bd)|{
                        bd.activation_location()==TwoPhaseActivation::ActivatedAt(at) && p.route==[start,at] &&
                            self.live_since(start,None,bd.region().as_u32(),at) && supplied(start,arg) &&
                            self.passed_value(start,bd.assigned_place()).as_ref()==Some(arg)
                    }),
                Fact::Activate{loan,site:ActivationSite::Saved,method}=>loan_origin(loan) &&
                    loan.index.and_then(|i|self.bwf.borrow_set.location_map().get_index(i)).is_some_and(|(&start,bd)|{
                        let saved=bd.assigned_place();
                        bd.activation_location()==TwoPhaseActivation::ActivatedAt(at) && p.route==[start,at] &&
                            self.live_since(start,None,bd.region().as_u32(),at) &&
                            matches!(self.term(at),Some(TerminatorKind::Call{args,..}) if
                                matches!(args.first().map(|a|&a.node),Some(Operand::Move(q)) if *q==saved)
                                && args.iter().filter(|a|a.node.place()==Some(saved)).count()==1) &&
                            method.as_ref().is_some_and(|m|m.receiver==PlaceId::new(self.tcx,saved) &&
                                self.activation_method(start,at).as_ref()==Some(m))
                    }),
                Fact::Activate{loan,site:ActivationSite::SliceInput(passed),..}=>loan_origin(loan) && supplied(at,passed) &&
                    matches!(self.assignment(at),Some((_,Rvalue::Cast(CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize,_),op,target)))
                        if matches!(target.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_slice()) &&
                            loan.index.and_then(|i|self.bwf.borrow_set.location_map().get_index(i)).is_some_and(|(_,bd)|
                                op.place()==Some(bd.assigned_place()) && bd.activation_location()==TwoPhaseActivation::ActivatedAt(at))),

                Fact::TestRead{source}=>p.route.as_slice()==[at] && self.reachable.contains(&at) &&
                    matches!(self.term(at),Some(TerminatorKind::SwitchInt{discr:Operand::Copy(place),..})
                        if source.id==PlaceId::new(self.tcx,*place) && self.named(*place).as_ref()==Some(source)
                            && place.ty(self.mir,self.tcx).ty.is_primitive_ty()),
                // A lifetime certificate can only be attached by the
                // paired edge replay after its anchor passed this check.
                Fact::ReferenceType{..}|Fact::RegionEnd{..}|Fact::Shadow{..}|Fact::CopyBehavior{..}=>false,
                Fact::Output{source,..}=>p.route.first().is_some_and(|read|
                    uses.places.get(read).is_some_and(|ps|ps.contains(&source.id)) &&
                    self.assignment(at).is_some_and(|(root,_)|root.as_local()==Some(RETURN_PLACE))),
                Fact::StaticCopy{source,address,initialized,..}=>present(source) &&
                    self.constant_static(source,*address)==*initialized && p.route.as_slice()==[*address,at],
                Fact::StorageEnd{place,parameter:true,initialized}=>*initialized==Some(true) &&
                    self.mir.args_iter().any(|l|l==place.id.local) && self.parameter(place.id.local).as_ref()==Some(place) &&
                    self.mir.local_decls[place.id.local].is_user_variable() && uses.returns.contains(&at) &&
                    self.reachable.contains(&at) && !self.mir[at.block].is_cleanup,
                Fact::StorageEnd{place,initialized,parameter:false}=>uses.storage.contains(&(place.id.local,at)) &&
                    *initialized==self.was_bound(place.id.local,at),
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
                    if matches!(p.fact,Fact::Move{to:Destination::Return,..}|Fact::Copy{to:Destination::Return,..}) &&
                        p.capture.is_some(){
                        // The closure field itself must supply _0. No
                        // second write or move out on the normal tail.
                        let Some((dst,Rvalue::Use(arg)))=self.assignment(at) else{return false};
                        if dst.as_local()!=Some(RETURN_PLACE) || arg.place().map(|q|PlaceId::new(self.tcx,q))!=Some(source.id.clone()){
                            return false
                        }
                        let mut seen=BTreeSet::new();
                        let mut x=at;
                        loop{
                            let Some([y])=self.next.get(&x).map(Vec::as_slice) else{return false};
                            x=*y;
                            if !seen.insert(x){return false}
                            if matches!(self.term(x),Some(TerminatorKind::Return)){break}
                            if uses.touches.get(&RETURN_PLACE).is_some_and(|s|s.contains(&x)){return false}
                        }
                    }
                    let reads=uses.operands.get(&at).into_iter().flatten();
                    reads.into_iter().any(|(slot,mode)| *mode==moved && slot.as_ref()==Some(&source.id))
                },
                Fact::Borrow{loan,to:Some(Destination::Return),usage:Some(usage @ BorrowUse::Returned{..}),..}=>
                    loan_origin(loan) && present(&loan.source.id) && loan.issue==format!("{at:?}") &&
                    self.returned_chain(at).is_some_and(|(u,route)|u==*usage && route==p.route),
                Fact::GuardView{slot,source,binding,copy}=>{
                    let l=binding.id.local;
                    let ty=self.mir.local_decls[l].ty;
                    matches!(self.mir.local_decls[slot.local].local_info(),
                        LocalInfo::User(BindingForm::RefForGuard(actual)) if *actual==l) &&
                    self.guard_binding(at,source)==Some((slot.clone(),binding.name.clone())) &&
                    self.named(Place::from(l)).as_ref()==Some(binding) &&
                    present(source) && written(at,slot) &&
                    self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),self.tcx.erase_and_anonymize_regions(ty))==*copy
                }
                Fact::Borrow{loan,usage:Some(BorrowUse::Guard{slot,binding}),..}=>
                    loan_origin(loan)&&present(&loan.source.id)&&loan.issue==format!("{at:?}") &&
                    self.guard_binding(at,&loan.source.id).as_ref()==Some(&(slot.clone(),binding.clone())),
                Fact::Borrow{loan,..}|Fact::Reserve{loan,..}=>loan_origin(loan)&&present(&loan.source.id)&&loan.issue==format!("{at:?}"),
                Fact::End{loan,..}|Fact::Activate{loan,..}|Fact::HeldThrough{loan,..}=>loan_origin(loan),
                Fact::DirectLimit{holder,limit:ReferenceLimitKind::Mention,exposed}=>{
                    let l=holder.id.local;
                    let Some(StatementKind::PlaceMention(q))=self.mir[at.block].statements.get(at.statement_index).map(|s|&s.kind) else{return false};
                    if !q.is_indirect() || q.local!=l || !self.mir.local_decls[l].ty.is_ref()
                        || self.named(Place::from(l)).as_ref()!=Some(holder) || *exposed!=self.exposed.contains(&l){return false}
                    let Some(input)=self.bwf.input_facts.as_ref() else{return false};
                    let Some(table)=self.bwf.location_table.as_ref() else{return false};
                    input.var_used_at.iter().any(|&(x,point)| x==l && table.to_location(point)==at)
                        && self.move_counterexample(l,at.successor_within_block()).is_none()
                }
                Fact::DirectLimit{holder,limit:kind @ (ReferenceLimitKind::Unread|ReferenceLimitKind::UnreadResult),exposed}=>{
                    let l=holder.id.local;
                    let Some(flow)=live.as_mut() else{return false};
                    if *exposed || self.exposed.contains(&l)
                        || !self.mir.local_decls[l].ty.is_ref() || !self.mir.local_decls[l].is_user_variable()
                        || self.named(Place::from(l)).as_ref()!=Some(holder) || !written(at,&holder.id){return false}
                    let normal=match (kind,succ,self.term(at)){
                        (ReferenceLimitKind::UnreadResult,Some(next),Some(TerminatorKind::Call{destination,target:Some(bb),..}))
                            if destination.as_local()==Some(l) && next==bb.start_location()=>next,
                        (ReferenceLimitKind::Unread,None,_) if self.assignment(at).is_some_and(|(q,_)|q.as_local()==Some(l))=>at.successor_within_block(),
                        _=>return false,
                    };
                    // The first genuine operation after an initializer
                    // must have no demand on this definition. Rewalk the
                    // suffix, including back edges, from the MIR target.
                    let mut start=normal;
                    let mut checked=false;
                    for s in self.mir[normal.block].statements.iter().skip(normal.statement_index){
                        match &s.kind{
                            StatementKind::StorageDead(x) if *x!=l && !checked=>(),
                            StatementKind::FakeRead(r) if !checked && matches!(r.0,FakeReadCause::ForLet(None))
                                && r.1.as_local()==Some(l)=>checked=true,
                            StatementKind::AscribeUserType(a,_) if a.0.as_local()==Some(l)=>{
                                start=start.successor_within_block();
                                break
                            }
                            _=>break,
                        }
                        start=start.successor_within_block();
                    }
                    flow.seek_after_primary_effect(start);
                    if flow.get().contains(l){return false}
                    let mut work=vec![start];
                    let mut seen=BTreeSet::new();
                    while let Some(x)=work.pop(){
                        if !seen.insert(x){continue}
                        if self.raw.mir.steps[&loc(x)].uses.contains(&l.as_u32()){return false}
                        if uses.storage.contains(&(l,x)) ||
                            self.assignment(x).is_some_and(|(q,_)|q.as_local()==Some(l)) ||
                            matches!(self.term(x),Some(TerminatorKind::Call{destination,..}) if destination.as_local()==Some(l)){continue}
                        work.extend(self.next.get(&x).into_iter().flatten().copied());
                    }
                    true
                }
                Fact::DirectLimit{holder,limit:ReferenceLimitKind::Pattern|ReferenceLimitKind::TestedLocal,..}=>{
                    let MarkWitness::Edge(from,to)=p.domain.witness else{return false};
                    let Some(TerminatorKind::FalseEdge{real_target,imaginary_target})=self.term(from) else{return false};
                    let l=holder.id.local;
                    let Some(flow)=live.as_mut() else{return false};
                    flow.seek_after_primary_effect(from);
                    if !flow.get().contains(l){return false}
                    flow.seek_after_primary_effect(imaginary_target.start_location());
                    if !flow.get().contains(l){return false}
                    flow.seek_after_primary_effect(to);
                    !flow.get().contains(l) && from==at && real_target.start_location()==to &&
                        self.mir.local_decls[l].ty.is_ref() && match p.fact{
                            Fact::DirectLimit{limit:ReferenceLimitKind::Pattern,..}=>self.mir.args_iter().any(|a|a==l),
                            _=>from.statement_index==0 && l.index()>self.mir.arg_count && !self.exposed.contains(&l)
                                && self.prev.get(&at).is_some_and(|incoming|matches!(incoming.as_slice(),[split]
                                    if self.real_edge(*split,at) && matches!(self.term(*split),
                                        Some(TerminatorKind::SwitchInt{discr,..}) if discr.place().is_some_and(|q|
                                            q.local==l && q.is_indirect() && uses.operands.get(split).is_some_and(|ops|ops.iter().any(|(slot,_)|slot.as_ref()==Some(&PlaceId::new(self.tcx,q))))))))
                        }
                }
                Fact::DirectLimit{holder,limit:ReferenceLimitKind::Branch,..}=>{
                    let MarkWitness::Edge(from,to)=p.domain.witness else{return false};
                    let l=holder.id.local;
                    let Some(flow)=live.as_mut() else{return false};
                    flow.seek_after_primary_effect(to);
                    !flow.get().contains(l) && from==at && self.real_edge(from,to) &&
                        !self.invalid_choice(to) && self.mir.local_decls[l].ty.is_ref() &&
                        matches!(self.term(from),Some(TerminatorKind::SwitchInt{targets,..}) if
                            targets.all_targets().iter().any(|&bb|{
                                let z=bb.start_location();
                                flow.seek_after_primary_effect(z);
                                z!=to && flow.get().contains(l) && !self.invalid_choice(z)
                            }))
                }
                Fact::DirectLimit{holder,..}|Fact::LastUse{holder,..}=>{
                    let l=holder.id.local;
                    let Some(flow)=live.as_mut() else{return false};
                    flow.seek_after_primary_effect(at);
                    let before=flow.get().contains(l);
                    flow.seek_before_primary_effect(at);
                    let updated=matches!(p.fact,Fact::DirectLimit{limit:ReferenceLimitKind::Updated,..});
                    before && self.mir.local_decls[l].ty.is_ref() &&
                       (updated || !flow.get().contains(l)) &&
                       (!updated || written(at,&holder.id)) &&
                       uses.places.get(&at).is_some_and(|ps|ps.iter().any(|q|holder.id.contains(q))) &&
                       match p.fact{
                          Fact::DirectLimit{exposed,..}=>exposed==self.exposed.contains(&l),
                          _=>!self.exposed.contains(&l),
                       }
                },
                Fact::Result{dest,via:ResultPath::Deref{receiver,borrow,target,produced},..}=>{
                    match self.term(at){
                        Some(TerminatorKind::Call{func,args,destination,target:Some(next),..})
                            if args.len()==1 && written(at,&dest.id)
                                && PlaceId::new(self.tcx,*destination)==dest.id
                                && matches!(destination.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m)
                                    if (func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id)).is_some_and(|id|
                                        self.tcx.is_lang_item(id,if m.is_mut(){rustc_hir::LangItem::DerefMut}else{rustc_hir::LangItem::Deref}))))
                                && self.deref_target(func,*destination)==*target
                                && succ==Some(next.start_location()) => match (receiver,borrow,p.route.as_slice()){
                                    (Some(from),Some(issue),[chain @ ..,a,b]) if *b==at && format!("{a:?}")==*issue=>{
                                        // Rebuild the projection in evaluation order,
                                        // starting at the original borrow.
                                        (|| {
                                            let mut current=None;
                                            for &step in chain.iter().chain([a]){
                                                let (dst,Rvalue::Ref(_,_,q))=self.assignment(step)? else{return None};
                                                let l=dst.as_local()?;
                                                if self.definitions.get(&l)?.as_slice()!=[step]
                                                    || self.mir.local_decls[l].is_user_variable(){return None}
                                                let value=match current{
                                                    None=>*q,
                                                    Some((previous,local,base))=>{
                                                        self.straight(previous,step)?;
                                                        if q.local!=local{return None}
                                                        let [ProjectionElem::Deref,suffix @ ..]=&q.projection[..] else{return None};
                                                        let root:Place<'_>=base;
                                                        root.project_deeper(suffix,self.tcx)
                                                    }
                                                };
                                                current=Some((step,l,value));
                                            }
                                            let (_,id,source)=current?;
                                            self.straight(*a,at)?;
                                            if let Some(producer)=produced{
                                                let first=*chain.first().unwrap_or(a);
                                                let defining=self.prior(Place::from(source.local),first)?;
                                                let TerminatorKind::Call{destination,func,target:Some(next),..}=self.term(defining)? else{return None};
                                                if destination.as_local()!=Some(source.local)
                                                    || self.callee(defining,func)?!=producer.callee || format!("{defining:?}")!=producer.producer
                                                    || self.computed_receiver(source,first)?!=(from.clone(),producer.clone()){return None}
                                                self.straight(next.start_location(),first)?;
                                            }
                                            (PlaceId::new(self.tcx,source)==from.id &&
                                                args[0].node.place()?.as_local()==Some(id)).then_some(())
                                        })().is_some()
                                    }
                                    (None,None,[b])=>*b==at && produced.is_none(),
                                    _=>false,
                                },
                        _=>false,
                    }
                },
                Fact::Result{via:ResultPath::EarlyReturn{branch,input,residual,moves_parse_error,..},dest,..}=>
                    (!moves_parse_error || self.failure(at).is_some_and(|(fact,route,_)|fact==p.fact && route==p.route)) &&
                    normal.get(&at)==succ.as_ref() && succ.is_some() &&
                    dest.id==PlaceId::local(RETURN_PLACE) && p.route.first()==Some(branch) && p.route.last()==Some(&at)
                    && matches!(self.term(*branch),Some(TerminatorKind::Call{destination,args,..})
                        if destination.as_local()==Some(residual.local) && args.len()==1 &&
                        args[0].node.place().is_some_and(|q|PlaceId::new(self.tcx,q)==*input))
                    && p.route.get(2).is_some_and(|&first|touches(first,residual) && carries(residual,first,at))
                    && matches!(self.term(at),Some(TerminatorKind::Call{func,destination,..})
                        if destination.as_local()==Some(RETURN_PLACE) && func.const_fn_def().is_some_and(|(id,_)|
                            self.tcx.is_lang_item(id,rustc_hir::LangItem::TryTraitFromResidual))),
                Fact::Result{via:ResultPath::Portion{source,call,normal:returned,..},..}=>
                    normal.get(call)==Some(returned) && written(*call,&source.id) &&
                        p.route.first()==Some(call) && p.route.last()==Some(&at) && carries(&source.id,*call,at),
                Fact::Result{dest,via:ResultPath::Prepared{slot,store},..}=>{
                    let Some(TerminatorKind::Call{destination,target:Some(next),..})=self.term(at) else{return false};
                    normal.get(&at)==Some(&next.start_location()) && succ.is_none_or(|to|to==next.start_location()) &&
                        PlaceId::new(self.tcx,*destination)==*slot && self.first_after(at,*destination)==Some(*store) &&
                        written(*store,&dest.id) && uses.operands.get(store).is_some_and(|ops|
                            ops.iter().filter(|(input,_)|input.as_ref()==Some(slot)).count()==1)
                }
                Fact::Result{..}|Fact::Relay{..}=>normal.get(&at).is_some_and(|&b|succ.is_none_or(|to|to==b)),
                Fact::Parameter{part:None,dest,..}=>at==START_BLOCK.start_location() &&
                    self.mir.args_iter().any(|l|dest.id.local==l),
                Fact::Parameter{part:Some(field),dest,..}=>self.mir.args_iter().any(|l|l==field.source.local)
                    && written(at,&dest.id) && touches(at,&field.source)
                    && self.assignment(at).is_some_and(|(_,rv)|match rv{
                        Rvalue::Use(Operand::Copy(_))=>!field.borrowed && field.copied,
                        Rvalue::Use(Operand::Move(_))=>!field.borrowed && !field.copied,
                        Rvalue::Ref(..)=>field.borrowed && !field.copied,
                        _=>false,
                    }),
                Fact::Store{dest,..}=>written(at,&dest.id) && p.execution.scalar.as_ref().is_none_or(|label|{
                    let Some((dst,_))=self.assignment(at) else{return false};
                    PlaceId::new(self.tcx,*dst).contains(&dest.id) &&
                        state::State::product_place(self,&dest.id).is_some_and(|q|q.ty(self.mir,self.tcx).ty.to_string()==*label)
                }),
                Fact::IndirectWrite{slot,..}=>written(at,slot) &&
                    self.indirect_write(at).is_some_and(|(fact,path,edge)|fact==p.fact && path==p.route && edge==succ),
                Fact::ReferentWrite{dest,holder,target,issue,..}=>{
                    written(at,&dest.id) && holder.id.local==dest.id.local &&
                      matches!(self.assignment(*issue),Some((h,Rvalue::Ref(_,BorrowKind::Mut{..},q))) if
                         h.as_local()==Some(holder.id.local) && PlaceId::new(self.tcx,*q).contains(&target.id)) &&
                      self.referent_write(at).is_some_and(|(actual,path,z)| actual==p.fact && path==p.route && z==succ)
                }
                Fact::WriteThrough{dest,closure}=>written(at,&dest.id) && dest.id.projection.iter().any(|q|matches!(q,crate::facts::EndProjection::Deref))
                    && closure.as_ref().is_none_or(|(field,name)|self.assignment(at).is_some_and(|(q,_)|
                        self.environment(*q).is_some_and(|(n,label,i,mode,kind)|q.projection.len()==n && i==*field && label==*name &&
                            kind==ty::ClosureKind::FnMut && matches!(mode,ty::UpvarCapture::ByRef(ty::BorrowKind::Mutable))))),
                Fact::Duration{loan,holder,..}=>loan_origin(loan) && self.mir.local_decls.get(holder.id.local).is_some(),
                Fact::MacroInput{passed,loan,producer,source_call,..}=>loan_origin(loan) && present(passed)
                    && self.mir.source_info(at).span.from_expansion()
                    && match (producer,source_call.as_slice()){
                        (None,[])=>true,
                        (Some(name),[call])=>matches!(self.term(*call),
                            Some(TerminatorKind::Call{func,destination,target:Some(target),..})
                            if PlaceId::new(self.tcx,*destination)==loan.source.id
                            && self.callee(*call,func).as_ref()==Some(name)
                            && p.route.first().is_some_and(|issue|self.run(target.start_location(),*issue).is_some()
                                && (self.prior(*destination,*issue)==Some(*call)
                                    || self.fresh_borrowed_output(*call,*destination,*issue)))) ,
                        _=>false,
                    },
                Fact::CheckedUse{place,moves,cleanup,..}=>cleanup.as_ref().map_or(!moves.is_empty(),|(call,first,_)|{
                    p.route.first().is_some_and(|&start|*call==format!("{start:?}") &&
                        self.explicit_unwind(start,at).is_some_and(|(entry,steps)|
                            *first==format!("{entry:?}") && p.route==steps))
                }) &&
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
                Fact::PartTaken{place,part,..}=>place.id.contains(&part.id) && part.id!=place.id &&
                    uses.operands.get(&at).is_some_and(|ops|ops.iter().any(|(q,m)|*m && q.as_ref()==Some(&part.id))),
                Fact::FieldsMoved{place,paths}=>!paths.is_empty() && paths.iter().all(|q|place.id.contains(q)) &&
                    uses.operands.get(&at).is_some_and(|ops|ops.iter().any(|(slot,moved)|*moved && slot.as_ref().is_some_and(|q|place.id.contains(q)))),
                Fact::CallerBoundary{holder,slot,boundary:Boundary::Demand{before,during,branch}}=>{
                    let (Some(flow),Some(to),Some(scope))=(live.as_mut(),succ,input.as_ref()) else{return false};
                    let l=holder.id.local;
                    flow.seek_after_primary_effect(to);
                    !flow.get().contains(l) && self.input_slot(&holder.id,*slot).is_some() &&
                    self.real_edge(at,to) && self.reachable.contains(&at) &&
                    (*before || *during) && *before==scope.before.contains(&(at,l)) &&
                    *during==scope.during.contains(&(at,l)) && !scope.before.contains(&(to,l)) &&
                    (!*branch || !self.invalid_choice(to) &&
                        matches!(self.term(at),Some(TerminatorKind::SwitchInt{targets,..}) if
                        targets.all_targets().iter().any(|&bb|{
                            let z=bb.start_location();
                            flow.seek_after_primary_effect(z);
                            z!=to && !self.invalid_choice(z) && flow.get().contains(l)
                        })))
                }
                Fact::CallerBoundary{holder,slot,boundary:Boundary::Both}=>{
                    let MarkWitness::Union(edges)=&p.domain.witness else{return false};
                    let [MarkWitness::Edge(test,skip),MarkWitness::Edge(read,done)]=edges.as_slice() else{return false};
                    let l=holder.id.local;
                    let Some(flow)=live.as_mut() else{return false};
                    let Some(TerminatorKind::SwitchInt{targets,..})=self.term(*test) else{return false};
                    let arms=targets.all_targets().iter().copied().collect::<BTreeSet<_>>();
                    let mut needed=|q|{flow.seek_after_primary_effect(q);flow.get().contains(l)};
                    arms.len()==2 && self.input_slot(&holder.id,*slot).is_some() &&
                        !self.invalid_choice(*skip) && self.real_edge(*test,*skip) && self.real_edge(*read,*done)
                        && needed(*test) && !needed(*skip) && needed(*read) && !needed(*done) &&
                        uses.places.get(read).is_some_and(|ps|ps.iter().any(|q|q.local==l)) &&
                        arms.into_iter().any(|b|b!=skip.block && self.forces_test(b,read.block))
                }
                Fact::CallerBoundary{holder,slot,boundary}=>self.input_slot(&holder.id,*slot).is_some() &&
                    succ.is_none_or(|z|self.real_edge(at,z) || matches!(boundary,Boundary::Unwind{..}|Boundary::Slot{unwind:true,..}) &&
                        matches!(self.term(at),Some(TerminatorKind::Call{target:None,unwind:UnwindAction::Cleanup(bb),..}) if bb.start_location()==z && self.mir[*bb].is_cleanup)) && (self.reachable.contains(&at)||self.mir[at.block].is_cleanup),
                // This can only be derived from already bound stores
                // and deliveries by common_break_inputs.
                Fact::BreakInputs{..}=>false,
                Fact::Handoff{delivery:d}=>{
                    let destination=p.delivery().is_some_and(|last|match &d.destination{
                        Recipient::Binding{root,dest}=>written(last,root) && root.contains(&dest.id),
                        Recipient::Argument{slot,callee}=>matches!(self.term(last),Some(TerminatorKind::Call{args,func,..})
                            if *slot<args.len() && (callee!=".await" || *slot==0 && args.len()==1 &&
                                self.mir.source_info(last).span.is_desugaring(rustc_span::DesugaringKind::Await) &&
                                func.const_fn_def().is_some_and(|(id,_)|self.tcx.is_lang_item(id,rustc_hir::LangItem::IntoFutureIntoFuture)))),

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
            // For an unlabelled product parameter the recipient of
            // a projected operand owns the relevant scope-end mark.
            // Re-read that projection and the actual assignment.
            if let Some((holder,issue,_))=&p.execution.input_drop{
                let (Fact::Drop{place,..}|Fact::CheckedUse{place,..})=&p.fact else{return false};
                if local!=Some(holder.local) || !n.attribute("data-rv-event").is_some_and(|s|s.contains("go_out_of_scope"))
                    || self.product_parameter(place.id.local).as_ref()!=Some(place){return false}
                return self.definitions.get(&holder.local).is_some_and(|defs|defs.iter().any(|&pt|{
                    if *issue!=format!("{pt:?}"){return false}
                    let Some((dst,rv))=self.assignment(pt) else{return false};
                    let Some(d)=self.named(*dst) else{return false};
                    d.id==*holder && self.pattern(pt,&d,rv).is_some_and(|part|part.source.local==place.id.local)
                }))
            }
            let subject=match &p.fact{
                Fact::TestRead{source}|Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Output{source,..}=>&source.id,
                Fact::End{link:Some(EndLink::Shared{input,..}|EndLink::Signature{input,..}),..}=>&input.source.id,
                Fact::End{loan,..}|Fact::Reserve{loan,..}|Fact::Borrow{loan,..}=>loan.via.as_ref().map_or(&loan.source.id,|v|&v.base.id),
                Fact::Drop{place,temporary:false,..}|Fact::StorageEnd{place,..}=>&place.id,
                Fact::Drop{decision:DropDecision::Alongside{other,..},..}=>&other.id,
                Fact::Join{place,..}|Fact::FieldsMoved{place,..}|Fact::PartTaken{place,..}=>&place.id,
                Fact::GuardView{binding,..}=>&binding.id,
                Fact::IndirectWrite{anchor,..}=>&anchor.id,
                Fact::ReferentWrite{target,..}=>&target.id,
                Fact::Store{dest,..}|Fact::WriteThrough{dest,..}=>&dest.id,
                _=>return true,
            };
            if local.is_some_and(|l|l!=subject.local){
                // A folded exit also carries the retiring participants
                // on that *same* selected edge. Rebind the printed
                // occurrence to the issue and both real endpoints.
                if let (Fact::End{loan,..},Some(to))=(&p.fact,succ){
                    // A second loan can borrow a member of the IndexMut
                    // result. Recheck its chain to this column, then match
                    // the collection's own loan on this exact return edge.
                    let parent=local.and_then(|l| self.indexed_release_parent(p,l));
                    if self.real_edge(at,to) && p.context.contains(&Cut::OnEdge(at,to)) &&
                        n.attribute("data-rv-effect").is_some_and(|tokens|{
                            let key=format!("BorrowEnd@{at:?}~{to:?}/loan");
                            tokens.split_whitespace().filter_map(|x|x.strip_prefix(&key))
                                .filter_map(|x|x.parse::<usize>().ok()).any(|k|loan.index.is_none_or(|i|i==k) || parent==Some(k))
                        }){return true}
                }
                gaps.push(json!({"node":p.node,"body":p.domain.body.def_index(),"reason":"column mismatch","column":local.map(Local::as_u32),"witness":format!("{:?}",p.domain.witness),"fact":p.fact}));
                return false;
            }
            true
        });
        self.bind_static_results(proofs, extra);
    }
}

// A spelling cannot select a local. Follow rustc's lint root to the
// canonical binding pattern, including the shared id of an or-pattern.
// In particular, ref mut changes the type of the reference, not the
// mutability of the binding (the second component of BindingMode).
pub(super) struct Declaration {
    pub id: rustc_hir::HirId,
    pub ident: rustc_span::Ident,
    pub scope: SourceScope,
    pub mutable: bool,
    pub column: String,
}

pub(super) fn declaration<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    lexical: &crate::expr_visitor_utils::BindingNames,
    local: Local,
) -> Option<Declaration> {
    let decl = &mir.local_decls[local];
    let LocalInfo::User(BindingForm::Var(var)) = decl.local_info() else { return None };
    let (id, column) = lexical.local(tcx, mir, local)?;
    let rustc_hir::Node::Pat(pat) = tcx.hir_node(id) else { return None };
    let rustc_hir::PatKind::Binding(mode, key, ident, _) = pat.kind else { return None };
    if key != id || tcx.hir_enclosing_body_owner(id) != mir.source.def_id().expect_local()
        || ident.span.is_dummy() || ident.span.from_expansion() || pat.span.from_expansion()
        || mode.1 != var.binding_mode.1 || !decl.source_info.span.contains(ident.span)
    {
        return None;
    }
    let mut entries = mir.var_debug_info.iter().filter(|v|
        matches!(v.value, VarDebugInfoContents::Place(p) if p.as_local() == Some(local)));
    let info = entries.next()?;
    if entries.next().is_some() || info.name != ident.name
        || !info.source_info.span.contains(ident.span)
    {
        return None;
    }
    Some(Declaration {
        id, ident, scope: info.source_info.scope, mutable: mode.1.is_mut(),
        column,
    })
}

// A compiler local is the identity, even when two loops or two
// mutually exclusive arms use the same spelling. A depth suffix
// already separates lexical shadows. For duplicate display names
// require disjoint scopes or one identical HIR binding lowered more
// than once. A source line never disambiguates a name.
pub(super) fn separate<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    lexical: &crate::expr_visitor_utils::BindingNames,
    locals: &[Local],
) -> bool {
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
        proven[..i].iter().enumerate().all(|(j, (b, other, peer))| {
            if (!anc.contains(b) && !other.contains(a)) || (alias.is_some() && alias == peer) {
                return true;
            }
            // A let chain can put the success binding in the root
            // debug scope. Require both exact pattern/slot links and
            // disjoint rustc variable scopes (e.g. IfThen vs else).
            let (Some(left), Some(right)) = (
                declaration(tcx, mir, lexical, locals[i]),
                declaration(tcx, mir, lexical, locals[j]),
            ) else { return false };
            let scopes = tcx.region_scope_tree(mir.source.def_id().expect_local());
            let (Some(x), Some(y)) = (
                scopes.var_scope(left.id.local_id),
                scopes.var_scope(right.id.local_id),
            ) else { return false };
            left.id != right.id && !scopes.is_subscope_of(x, y) && !scopes.is_subscope_of(y, x)
        })
    })
}

// A source name can lie behind a run of anonymous references. Find
// it from the exact issue, not from the point where the region ends.
// Only a reaching definition on every incoming path can lead to a
// column. Stop at the first binding or user call. This also covers
// overloaded indexing, whose compiler receiver is a reborrow.
impl<'tcx> Compiler<'_, 'tcx>{
    /// C2. Suppress a standalone copy only when rustc reads a
    /// Copy operand for a built-in operation. No call, move, borrow
    /// or macro input is authorized by this predicate.
    pub(super) fn builtin_read(&self,p:&Proven)->bool {
        let Fact::Copy{source,to:Destination::Unspecified,..}=&p.fact else{return false};
        let [at]=p.route.as_slice() else{return false};
        if self.mir.source_info(*at).span.from_expansion(){return false}
        let Some((dst,Rvalue::Use(Operand::Copy(place))))=self.assignment(*at) else{return false};
        if source.id!=PlaceId::new(self.tcx,*place) ||
            !self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),self.tcx.erase_and_anonymize_regions(place.ty(self.mir,self.tcx).ty)){return false}
        let Some(next)=self.consumer(*at,*dst) else{return false};
        match self.assignment(next){
            Some((_,Rvalue::BinaryOp(_,pair)))=>pair.0.place()==Some(*dst)||pair.1.place()==Some(*dst),
            Some((_,Rvalue::UnaryOp(_,op)))=>op.place()==Some(*dst),
            _=>false,
        }
    }

    // A whole-body may-escape can arise after a call. For an
    // immediately borrowed output, prove freshness locally: a new
    // storage generation with no intervening address, a unique
    // returning edge, then only storage markers for other locals.
    fn fresh_borrowed_output(&self, call:Location, dest:Place<'tcx>, issue:Location)->bool{
        let Some(l)=dest.as_local() else{return false};
        if l.index()<=self.mir.arg_count || self.mir.local_decls[l].is_user_variable()
            || self.definitions.get(&l).map(Vec::as_slice)!=Some(&[call][..])
            || self.prev.get(&issue.block.start_location()).map(Vec::as_slice)!=Some(&[call][..])
            || !matches!(self.assignment(issue),Some((_,Rvalue::Ref(_,BorrowKind::Shared,p))) if *p==dest)
            || !matches!(self.term(call),Some(TerminatorKind::Call{destination,target:Some(target),args,func,..})
                if *destination==dest && *target==issue.block && func.const_fn_def().is_some()
                    && args.iter().all(|a|a.node.place().is_none_or(|q|q.local!=l)))
            || !self.mir[issue.block].statements[..issue.statement_index].iter().all(|s|
                matches!(s.kind,StatementKind::StorageLive(x)|StatementKind::StorageDead(x) if x!=l)){
            return false
        }
        for (i,s) in self.mir[call.block].statements.iter().enumerate().rev(){
            if matches!(s.kind,StatementKind::StorageLive(x) if x==l){return true}
            let site=Location{block:call.block,statement_index:i};
            if !matches!(s.kind,StatementKind::StorageLive(_)|StatementKind::StorageDead(_)|StatementKind::Assign(_))
                || matches!(s.kind,StatementKind::StorageDead(x) if x==l)
                || self.uses.places.get(&site).is_some_and(|ps|ps.iter().any(|p|p.local==l)){
                return false
            }
        }
        false
    }

    // StorageLive, initialization by borrow, immediate use.
    // A later escape cannot precede the start of this generation.
    pub(super) fn adjacent_ref(&self,l:Local,at:Location)->Option<(Location,Place<'tcx>)>{
        let def=Location{block:at.block,statement_index:at.statement_index.checked_sub(1)?};
        let live=def.statement_index.checked_sub(1)?;
        let (slot,Rvalue::Ref(_,BorrowKind::Shared|BorrowKind::Mut{..},input))=self.assignment(def)? else{return None};
        if l.index()<=self.mir.arg_count || self.mir.local_decls[l].is_user_variable()
            || slot.as_local()!=Some(l) || input.local==l
            || self.definitions.get(&l)?.as_slice()!=[def]
            || !matches!(self.mir[at.block].statements[live].kind,StatementKind::StorageLive(x) if x==l)
            || !self.uses.places.get(&at)?.iter().any(|p|p.local==l) {return None}
        Some((def,*input))
    }

    // Establish participation in the same source operation. This
    // does not authorize claiming the *value* of the peer is intact.
    fn sibling_operand(&self, p:Place<'tcx>, use_at:Location)->Option<Location>{
        let root=Place::from(p.local);
        if let Some(at)=self.prior(root,use_at){return Some(at)}
        if p.as_local().is_some(){
            // A value can carry exposed data without its argument slot
            // ever being addressed. Require the sole definition to be
            // a move into that exact slot and all its other mentions
            // outside the call to be compiler drop terminators.
            let &[at]=self.definitions.get(&p.local)?.as_slice() else{return None};
            let (dst,Rvalue::Use(Operand::Move(src)))=self.assignment(at)? else{return None};
            if *dst!=p || p.local==src.local || self.mir.local_decls[p.local].is_user_variable()
                || !at.dominates(use_at,self.mir.basic_blocks.dominators()) {return None}
            let TerminatorKind::Call{args,..}=self.term(use_at)? else{return None};
            if args.iter().filter(|a|matches!(a.node,Operand::Move(x) if x==p)).count()!=1{return None}
            for (&point,places) in &self.uses.places{
                if point!=at && point!=use_at && places.iter().any(|q|q.local==p.local)
                    && !matches!(self.term(point),Some(TerminatorKind::Drop{place,..}) if *place==p) {
                    return None
                }
            }
            return Some(at)
        }
        // The assignment *reference = value is the normal successor
        // of dropping *reference. This drop uses the slot; its address
        // was supplied by the receiver of IndexMut::index_mut.
        if p.projection[..]!=[ProjectionElem::Deref] || use_at.statement_index!=0{return None}
        let [drop]=self.prev.get(&use_at)?.as_slice() else{return None};
        let TerminatorKind::Drop{place,target,..}=self.term(*drop)? else{return None};
        if *place!=p || target.start_location()!=use_at || !self.real_edge(*drop,use_at){return None}
        let call=self.prior(root,*drop)?;
        let TerminatorKind::Call{func,destination,..}=self.term(call)? else{return None};
        let tr=self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
        (*destination==root && self.tcx.is_lang_item(tr,rustc_hir::LangItem::IndexMut)).then_some(call)
    }

    // A staged success payload may have no name at either end:
    // take(s, bar()?), or v[i] = make()?. For a related column insist
    // on an actual sibling operand of that exact normal consumer or
    // the receiver defining its indexed destination. A failure-only
    // drop is not a consumer. Trace back to user inputs, not to the
    // compiler's argument slots, which have distinct drop obligations.
    fn success_companions(&self, slot:Place<'tcx>, read:Location) -> Vec<PlaceId>{
        let Some(at)=self.consumer(read,slot) else{return vec![]};
        if self.prior(slot,at)!=Some(read){return vec![]}
        let mut peers=vec![];
        if let Some(TerminatorKind::Call{args,..})=self.term(at) {
            if args.iter().filter(|arg|matches!(arg.node,Operand::Move(p) if p==slot)).count()!=1{return vec![]}
            for arg in args.iter(){
                if let Some(peer)=arg.node.place().filter(|p|p.local!=slot.local){
                    peers.push((peer,at))
                }
            }
        }else if let Some((dest,Rvalue::Use(Operand::Move(src))))=self.assignment(at) {
            if *src==slot{peers.push((*dest,at))}
        }
        let mut named=vec![];
        for (mut peer,mut edge) in peers {
            let mut seen=BTreeSet::new();
            while seen.insert((peer.local,edge)){
                if self.names.contains_key(&peer.local) && !self.question_slots.contains(&peer.local) {
                    named.push(PlaceId::new(self.tcx,peer));
                    break
                }
                let root=Place::from(peer.local);
                let Some(def)=self.sibling_operand(peer,edge) else{break};
                let input=match self.assignment(def) {
                    Some((q,Rvalue::Use(op))) if *q==root=>op.place(),
                    Some((q,Rvalue::Ref(_,_,r))) if *q==root=>Some(*r),
                    _=>match self.term(def) {
                        Some(TerminatorKind::Call{func,args,destination,..})
                            if *destination==root && peer.is_indirect() &&
                                self.callee(def,func).as_deref()==Some("index_mut")=>
                            args.first().and_then(|a|a.node.place()),
                        _=>None
                    }
                };
                let Some(src)=input else{break};
                peer=src;edge=def;
            }
        }
        named
    }
    pub(super) fn related_place(&self,p:&Proven)->Option<marks::Related>{
        let issued=|loan:&Loan|->Option<Location>{
            if let Some(index)=loan.index {
                let (&op,data)=self.bwf.borrow_set.location_map().get_index(index)?;
                return (loan.issue==format!("{op:?}") && loan.region==data.region().as_u32()
                    && loan.source.id==PlaceId::new(self.tcx,data.borrowed_place())).then_some(op)
            }
            Some(self.uses.refs.get(&loan.issue)?.0)
        };
        let reference=|issue|match self.assignment(issue)?{
            (_,Rvalue::Ref(_,_,q))=>Some((*q,issue)),
            _=>None
        };
        let index=|op|match self.term(op)?{
            TerminatorKind::Call{func,args,..} if matches!(self.callee(op,func)?.as_str(),"deref"|"deref_mut"|"index"|"index_mut")=>
                Some((args.first()?.node.place()?,op)),
            _=>None
        };
        let mut alongside=false;
        let (mut q,mut before)=match &p.fact{
            Fact::Consumed{source,..}|Fact::Move{source,..}|Fact::Copy{source,..}
                if self.question_slots.contains(&source.id.local)=>
                (Place::from(source.id.local),*p.route.first()?),
            Fact::Borrow{loan,..}|Fact::End{loan,..}|Fact::Reserve{loan,..}|Fact::Activate{loan,..}=>
                reference(issued(loan)?)?,
            Fact::Handoff{delivery}=>match delivery.origin{
                ItemOrigin::Borrow{issue,..}=>reference(issue)?,
                ItemOrigin::Call{producer,..}=>index(producer).or_else(||{
                    // On a handoff to ?, a single explicit argument
                    // beside the producer is a related student value.
                    let Recipient::Argument{slot:0,..}=&delivery.destination else{return None};
                    let TerminatorKind::Call{func,..}=self.term(delivery.read)? else{return None};
                    let callee=func.const_fn_def()?.0;
                    if !self.tcx.is_lang_item(callee,rustc_hir::LangItem::TryTraitBranch)
                        && !self.tcx.is_lang_item(callee,rustc_hir::LangItem::IntoFutureIntoFuture){return None}
                    let TerminatorKind::Call{args,..}=self.term(producer)? else{return None};
                    let [a]=args.as_ref() else{return None};
                    Some((a.node.place()?,producer))
                })?,
                ItemOrigin::Projection{..} if delivery.input.as_ref()
                    .is_some_and(|id|self.question_slots.contains(&id.local))=>{
                    (Place::from(delivery.input.as_ref()?.local),delivery.read)
                }
                _=>return None
            },
            Fact::Result{via:ResultPath::EarlyReturn{branch,..},..}=>{
                let TerminatorKind::Call{args,..}=self.term(*branch)? else{return None};
                (args.first()?.node.place()?,*branch)
            }
            Fact::Result{..}|Fact::Relay{..}=>{
                let at=*p.route.first()?;
                index(at).or_else(||{
                    // A written call to a closure variable is a use
                    // of that variable, not an anonymous free function.
                    let TerminatorKind::Call{func,args,..}=self.term(at)? else{return None};
                    if let Some(pointer)=func.place(){
                        return Some((pointer,at))
                    }
                    self.invocation_kind(at,func)?;
                    Some((args.first()?.node.place()?,at))
                }).or_else(||{
                    // If neither nested call has a written token, the
                    // single other argument may be a borrow of a visible
                    // student place. Bind it to the exact consuming call.
                    let Fact::Relay{mode:RelayMode::Direct(_),argument,passed,..}=&p.fact else{return None};
                    let consumer=p.delivery()?;
                    let TerminatorKind::Call{args,..}=self.term(consumer)? else{return None};
                    let [one,two]=args.as_ref() else{return None};
                    let (input,partner)=match argument{1=>(one,two),2=>(two,one),_=>return None};
                    if PlaceId::new(self.tcx,input.node.place()?)!=*passed{return None}
                    let q=partner.node.place()?;
                    if !q.ty(self.mir,self.tcx).ty.is_ref() || !q.projection.is_empty(){return None}
                    let def=self.prior(q,consumer)?;
                    let (dest,Rvalue::Ref(_,_,source))=self.assignment(def)? else{return None};
                    if *dest!=q{return None}
                    alongside=true;
                    Some((*source,def))
                })?
            }
            // The transient Option returned by Iterator::next is
            // dropped even on the None path. Its proven partner is
            // the receiver that produced it, never a loop item that
            // may not exist. Follow the exact receiver definition.
            Fact::Drop{place, temporary:true, ..}=>{
                let at=*p.route.first()?;
                let result=Place::from(place.id.local);
                let call=self.prior(result,at)?;
                let TerminatorKind::Call{destination,func,args,target:Some(_),..}=self.term(call)? else{return None};
                let [receiver]=args.as_ref() else{return None};
                let (def,_)=func.const_fn_def()?;
                if *destination!=result || !self.tcx.is_lang_item(def,rustc_hir::LangItem::IteratorNext){return None}
                (receiver.node.place()?,call)
            }
            _=>return None,
        };
        let mut seen=BTreeSet::new();
        let mut related=marks::Related{alongside,..Default::default()};
        if self.question_slots.contains(&q.local) {
            // The staging location can itself be a visible temporary
            // with a drop, including on an early return from another ?.
            if let Some((to,Rvalue::Use(Operand::Move(input))))=self.assignment(before) {
                if *input==q {
                    related.places.push(PlaceId::new(self.tcx,*to));
                }
            }
        }
        while seen.insert((q.local,before)){
            related.places.push(PlaceId::new(self.tcx,q));
            let base=Place::from(q.local);
            // The synthetic user binding introduced by ? is not an
            // ordinary temporary. Re-prove the exact Continue projection,
            // switch leg, and input of Try::branch before using the
            // operand as a related column. This works for custom Try too:
            // the operand participated, but we claim no payload identity.
            if self.question_slots.contains(&q.local) {
                let Some((ItemOrigin::Projection{producer,..},_))=self.desugared_item(base,before) else{break};
                let Some(TerminatorKind::Call{args,func,..})=self.term(producer) else{break};
                let [arg]=args.as_ref() else{break};
                if !func.const_fn_def().is_some_and(|(id,_)|self.tcx.is_lang_item(id,rustc_hir::LangItem::TryTraitBranch)){break}
                let Some(supplied)=arg.node.place() else{break};
                q=supplied;before=producer;
                continue
            }
            if self.names.contains_key(&q.local) || q.local.index()<=self.mir.arg_count{break}
            if let Some((def,input))=self.adjacent_ref(q.local,before) {
                q=input;before=def;
                continue
            }
            let Some(def)=self.prior(base,before) else{break};
            if let Some((place,rv))=self.assignment(def){
                if *place!=base{break}
                let Some(input)=(match rv {
                    Rvalue::Ref(_,_,place)=>Some(*place),
                    Rvalue::Use(op)|Rvalue::Cast(_,op,_)=>op.place(),
                    _=>None,
                }) else{break};
                q=input;before=def;
            }else if let Some(TerminatorKind::Call{args,destination,..})=self.term(def)
                .filter(|t|matches!(t,TerminatorKind::Call{func,..} if func.const_fn_def()
                    .is_some_and(|(id,_)|self.tcx.is_lang_item(id,rustc_hir::LangItem::TryTraitBranch)))){
                // For the standard Try carriers, the student-supplied
                // operand is the source of the Continue payload.
                let [arg]=args.as_ref() else{break};
                let Some(src)=arg.node.place() else{break};
                let ty=src.ty(self.mir,self.tcx).ty;
                let Some(adt)=ty.ty_adt_def() else{break};
                if *destination!=base || !self.mir.source_info(def).span.is_desugaring(rustc_span::DesugaringKind::QuestionMark)
                    || !(self.tcx.is_lang_item(adt.did(),rustc_hir::LangItem::Option)
                        || self.tcx.is_diagnostic_item(rustc_span::sym::Result,adt.did())) {break}
                q=src;before=def;
            }else if let Some((operand,call))=index(def){
                q=operand;before=call;
            }else if let Some((ItemOrigin::Call{callee,..},dest))=self.from_call(def){
                if dest==base{
                    related.calls.push((def,callee));
                    // When the carrier is obtained by invoking a
                    // closure, its receiver is also a participant.
                    if let Some(TerminatorKind::Call{func,args,..})=self.term(def) {
                        let method=func.const_fn_def().is_some_and(|(id,_)|
                            self.tcx.opt_associated_item(id).is_some_and(|a|a.is_method()));
                        if let Some(receiver)=args.first().and_then(|a|a.node.place())
                            .filter(|_|method || self.invocation_kind(def,func).is_some()){
                            q=receiver;before=def;
                            continue
                        }
                    }
                }
                break
            }else{break}
        }
        if let Fact::Consumed{source,..}|Fact::Move{source,..}=&p.fact {
            if let Some(&at)=p.route.first().filter(|_|self.question_slots.contains(&source.id.local)){
                if let Some((slot,Rvalue::Use(Operand::Move(src))))=self.assignment(at) {
                    if src.as_local()==Some(source.id.local){
                        related.places.extend(self.success_companions(*slot,at));
                    }
                }
            }
        }
        if let Fact::Borrow{loan,..}|Fact::End{loan,..}|Fact::Reserve{loan,..}|Fact::Activate{loan,..}=&p.fact {
            // Follow a compiler reborrow into its actual holder. A
            // matching type or lifetime is insufficient. Each hop
            // must have this exact reaching definition, and the input
            // is either the reference or a borrow through that reference.
            let issue=issued(loan)?;
            let mut work=vec![issue];
            let mut visited=BTreeSet::new();
            while let Some(op)=work.pop(){
                if !visited.insert(op){continue}
                let Some((dst,_))=self.assignment(op) else{continue};
                let Some(l)=dst.as_local() else{continue};
                related.places.push(PlaceId::new(self.tcx,*dst));
                if self.names.contains_key(&l) || l.index()<=self.mir.arg_count{continue}
                for &use_at in self.uses.touches.get(&l).into_iter().flatten(){
                    let Some((_to,rhs))=self.assignment(use_at) else{continue};
                    let direct=match rhs {
                        Rvalue::Ref(_,_,r)=>r.local==l && matches!(&r.projection[..],[ProjectionElem::Deref]),
                        Rvalue::Use(input)=>input.place()==Some(*dst),
                        // The destination is a participant also when
                        // a reference enters a product or a capture.
                        // Do not infer a lifetime from this link.
                        Rvalue::Aggregate(_,inputs)=>inputs.iter().any(|x|x.place()==Some(*dst)),
                        _=>false,
                    };
                    if direct && self.prior(*dst,use_at)==Some(op){
                        work.push(use_at);
                    }
                }
            }
        }
        Some(related)
    }
}
