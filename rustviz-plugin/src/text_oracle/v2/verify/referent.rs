//! A write to *r is also an event on the storage r points at. Never
//! infer this identity from a dot, a name, or a live loan alone.
use super::*;
use crate::row_space::RowOf;

impl<'tcx> Compiler<'_, 'tcx> {
    // Identify the most recent definition on every incoming path.
    // A write to *r does not change r, whereas a pointer to r's slot
    // could do so without an explicit definition of r.
    pub(super) fn unique_reference(&self,l:Local,at:Location)->Option<Location>{
        if self.exposed.contains(&l) || !self.mir.local_decls[l].ty.is_ref(){return None}
        let defs=self.definitions.get(&l)?;
        let mut work=vec![at];
        let mut seen=BTreeSet::new();
        let mut unique=None;
        while let Some(x)=work.pop(){
            if !seen.insert(x){continue}
            if x==Location::START{return None}
            let mut incoming=false;
            for &prev in self.prev.get(&x)?{
                if !self.real_edge(prev,x){continue}
                incoming=true;
                if defs.contains(&prev){
                    if unique.replace(prev).is_some_and(|d|d!=prev){return None}
                    continue
                }
                if self.uses.storage.contains(&(l,prev)){return None}
                work.push(prev)
            }
            if !incoming{return None}
        }
        unique
    }

    // MIR commonly lowers &u to t = &u; q = &*t; *w = move q.
    // Each relay must be the same reference, with no conversion.
    pub(super) fn stored_borrow(&self,at:Location,path:&mut Vec<Location>)->Option<Named>{
        let mut x=at;
        let mut seen=BTreeSet::new();
        loop{
            if !seen.insert(x){return None}
            let (_,rv)=self.assignment(x)?;
            let l=match rv{
                Rvalue::Ref(_,BorrowKind::Shared|BorrowKind::Mut{..},q)=>{
                    if !q.is_indirect(){return self.named(*q)}
                    if !matches!(&q.projection[..],[ProjectionElem::Deref]){return None}
                    q.local
                }
                Rvalue::Use(Operand::Move(p)|Operand::Copy(p))=>p.as_local()?,
                _=>return None,
            };
            x=self.unique_reference(l,x)?;
            path.push(x);
        }
    }

    pub(super) fn referent_write(&self,at:Location)->Option<(Fact,Vec<Location>,Option<Location>)>{
        let (p,edge)=if let Some((p,_))=self.assignment(at){(*p,None)}
        else if let TerminatorKind::Call{destination,target:Some(next),..}=self.term(at)?{
            (*destination,Some(next.start_location()))
        }else{return None};
        let [ProjectionElem::Deref,tail @ ..]=&p.projection[..] else{return None};
        if !tail.iter().all(|e|matches!(e,ProjectionElem::Field(..))){return None}
        let issue=self.unique_reference(p.local,at)?;
        let (h,Rvalue::Ref(r,BorrowKind::Mut{..},base))=self.assignment(issue)? else{return None};
        if h.as_local()!=Some(p.local) || base.is_indirect() ||
           !base.projection.iter().all(|e|matches!(e,ProjectionElem::Field(..))){return None}
        let key=self.bwf.borrow_set.location_map().get_index_of(&issue)?;
        let loan=self.bwf.borrow_set.location_map().get(&issue)?;
        if self.bwf.borrow_set.location_map().get_index(key)?.0!=&issue || loan.borrowed_place()!=*base || !self.live_since(issue,Some(key),r.as_var().as_u32(),at){return None}
        let target=self.named(base.project_deeper(tail,self.tcx))?;
        let holder=self.named(*h)?;
        let dest=self.named(p)?;
        let mut path=vec![issue];
        let source=if p.ty(self.mir,self.tcx).ty.is_ref(){
            let mut steps=vec![];
            let value=self.stored_borrow(at,&mut steps);
            if value.is_some(){path.extend(steps.into_iter().rev());}
            value
        }else{None};
        path.push(at);
        Some((Fact::ReferentWrite{dest,holder,target,source,issue},path,edge))
    }

    // For an overloaded dereference there is no general alias rule.
    // State the actual call route, making a RefCell claim only for
    // rustc's own RefMut type and its DerefMut impl.
    fn guard_write(&self,issue:Location,p:Place<'tcx>)->Option<(Named,WriteRoute,Vec<Location>)>{
        let TerminatorKind::Call{func,args,destination,target:Some(_),..}=self.term(issue)? else{return None};
        if destination.as_local()!=Some(p.local) ||
           self.tcx.trait_of_assoc(func.const_fn_def()?.0)?!=self.tcx.lang_items().deref_mut_trait()?{return None}
        let [arg]=&args[..] else{return None};
        let arg=arg.node.place()?;
        let borrow=self.prior(arg,issue)?;
        let (tmp,Rvalue::Ref(_,BorrowKind::Mut{..},guard))=self.assignment(borrow)? else{return None};
        if *tmp!=arg || guard.as_local().is_none(){return None}
        let (source,call,proof)=self.guard_route(&PlaceId::new(self.tcx,*guard),borrow)?;
        if !proof.exclusive || self.prior(*guard,borrow)?!=call{return None}
        Some((proof.input.clone(),WriteRoute::Guard(proof),vec![source,call,borrow,issue]))
    }
    fn item_write(&self,issue:Location,p:Place<'tcx>)->Option<(Named,WriteRoute,Vec<Location>)>{
        let (dst,Rvalue::Use(Operand::Move(elem)))=self.assignment(issue)? else{return None};
        if dst.as_local()!=Some(p.local){return None}
        let holder=self.named(*dst)?;
        let (iter,_,next)=self.item(issue,*elem)?;
        let &[bind]=self.definitions.get(&iter)?.as_slice() else{return None};
        let (var,Rvalue::Use(Operand::Move(product)))=self.assignment(bind)? else{return None};
        if var.as_local()!=Some(iter) || !self.setup_dominates(bind,next){return None}
        let &[into]=self.definitions.get(&product.as_local()?)?.as_slice() else{return None};
        self.straight(into,bind)?;
        for (&start,_) in self.bwf.borrow_set.location_map(){
            let Some((tmp,Rvalue::Ref(_,BorrowKind::Mut{..},input)))=self.assignment(start) else{continue};
            let Some(anchor)=self.named(*input) else{continue};
            let mut path=vec![start];
            let Some((yielded,_))=self.loop_setup(start,*tmp,&mut path) else{continue};
            if yielded==*product && path.last()==Some(&into){
                path.extend([bind,next,issue]);
                return Some((anchor,WriteRoute::Item(holder),path))
            }
        }
        None
    }

    fn paired_write(&self,issue:Location,p:Place<'tcx>)->Option<(Named,WriteRoute,Vec<Location>)>{
        let TerminatorKind::Call{func,args,destination,target:Some(_),..}=self.term(issue)? else{return None};
        if destination.as_local()!=Some(p.local){return None}
        let holder=self.named(*destination)?;
        let second=self.callee(issue,func)?;
        let stage=args.first()?.node.place()?;
        let producer=self.prior(stage,issue)?;
        let TerminatorKind::Call{func,args,destination,target:Some(_),..}=self.term(producer)? else{return None};
        if *destination!=stage || self.consumer(producer,stage)!=Some(issue){return None}
        let first=self.callee(producer,func)?;
        let receiver=args.first()?.node.place()?;
        let start=self.prior(receiver,producer)?;
        let (tmp,Rvalue::Ref(_,BorrowKind::Mut{..},input))=self.assignment(start)? else{return None};
        if *tmp!=receiver || self.consumer(start,receiver)!=Some(producer){return None}
        let anchor=self.named(*input)?;
        Some((anchor,WriteRoute::Calls{holder,first,second},vec![start,producer,issue]))
    }

    // The MIR destination proves a write through a pointer even when
    // no unique loan identifies the referent. Do not infer an alias,
    // validity of a raw pointer, or an end to an outstanding loan.
    pub(super) fn indirect_write(&self,at:Location)->Option<(Fact,Vec<Location>,Option<Location>)>{
        let derived=self.derived_write(at);
        // Keep any proven guard route. A write via a guard or an
        // anonymous method result can also destroy the previous value.
        if matches!(&derived,None|Some((Fact::IndirectWrite{via:WriteRoute::Guard(_),..},..))) {
            if let Some((anchor,replaced,mut route))=self.replaced_value(at) {
                let (via,anchor)=if let Some((Fact::IndirectWrite{anchor:owner,via,..},mut guard,_))=derived {
                    if owner.id.local!=anchor.id.local{return None}
                    guard.pop();
                    for x in guard {if !route.contains(&x){route.push(x)}}
                    (via,owner)
                }else{(WriteRoute::Assignment,anchor)};
                route.push(replaced.drop);
                route.push(at);
                let (target,_)=self.assignment(at)?;
                return Some((Fact::IndirectWrite{slot:PlaceId::new(self.tcx,*target),anchor,
                    via,replaced:Some(Box::new(replaced))},route,None))
            }
        }
        if let Some(proof)=derived{return Some(proof)}
        let (p,_)=self.assignment(at)?;
        let [ProjectionElem::Deref,tail @ ..]=&p.projection[..] else{return None};
        let raw=match self.mir.local_decls[p.local].ty.kind(){
            ty::RawPtr(_,m) if m.is_mut()=>true,
            ty::Ref(_,_,m) if m.is_mut()=>false,
            _=>return None,
        };
        if raw && !tail.is_empty(){return None}
        for (base,e) in p.iter_projections().skip(1){
            match e{
                ProjectionElem::Field(..)=>(),
                ProjectionElem::Deref=>{
                    let ty=base.ty(self.mir,self.tcx).ty;
                    if !ty.is_box() && !matches!(ty.kind(),ty::Ref(_,_,m) if m.is_mut()){return None}
                }
                _=>return None,
            }
        }
        if !self.names.contains_key(&p.local){return self.returned_write(at)}
        if !self.mir.local_decls[p.local].is_user_variable(){return None}
        let anchor=self.named(Place::from(p.local))?;
        let via=if raw{WriteRoute::RawPointer}else{WriteRoute::Pointer(self.named(*p)?)};
        Some((Fact::IndirectWrite{slot:PlaceId::new(self.tcx,*p),anchor,via,replaced:None},vec![at],None))
    }

    fn index_write(&self,at:Location,slot:Place<'tcx>)->Option<(Named,WriteRoute,Vec<Location>)>{
        // A user implementation can select storage outside the
        // receiver. Require the standard Vec implementation and usize
        // index, plus the exact temporary returned on the normal edge.
        if slot.projection.as_slice()==[ProjectionElem::Deref]{
            let &[call]=self.definitions.get(&slot.local)?.as_slice() else{return None};
            let TerminatorKind::Call{func,args,destination,target:Some(bb),..}=self.term(call)? else{return None};
            if destination.as_local()!=Some(slot.local) || self.mir.local_decls[slot.local].is_user_variable() ||
                args.len()!=2 || self.prev.get(&bb.start_location())?.as_slice()!=[call] ||
                self.run(bb.start_location(),at).is_none() || self.exposed.contains(&slot.local){return None}
            let (def,types)=func.const_fn_def()?;
            if self.tcx.trait_of_assoc(def)?!=self.tcx.lang_items().index_mut_trait()? ||
                !matches!(args[1].node.ty(self.mir,self.tcx).kind(),ty::Uint(ty::UintTy::Usize)){return None}
            let arg=args[0].node.place()?;
            let &[issue]=self.definitions.get(&arg.as_local()?)?.as_slice() else{return None};
            let (ptr,Rvalue::Ref(_,BorrowKind::Mut{..},owner))=self.assignment(issue)? else{return None};
            let ty=owner.ty(self.mir,self.tcx).ty;
            if *ptr!=arg || types.type_at(0)!=ty || self.consumer(issue,arg)!=Some(call) ||
                !ty.ty_adt_def().is_some_and(|d|self.tcx.is_diagnostic_item(rustc_span::sym::Vec,d.did())){return None}
            let anchor=self.named(*owner)?;
            // A Vec index can receive a new resource. Rustc uses the
            // temporary &mut returned by IndexMut for both the Drop
            // and the store. Their normal edge must be uninterrupted.
            let replaced=||{
                let &[drop]=self.prev.get(&at)?.as_slice() else{return None};
                let TerminatorKind::Drop{place,replace:true,target,..}=self.term(drop)? else{return None};
                if *place!=slot || target.start_location()!=at || !self.real_edge(drop,at)
                    || !slot.ty(self.mir,self.tcx).ty.needs_drop(self.tcx,self.mir.typing_env(self.tcx)){
                    return None
                }
                self.run(bb.start_location(),drop)?;
                Some((drop,runtime::Replay::new(self)?.replacement_block(drop,slot)?))
            };
            if let Some((drop,block))=replaced(){
                return Some((anchor,WriteRoute::ReplacedElement{drop,block},vec![issue,call,drop]))
            }
            return Some((anchor,WriteRoute::Indexed(None),vec![issue,call]))
        }
        // An element written through one of the disjoint slices
        // returned by the inherent slice method belongs to the array
        // that was unsized for this call.
        if !matches!(slot.projection[..],[ProjectionElem::Deref,ProjectionElem::Index(_)|ProjectionElem::ConstantIndex{..}]){return None}
        let holder=self.named(Place::from(slot.local))?;
        let unpack=self.unique_reference(slot.local,at)?;
        let (lhs,Rvalue::Use(Operand::Move(pair)))=self.assignment(unpack)? else{return None};
        if lhs.as_local()!=Some(slot.local) || !matches!(pair.projection[..],[ProjectionElem::Field(..)]){return None}
        let &[call]=self.definitions.get(&pair.local)?.as_slice() else{return None};
        let TerminatorKind::Call{func,args,destination,target:Some(bb),..}=self.term(call)? else{return None};
        let (def,_)=func.const_fn_def()?;
        if self.tcx.item_name(def).as_str()!="split_at_mut" ||
            def.krate!=self.tcx.lang_items().sized_trait()?.krate ||
            self.tcx.trait_of_assoc(def).is_some() || args.len()!=2 ||
            destination.as_local()!=Some(pair.local) || self.mir.local_decls[pair.local].is_user_variable() ||
            self.run(bb.start_location(),unpack).is_none() || self.prev.get(&bb.start_location())?.as_slice()!=[call]{return None}
        let receiver=args[0].node.place()?;
        if !matches!(receiver.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if m.is_mut() && matches!(t.kind(),ty::Slice(_))){return None}
        let &[cast]=self.definitions.get(&receiver.as_local()?)?.as_slice() else{return None};
        let (to,Rvalue::Cast(_,Operand::Move(ptr),_))=self.assignment(cast)? else{return None};
        let &[issue]=self.definitions.get(&ptr.as_local()?)?.as_slice() else{return None};
        let (lhs,Rvalue::Ref(_,BorrowKind::Mut{..},owner))=self.assignment(issue)? else{return None};
        if *lhs!=*ptr || *to!=receiver || self.consumer(issue,*ptr)!=Some(cast) ||
            self.consumer(cast,receiver)!=Some(call) || !matches!(owner.ty(self.mir,self.tcx).ty.kind(),ty::Array(..)){return None}
        Some((self.named(*owner)?,WriteRoute::Indexed(Some(holder)),vec![issue,cast,call,unpack]))
    }

    fn derived_write(&self,at:Location)->Option<(Fact,Vec<Location>,Option<Location>)>{
        let (p,_)=self.assignment(at)?;
        if let Some((anchor,via,mut route))=self.index_write(at,*p){
            route.push(at);
            return Some((Fact::IndirectWrite{slot:PlaceId::new(self.tcx,*p),anchor,via,replaced:None},route,None))
        }
        if p.projection.as_slice()!=[ProjectionElem::Deref] ||
            !matches!(self.mir.local_decls[p.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut()){return None}
        let issue=self.unique_reference(p.local,at)?;
        let (anchor,via,mut route)=self.guard_write(issue,*p)
            .or_else(||self.item_write(issue,*p)).or_else(||self.paired_write(issue,*p))?;
        route.push(at);
        Some((Fact::IndirectWrite{slot:PlaceId::new(self.tcx,*p),anchor,via,replaced:None},route,None))
    }

    // `x = if c { a } else { b };` evaluates the right side first. MIR
    // gives the store the span of the whole statement, or only of `x`.
    // The value arrives where the statement ends, as in the row model.
    pub(super) fn written_row(&self,at:Location)->usize{
        use rustc_utils::BodyExt;
        let span=self.mir.source_info(at).span.source_callsite();
        let start=self.tcx.row_of(span).0;
        if self.assignment(at).is_none(){return start}
        let id=self.mir.location_to_hir_id(at);
        match self.tcx.hir_node(id) {
            rustc_hir::Node::Expr(e) if matches!(e.kind,rustc_hir::ExprKind::Assign(..)|rustc_hir::ExprKind::AssignOp(..))
                && !e.span.from_expansion() => start.max(self.tcx.end_row_of(e.span).0),
            _=>start,
        }
    }

    pub(super) fn referent_writes(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for &at in &self.reachable{
            let Some((fact,route,edge))=self.referent_write(at).or_else(||self.indirect_write(at)) else{continue};
            if let Fact::IndirectWrite{slot,via:WriteRoute::Pointer(_)|WriteRoute::RawPointer,..}=&fact{
                if out.iter().any(|p| matches!(&p.fact,Fact::WriteThrough{dest,..}|Fact::Store{dest,..} if
                    dest.id==*slot && matches!(p.domain.witness,MarkWitness::Point(Cut::At(x))|MarkWitness::Edge(x,_) if x==at))){continue}}
            let target=match &fact{
                Fact::ReferentWrite{target,..}|Fact::IndirectWrite{anchor:target,..}=>target,
                _=>continue,
            };
            let issue=route[0];
            let span=self.mir.source_info(at).span.source_callsite();
            if span.is_dummy(){continue}
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.written_row(at),
                "dot","write_through_ref",target.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=edge.map_or(MarkWitness::Point(Cut::At(at)),|z|MarkWitness::Edge(at,z));
            let arm=self.branch(at);
            let evidence=format!("{} at {issue:?}; {} at {at:?}, through {route:?}",
                self.raw.mir.steps[&loc(issue)].stmt,self.raw.mir.steps[&loc(at)].stmt);
            out.push(Proven{execution:Default::default(),node,domain,fact,evidence,route,order:(0,0,0),arm,
                cue:arm.and_then(|(x,y)|self.cue(x,y)),context:vec![edge.map_or(Cut::At(at),|z|Cut::OnEdge(at,z))],
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }
}
