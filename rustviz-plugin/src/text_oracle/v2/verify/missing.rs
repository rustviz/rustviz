//! Compiler-derived marks for events that have not been stated on a
//! binding, result arrow or call icon. An unproved request never reserves
//! display space. Source coordinates are for layout only.
use super::*;
use crate::row_space::RowOf;

impl Compiler<'_, '_> {
    pub(super) fn wildcard(&self, l: Local) -> bool {
        use rustc_hir::{def::DefKind, PatKind};
        let def = self.mir.source.def_id();
        matches!(self.tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn)
            && self.mir.spread_arg.is_none()
            && self.mir.args_iter().any(|x| x == l)
            && self
                .tcx
                .hir_maybe_body_owned_by(def.expect_local())
                .is_some_and(|h| {
                    h.params.len() == self.mir.arg_count
                        && matches!(h.params[l.index() - 1].pat.kind, PatKind::Wild)
                })
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // In a whole-value pattern such as all @ _, rustc mentions
    // the scrutinee before moving it into the binding. PlaceMention
    // neither reads nor writes the value. Require the exact normal
    // successor and allow no other intervening operation.
    fn pattern_receipt(&self, call:Location, slot:Place<'tcx>, first:Location,
        callee:&str)->Option<(Fact,Vec<Location>)>{
        let l=slot.as_local()?;
        if !self.only_return(call,first) || l.index()<=self.mir.arg_count
            || self.mir.local_decls[l].is_user_variable() || self.exposed.contains(&l)
            || self.definitions.get(&l)?.as_slice()!=[call] {return None}
        let mut mention=None;
        for (i,stmt) in self.mir[first.block].statements.iter().enumerate(){
            let at=Location{block:first.block,statement_index:i};
            match &stmt.kind{
                StatementKind::StorageLive(x)|StatementKind::StorageDead(x) if *x!=l=>continue,
                StatementKind::PlaceMention(q) if **q==slot && mention.is_none()=>mention=Some(at),
                StatementKind::Assign(a) if matches!(a.1,Rvalue::Use(Operand::Move(q)|Operand::Copy(q)) if q==slot)=>{
                    let dest=self.receiving_place(a.0)?;
                    let binding=a.0.as_local()?;
                    if binding==l || !self.mir.local_decls[binding].is_user_variable(){return None}
                    return Some((Fact::Result{dest,callee:callee.to_owned(),via:ResultPath::Whole},
                        vec![call,mention?,at]))
                }
                _=>return None
            }
        }
        None
    }

    // A call can return the receiver of a later Deref. Identify the
    // exact consumed place before selecting an associated column.
    pub(super) fn computed_receiver(&self,q:Place<'tcx>,before:Location)->Option<(Named,DerefInput)> {
        let [call]=self.definitions.get(&q.local)?.as_slice() else{return None};
        let TerminatorKind::Call{func,args,destination,target:Some(next),..}=self.term(*call)? else{return None};
        if destination.as_local()!=Some(q.local) || self.mir.local_decls[q.local].is_user_variable(){return None}
        self.straight(next.start_location(),before)?;
        if self.prev.get(&next.start_location())?.as_slice()!=[*call]{return None}
        let callee=self.callee(*call,func)?;
        let tr=func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id));
        let lang=self.tcx.lang_items();
        let index=tr.is_some() && [lang.index_trait(),lang.index_mut_trait()].contains(&tr);
        let (name,through)=if index {
            if q.projection[..]!=[ProjectionElem::Deref] || args.len()!=2{return None}
            let ptr=args[0].node.place()?;
            let [issue]=self.definitions.get(&ptr.as_local()?)?.as_slice() else{return None};
            let (l,Rvalue::Ref(_,_,p))=self.assignment(*issue)? else{return None};
            if *l!=ptr || self.consumer(*issue,ptr)!=Some(*call){return None}
            let base=self.named(*p)?;
            let label = self.indexed_deref_input(q, before, *call)
                .unwrap_or_else(|| format!("the indexed element of {}", base.name.trim_start_matches('*')));
            (label, Some(base))
        }else{
            q.as_local()?;
            let guard=self.guard_route(&PlaceId::local(q.local),before).map(|(_,_,g)|g.input);
            // The MIR callee remains in the certificate. Name the
            // expression whose result is borrowed, just as on its
            // receipt, including the verified format! and vec! builders.
            let origin=self.result_name(*call,func)?;
            (format!("the result of {origin}"),guard)
        };
        Some((Named{name,id:PlaceId::new(self.tcx,q),ty:self.category(q.ty(self.mir,self.tcx).ty),components:vec![]},
            DerefInput{callee,through,producer:format!("{call:?}")}))
    }

    // The sole route into an explicit return selected an empty
    // variant of the exact unaliased local. The suffix to Drop is
    // restricted to other destructors and storage ends.
    pub(super) fn empty_tag_exit(&self,exit:Location,at:Location,p:&PlaceId)->Option<(String,String,String)>{
        let (dst,Rvalue::Aggregate(..))=self.assignment(exit)? else{return None};
        if dst.as_local()!=Some(Local::from_usize(0)) ||
            self.exposed.contains(&p.local) || !p.projection.is_empty(){return None}
        // Keep borrowck's imaginary predecessors for loan reasoning.
        // A tag on an execution edge only needs the real predecessors.
        let mut cursor=exit;
        let mut seen=BTreeSet::new();
        let (test,targets,q)=loop{
            if !seen.insert(cursor) || self.uses.touches.get(&p.local)
                .is_some_and(|v|v.contains(&cursor)){return None}
            let mut prev=self.prev.get(&cursor)?.iter().copied().filter(|&a|self.real_edge(a,cursor));
            let test=prev.next()?;
            if prev.next().is_some(){return None}
            if let Some(TerminatorKind::SwitchInt{discr,targets})=self.term(test){
                if let Some(n)=test.statement_index.checked_sub(1){
                    let read=Location{block:test.block,statement_index:n};
                    if let Some((tag,Rvalue::Discriminant(q)))=self.assignment(read){
                        if discr.place()==Some(*tag) && q.as_local()==Some(p.local){
                            break (test,targets,q)
                        }
                    }
                }
            }
            cursor=test;
        };
        let adt=q.ty(self.mir,self.tcx).ty.ty_adt_def()?;
        if !adt.is_enum() || adt.has_dtor(self.tcx){return None}
        let mut choices=adt.discriminants(self.tcx).filter(|(_,d)|targets.target_for_value(d.val)==cursor.block);
        let (index,d)=choices.next()?;
        let variant=adt.variant(index);
        if choices.next().is_some() || !variant.fields.is_empty(){return None}
        let path=self.destruction_route(Some(exit),None,at)?;
        if path.iter().skip(1).any(|&a|a!=at && self.uses.touches.get(&p.local)
            .is_some_and(|v|v.contains(&a))){return None}
        Some((format!("{test:?}"),d.val.to_string(),variant.name.to_string()))
    }

    pub(super) fn missing(
        &mut self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
        out: &mut Vec<Proven>,
    ) -> usize {
        // This prefix already has path proofs. Replacing two old
        // requests for one drop must not shift the first new fact
        // past the path qualification pass.
        let mut first_new=out.len();
        let body = w.base.body.def_index();
        if body != self.mir.source.def_id().index.as_u32() {
            return first_new;
        }
        self.propose(w, extra, state, out);
        self.constructed_inputs(w,extra,out);
        let writes = out.len();
        self.referent_writes(w,extra,out);
        let (earlier, replacements) = out.split_at_mut(writes);
        let inputs: Vec<_> = replacements.iter_mut()
            .filter_map(|write| self.element_delivery(write, earlier))
            .collect();
        out.extend(inputs);
        self.indexed_writes(w,extra,out);
        self.temporary_guards(w,extra,out);
        self.direct_limits(w,extra,out);
        self.unstated_arrivals(w,extra,out);
        self.field_writes(w,extra,out);
        self.unread_references(w,extra,out);
        self.element_ends(out);
        self.wildcard_places(w,extra,out);
        self.extra_activations(w, extra, out);
        if w.detached.is_none() {
            self.indexed_calls(out);
        }
        let entry = START_BLOCK.start_location();
        for p in &w.params {
            if !p.projection.is_empty()
                || !self.mir.args_iter().any(|l| l == p.local)
                || out
                    .iter()
                    .any(|x| matches!(&x.fact,Fact::Parameter{dest,part:None,..} if dest.id==*p))
            {
                continue;
            }
            let wild = self.wildcard(p.local);
            let dest = if wild {
                Named {
                    id: p.clone(),
                    components: vec![],
                    name: format!("parameter {}", p.local.index()),
                    ty: self.category(self.mir.local_decls[p.local].ty),
                }
            } else {
                let Some(d) = self.parameter(p.local) else {
                    continue;
                };
                d
            };
            let Some(node) =
                extra.reserve(body, entry, w.entry, "dot", "parameter", dest.name.clone())
            else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.witness = MarkWitness::Point(Cut::Before(entry));
            let fact = Fact::Parameter {
                dest,
                part: None,
                wild,
            };
            let evidence = format!(
                "ABI argument {:?}: {:?}, wildcard={wild}",
                p.local, self.mir.local_decls[p.local].ty
            );
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                context: vec![Cut::Before(entry)],
                route: vec![],
                arm: None,
                cue: None,
                fact,
                evidence,
                order: (0, 0, p.local.index()),
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
        self.portions(w, extra, out);
        let spoken = Self::result_calls(out);
        for (&at, uses) in &w.uses {
            if spoken.contains(&at) && uses.len() < 2 {
                continue;
            }
            if !self.reachable.contains(&at) {
                continue;
            }
            let Some(TerminatorKind::Call {
                func, args,
                destination,
                target: Some(target),
                ..
            }) = self.term(at)
            else {
                continue;
            };
            let normal = target.start_location();
            let span = self.mir.source_info(at).span;
            if span.is_dummy() || !self.real_edge(at, normal) {
                continue;
            }
            let Some(callee) = self.result_name(at, func) else {
                continue;
            };
            let mut receipts = vec![];
            let mut present = out
                .iter()
                .filter(|p| {
                    p.domain.witness == MarkWitness::Edge(at, normal)
                        && matches!(p.fact, Fact::Relay { .. } | Fact::Result { .. })
                })
                .filter_map(|p| p.delivery())
                .collect::<BTreeSet<_>>();
            for goal in uses {
                let Some(consumer) = goal.consumer else {
                    continue;
                };
                if present.contains(&consumer) {
                    continue;
                }
                if let Some(proof) = self.result_operand(at, *destination, &callee, goal) {
                    present.insert(consumer);
                    receipts.push(proof);
                }
            }
            if receipts.is_empty() {
                if spoken.contains(&at) {
                    continue;
                }
                let Some(proof) = uses
                    .iter()
                    .find_map(|g| self.receipt(at, *destination, &callee, g))
                    .or_else(|| self.pattern_receipt(at,*destination,normal,&callee))
                    .or_else(|| {
                        // A projected use may still have an independently
                        // provable normal return. Do not infer delivery to
                        // that use from the type of the return value.
                        let autoref=func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id)).is_some_and(|id|
                            self.tcx.is_lang_item(id,rustc_hir::LangItem::DerefMut)
                            || self.tcx.is_lang_item(id,rustc_hir::LangItem::Deref))
                            && destination.ty(self.mir,self.tcx).ty.is_ref();
                        if !(w.calls.contains(&at)||autoref) {
                            return None;
                        }
                        let mut route = vec![at];
                        let (dest, via) = if let Some(d) = self.receiving_place(*destination) {
                            (d, ResultPath::Whole)
                        } else {
                            // A write into this compiler temporary is local
                            // to this normal edge. It makes no claim about
                            // the contents at any later join.
                            let l = destination.as_local()?;
                            if l.index() <= self.mir.arg_count
                                || self.mir.local_decls[l].is_user_variable()
                                || self.raw.mir.names.contains_key(&l.as_u32())
                                || !self.definitions.get(&l)?.contains(&at)
                                || !self.only_return(at, normal)
                            {
                                return None;
                            }
                            let d = Named {
                                id: PlaceId::local(l),
                                name: "a temporary".into(),
                                components: vec![],
                                ty: self.category(destination.ty(self.mir, self.tcx).ty),
                            };
                            let via = if autoref {
                                let [arg] = args.as_ref() else { return None };
                                let value = arg.node.place()?;
                                let origin = self.prior(value,at).and_then(|step|{
                                    let (lhs,Rvalue::Ref(_,_,p))=self.assignment(step)? else{return None};
                                    if *lhs!=value || self.consumer(step,value)!=Some(at){return None}
                                    let mut source=*p;
                                    let mut prev=step;
                                    let mut path=vec![step];
                                    // Autoderef may first reborrow a reference
                                    // to the receiver (possibly a &&T). Cancel
                                    // only compiler scratch &/* pairs with
                                    // one reaching definition on this path.
                                    loop{
                                        if let Some(name)=self.named(source){
                                            return Some((name,path,None))
                                        }
                                        if let Some((name,producer))=self.computed_receiver(source,prev){
                                            return Some((name,path,Some(producer)))
                                        }
                                        let [ProjectionElem::Deref,tail @ ..]=&source.projection[..] else{return None};
                                        if self.mir.local_decls[source.local].is_user_variable(){return None}
                                        let [earlier]=self.definitions.get(&source.local)?.as_slice() else{return None};
                                        if path.contains(earlier) || self.straight(*earlier,prev).is_none(){return None}
                                        let (l,Rvalue::Ref(_,_,q))=self.assignment(*earlier)? else{return None};
                                        if l.as_local()!=Some(source.local){return None}
                                        source=q.project_deeper(tail,self.tcx);
                                        path.push(*earlier);
                                        prev=*earlier;
                                    }
                                });
                                if let Some((_,path,_))=&origin{route.splice(0..0,path.iter().rev().copied());}
                                ResultPath::Deref{
                                    target:self.deref_target(func,*destination),
                                    produced:origin.as_ref().and_then(|(_,_,q)|q.clone()),
                                    borrow:origin.as_ref().map(|(_,p,_)|format!("{:?}",p[0])),
                                    receiver:origin.map(|(r,_,_)|r),
                                }
                            }else{ResultPath::Scratch};
                            (d, via)
                        };
                        (dest.id == PlaceId::new(self.tcx, *destination)).then(|| {
                            (
                                Fact::Result {
                                    dest,
                                    callee: callee.clone(),
                                    via,
                                },
                                route,
                            )
                        })
                    })
                else {
                    continue;
                };
                receipts.push(proof)
            }
            let row = self.tcx.row_of(span.source_callsite()).0;
            let Some(node) = extra.reserve(body, at, row, "fn", "result", callee.clone()) else {
                continue;
            };
            for (fact, route) in receipts {
                let mut domain = w.base.clone();
                domain.mark = MarkRef::Operand(at);
                domain.witness = MarkWitness::Edge(at, normal);
                let arm = self.branch(at);
                let evidence = route
                    .iter()
                    .map(|&x| format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt))
                    .collect::<Vec<_>>()
                    .join(" → ");
                out.push(Proven {
                    execution:Default::default(),
                    node,
                    domain,
                    fact,
                    evidence,
                    order: (0, 0, 0),
                    arm,
                    cue: arm.and_then(|(x, y)| self.cue(x, y)),
                    route,
                    context: vec![Cut::At(at), Cut::OnEdge(at, normal)],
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
        let mut runtime = None;
        let mut drops = w.drops.clone();
        for &at in &self.reachable {
            let Some(TerminatorKind::Drop{place,replace:true,..}) = self.term(at) else { continue };
            if self.environment(*place).is_none() { continue }
            let id=PlaceId::new(self.tcx,*place);
            if !drops.iter().any(|(p,t,..)|p==&id && at==*t) {
                let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
                drops.push((id,at,None,false,row,None));
            }
        }
        if w.detached.is_none(){
            for &at in &self.reachable{
                let Some(TerminatorKind::Drop{place,replace:false,..})=self.term(at) else{continue};
                let Some(l)=place.as_local() else{continue};
                if self.mir[at.block].is_cleanup || self.product_parameter(l).is_none(){continue}
                let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
                let Some(&(line,_))=extra.rows.get(&row) else{continue};
                let Some((node,binding,issue))=out.iter().find_map(|p|{
                    let Fact::Parameter{part:Some(part),dest,..}=&p.fact else{return None};
                    let MarkWitness::Point(Cut::At(issue))=p.domain.witness else{return None};
                    if part.source.local!=l{return None}
                    Some((*extra.exits.get(&(body,dest.id.clone(),line))?,dest.id.clone(),issue))
                }) else{continue};
                let Some(rt)=runtime.get_or_insert_with(||runtime::Replay::new(self)).as_ref() else{continue};
                let Some((fact,evidence,text))=rt.pattern_drop(self,at,&PlaceId::local(l)) else{continue};
                let mut domain=w.base.clone();
                domain.mark=MarkRef::Operand(at);
                domain.witness=MarkWitness::Point(Cut::At(at));
                let arm=self.branch(at);
                let mut proof=Proven{execution:Default::default(),node,domain,context:vec![Cut::At(at)],route:vec![at],
                    arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),evidence,
                    order:(1,2,l.index()),fact,both:None,expansion:None,capture:None,departure:None,
                    last_read:None,approach:None,contrast:None};
                proof.execution.input_drop=Some((binding,format!("{issue:?}"),text));
                out.push(proof);
            }
        }
        // Cleanup still appears in borrowck when the runtime pass
        // removes an empty drop. Bind it to the explicit panic only.
        if w.detached.is_none(){
            for &call in &self.reachable{
                let Some(TerminatorKind::Call{target:None,unwind:UnwindAction::Cleanup(_),..})=self.term(call) else{continue};
                for (bb,data) in self.mir.basic_blocks.iter_enumerated(){
                    let TerminatorKind::Drop{place,replace:false,..}=data.terminator().kind else{continue};
                    if !data.is_cleanup || place.as_local().is_none() || !self.names.contains_key(&place.local){continue}
                    let at=self.mir.terminator_loc(bb);
                    let Some((_,route))=self.explicit_unwind(call,at) else{continue};
                    let Some(rt)=runtime.get_or_insert_with(||runtime::Replay::new(self)).as_ref() else{continue};
                    let Some((fact,evidence))=rt.empty_site(self,at,&PlaceId::local(place.local),false,Some(call)) else{continue};
                    let Fact::CheckedUse{place,..}=&fact else{continue};
                    let row=self.tcx.row_of(self.mir.source_info(call).span.source_callsite()).0;
                    let Some(node)=extra.reserve(body,at,row,"dot","cleanup",place.name.clone()) else{continue};
                    let mut domain=w.base.clone();
                    domain.mark=MarkRef::Operand(at);
                    domain.witness=MarkWitness::Point(Cut::At(at));
                    out.push(Proven{execution:Default::default(),node,domain,fact,evidence,
                        order:(route.len(),2,1),arm:None,cue:None,route,context:vec![Cut::At(at)],
                        both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
                }
            }
        }
        // A return from a failed pattern can reach a second Drop on
        // the same input. Reconstruct this occurrence from borrowck and
        // the elaborated body even when no drop event was plotted.
        if w.detached.is_none(){
            for &at in &self.reachable{
                let Some(TerminatorKind::Drop{place,replace:false,..})=self.term(at) else{continue};
                let Some(l)=place.as_local() else{continue};
                if self.mir[at.block].is_cleanup || !self.names.contains_key(&l) &&
                    !self.mir.args_iter().any(|a|a==l){continue}
                let ty=place.ty(self.mir,self.tcx).ty;
                if !matches!(ty.kind(),ty::Tuple(_)) && !ty.ty_adt_def().is_some_and(|d|d.is_enum()||d.is_struct()){continue}
                let id=PlaceId::local(l);
                if drops.iter().any(|(p,x,e,_,_,leg)|*p==id && *x==at && e.is_none() && leg.is_none()) ||
                    out.iter().any(|p|p.domain.witness==MarkWitness::Point(Cut::At(at)) &&
                        matches!(p.fact,Fact::Drop{..}|Fact::NoPayload{..}|Fact::CheckedUse{..})){continue}
                let Some(rt)=runtime.get_or_insert_with(||runtime::Replay::new(self)).as_ref() else{continue};
                // The same product may have a second scope exit
                // (for instance the failed test in a let-else).
                // An earlier empty drop is not evidence for this site.
                if rt.fixed_variant(self,at,&id).is_none() &&
                    rt.skipped_payload(self,at,&id).is_none() &&
                    rt.checked_use(self,at,&id,false).is_none(){continue}
                let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
                drops.push((id,at,None,false,row,None));
            }
        }
        // One shared enum drop can serve a residual return, an
        // unrelated earlier return and a failed let-else on this very
        // enum. Recover the latter independently of the folded row.
        if w.detached.is_none(){
            let mut shared=out.iter().filter_map(|r|match (&r.fact,&r.domain.witness){
                (Fact::Drop{place,decision:DropDecision::Variant{..},exit:Some(_),flag:false,..},
                    MarkWitness::Point(Cut::At(at)))=>Some((place.id.clone(),*at)),
                _=>None,
            }).collect::<BTreeSet<_>>();
            for (p,at,exit,temp,_,_) in &drops{
                if exit.is_some() && !temp && !self.mir[at.block].is_cleanup &&
                    p.projection.is_empty() && !self.raw.mir.steps[&loc(*at)].variant_fields.is_empty(){
                    shared.insert((p.clone(),*at));
                }
            }
            for (id,at) in shared{
                for &exit in self.definitions.get(&Local::from_usize(0)).into_iter().flatten(){
                    if !matches!(self.assignment(exit),Some((dst,Rvalue::Aggregate(..))) if dst.as_local()==Some(Local::from_usize(0))) ||
                        self.destruction_route(Some(exit),None,at).is_none(){continue}
                    let span=self.mir.source_info(exit).span;
                    if span.is_dummy() || span.from_expansion(){continue}
                    let row=self.tcx.row_of(span).0;
                    drops.push((id.clone(),at,Some(exit),false,row,None));
                }
            }
        }
        for (p, at, exit, temp, row, leg) in &drops {
            let at = *at;
            let unwind = self.mir[at.block].is_cleanup;
            let selected = leg.filter(|_| !unwind);
            let mut known=if !unwind && !*temp && exit.is_none() && leg.is_none() && w.detached.is_none() &&
                matches!(self.term(at),Some(TerminatorKind::Drop{place,replace:false,..}) if
                    place.ty(self.mir,self.tcx).ty.ty_adt_def().is_some_and(|d|d.is_enum())){
                runtime.get_or_insert_with(||runtime::Replay::new(self)).as_ref().and_then(|rt|rt.fixed_variant(self,at,p))
            }else{None};
            if known.is_some(){
                let mut replaced=false;
                let mut kept=0;
                out.retain_mut(|x|{
                    let in_prefix=kept<first_new;kept+=1;
                    if !matches!(&x.fact,Fact::Drop{place,exit:None,leg:None,..} if
                        place.id==*p && x.domain.witness==MarkWitness::Point(Cut::At(at))){return true}
                    let Some((fact,evidence))=known.take() else{
                        if in_prefix {first_new-=1;}
                        kept-=1;
                        return false
                    };
                    x.fact=fact;x.evidence=evidence;replaced=true;true
                });
                if replaced{continue}
            }
            if out.iter().any(|x|matches!(&x.fact,Fact::Drop{place,exit:e,leg:b,..} if place.id==*p &&
                    *e==exit.map(loc)&&*b==selected.map(loc) && x.domain.witness==MarkWitness::Point(Cut::At(at)))) {continue}
            let Some(route) = self.destruction_route(*exit, *leg, at) else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let Some((mut fact, mut evidence)) = (if known.is_some(){None}else{state
                .destruction(self, p, at, *temp, *exit, &domain.witness)
                .or_else(|| {
                    if !w.retained.contains(&(at, p.clone())) &&
                        !matches!(self.term(at),Some(TerminatorKind::Drop{place,replace:true,..}) if
                            self.environment(*place).is_some() && PlaceId::new(self.tcx,*place)==*p) {
                        return None;
                    }
                    runtime
                        .get_or_insert_with(|| runtime::Replay::new(self))
                        .as_ref()?
                        .drop_at(self, at, p, *temp, *exit)
                })})
            else {
                // A static use without a runtime destructor needs a
                // separate certificate for both views of this exact slot.
                if unwind || exit.is_some() || leg.is_some() || w.detached.is_some() {
                    continue;
                }
                runtime.get_or_insert_with(|| runtime::Replay::new(self));
                let Some((fact, evidence)) = known.or_else(||runtime
                    .as_ref()
                    .and_then(Option::as_ref)
                    .and_then(|rt| if *temp{None}else{rt.skipped_payload(self, at, p)}
                        .or_else(||rt.checked_use(self,at,p,*temp))))
                else {
                    continue;
                };
                let (Fact::NoPayload {place,..} | Fact::CheckedUse{place,..}) = &fact else {
                    continue;
                };
                let Some(node) =
                    extra.reserve(body, at, *row, "dot", "cleanup", place.name.clone())
                else {
                    continue;
                };
                let arm = self.branch(at);
                out.push(Proven {
                    execution:Default::default(),
                    node,
                    domain,
                    fact,
                    evidence,
                    order: (route.len(), 2, 1),
                    arm,
                    cue: arm.and_then(|(a, b)| self.cue(a, b)),
                    route,
                    context: vec![Cut::At(at)],
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: None,
                    last_read: None,
                    approach: None,
                    contrast: None,
                });
                continue;
            };
            if let Some(visible) = &w.detached {
                self.detached_drop(w, visible, extra, at, *row, fact, evidence, out);
                continue;
            }
            let Fact::Drop { place, leg: b, .. } = &mut fact else {
                continue;
            };
            *b = selected.map(loc);
            if exit.is_some() {
                evidence.push_str(&format!("; selected cleanup path {route:?}"));
            }
            let (role, label) = if *temp {
                ("temporary_drop", "(temporary)".to_owned())
            } else {
                ("drop", place.name.clone())
            };
            let Some(node) = extra.reserve(body, at, *row, "dot", role, label) else {
                continue;
            };
            let arm = exit
                .zip(selected)
                .filter(|(x, _)| matches!(self.term(*x), Some(TerminatorKind::SwitchInt { .. })))
                .or_else(|| self.branch(at))
                .or_else(|| exit.and_then(|x| self.branch(x)));
            let mut context = vec![Cut::At(at)];
            if let Some(x) = exit {
                context.push(leg.map_or(Cut::Before(*x), |b| Cut::OnEdge(*x, b)));
            }
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                fact,
                evidence,
                order: (route.len(), 2, 0),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route,
                context,
                both: None,
                expansion: None,
                capture: None,
                departure: *exit,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
        first_new
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A reservation and a loan end do not delimit the *active*
    // interval. In particular, a method can hand back a reference.
    // Cover activations that have no coincident return boundary.
    fn extra_activations(&self, w: &Unplaced, extra: &mut marks::Extra<'_>, out: &mut Vec<Proven>) {
        let mut reservations = BTreeMap::new();
        let mut active = BTreeSet::new();
        for p in out.iter() {
            if p.capture.is_some() {
                continue;
            }
            match &p.fact {
                Fact::Reserve { loan, .. } => {
                    if let Some(k) = loan.index {
                        reservations.insert(k, loan.clone());
                    }
                }
                Fact::Activate { loan, .. } => {
                    active.extend(loan.index);
                    if let Some(both) = &p.both {
                        active.extend(both.second.index)
                    }
                }
                _ => (),
            }
        }
        for (k, loan) in reservations {
            if active.contains(&k) || loan.kind != LoanKind::Mutable {
                continue;
            }
            let Some((&issue, bd)) = self.bwf.borrow_set.location_map().get_index(k) else {
                continue;
            };
            let TwoPhaseActivation::ActivatedAt(at) = bd.activation_location() else {
                continue;
            };
            if !self.reachable.contains(&at)
                || loan.issue != format!("{issue:?}")
                || bd.region().as_u32() != loan.region
                || loan.source.id != PlaceId::new(self.tcx, bd.borrowed_place())
            {
                continue;
            }
            let slot = bd.assigned_place();
            let site = if !self.continuous(k,at) {
                // Require the same stored reference operand at this
                // precise activation even if a write killed the loan
                // on the *path used to get it*. No access claim.
                if bd.borrowed_place().as_local().is_some()
                    || !self.live_since(issue,None,loan.region,at)
                    || self.consumer(issue,slot)!=Some(at){continue}
                if self.activation_method(issue,at).is_some(){
                    ActivationSite::Saved
                }else{
                    let Some(input)=self.passed_value(issue,slot) else{continue};
                    ActivationSite::SavedArgument(input)
                }
            }else if let Some(TerminatorKind::Call { args, .. }) = self.term(at) {
                if !args.iter().any(|o| o.node.place() == Some(slot)) {
                    continue;
                }
                if bd.borrowed_place().as_local().is_some()
                    && loan.needs_mut.is_some()
                    && loan.source.ty == Category::Value
                {
                    ActivationSite::Direct
                } else {
                    ActivationSite::Call
                }
            } else {
                match self.assignment(at) {
                    Some((_, Rvalue::Aggregate(_, ops)))
                        if ops.iter().any(|op| op.place() == Some(slot)) =>
                    {
                        ActivationSite::Aggregate
                    }
                    Some((dest, Rvalue::Cast(CastKind::PointerCoercion(..), op, target)))
                        if op.place() == Some(slot)
                            && matches!(target.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_slice())
                            && matches!(slot.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_array()) =>
                    {
                        self.passed_value(at,*dest).map_or(ActivationSite::Slice,ActivationSite::SliceInput)
                    }
                    _ => continue,
                }
            };
            let span = self.mir.source_info(at).span.source_callsite();
            if span.is_dummy() {
                continue;
            }
            let row = self.tcx.row_of(span).0;
            let Some(node) = extra.reserve(
                w.base.body.def_index(),
                at,
                row,
                "dot",
                "activation",
                loan.source.name.clone(),
            ) else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let arm = self.branch(at);
            let evidence = format!(
                "BorrowSet bw{k} {issue:?} assigns {slot:?}, ActivatedAt({at:?}) {}",
                self.raw.mir.steps[&loc(at)].stmt
            );
            let fact = Fact::Activate {
                method: self.activation_method(issue, at),
                loan,
                site,
            };
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                fact,
                evidence,
                order: (0, 1, k),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route: vec![issue, at],
                context: vec![Cut::At(at)],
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
}

impl Compiler<'_, '_> {
    // A folded mark may have no single home, e.g. if both arms
    // construct the same struct. Enumerate whole assignments separately
    // from the drawing, then qualify each occurrence by its own path.
    fn unstated_arrivals(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        let mut arrivals=BTreeSet::new();
        for p in out.iter(){
            let l=match p.fact(){
                Fact::Store{dest,..}|Fact::Parameter{dest,..}|Fact::StaticCopy{dest,..}=>dest.id.local,
                _=>continue
            };
            if let MarkWitness::Point(Cut::At(x))|MarkWitness::Edge(x,_)=p.domain.witness{arrivals.insert((l,x));}
        }
        for &at in &self.reachable{
            let Some((slot,rv))=self.assignment(at) else{continue};
            let Some(l)=slot.as_local() else{continue};
            let decl=&self.mir.local_decls[l];
            if arrivals.contains(&(l,at)) || !decl.is_user_variable() || self.mir[at.block].is_cleanup
                || !self.names.contains_key(&l) || decl.source_info.span.from_expansion()
                || matches!(decl.local_info(),LocalInfo::User(BindingForm::RefForGuard(_)))
                || matches!(rv,Rvalue::Ref(_,BorrowKind::Fake(_),_)){continue}
            let Some(dest)=self.named(*slot) else{continue};
            let span=self.mir.source_info(at).span.source_callsite();
            if span.is_dummy(){continue}
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,
                "dot","acquire",dest.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            let origin=self.item_read(at,rv).or_else(||self.construction(rv));
            let fact=if let Some(part)=self.pattern(at,&dest,rv){
                Fact::Parameter{dest,wild:false,part:Some(part)}
            }else{
                Fact::Store{dest,stored:None,iterator:self.iterators.contains(&l),origin}
            };
            out.push(Proven{execution:Default::default(),node,domain,context:vec![Cut::At(at)],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),evidence:self.raw.mir.steps[&loc(at)].stmt.clone(),
                order:(0,2,l.index()),fact,both:None,expansion:None,capture:None,departure:None,
                last_read:None,approach:None,contrast:None});
        }
    }

    // A wildcard mention of an owner needs no read. Reaching a
    // projected place through a reference can still keep it live.
    // Match an actual wildcard initializer, never a match scrutinee.
    // Field assignment survives even if DropAndReplace simplifies
    // away. A constant union write selects storage, not an independent
    // owner. Do not infer anything about the other views of the union.
    fn field_writes(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for &at in &self.reachable{
            let Some((q,Rvalue::Use(op)))=self.assignment(at) else{continue};
            let [ProjectionElem::Field(f,ty)]=q.projection.as_slice() else{continue};
            let decl=&self.mir.local_decls[q.local];
            let Some(adt)=decl.ty.ty_adt_def() else{continue};
            let span=self.mir.source_info(at).span;
            if !decl.is_user_variable() || self.mir[at.block].is_cleanup || span.from_expansion() || span.is_dummy(){continue}
            let Some(root)=self.names.get(&q.local) else{continue};
            let id=PlaceId::new(self.tcx,*q);
            if out.iter().any(|r|matches!(&r.fact,Fact::Store{dest,..}|Fact::Constant{dest,..} if dest.id==id)
                && matches!(r.domain.witness,MarkWitness::Point(Cut::At(x)) if x==at)){continue}
            if adt.is_enum(){continue}
            let name=format!("{root}.{}",adt.non_enum_variant().fields[*f].name);
            let fact=if adt.is_union() && self.primitive_constant(op){
                Fact::Constant{dest:Named{id,name:name.clone(),components:vec![],ty:self.category(*ty)},operand:0}
            }else if adt.is_struct() && matches!(op,Operand::Move(_)) &&
                self.prev.get(&at).is_some_and(|ps|matches!(ps.as_slice(),[from] if
                    matches!(self.term(*from),Some(TerminatorKind::Drop{place,replace:true,target,..})
                        if place==q && target.start_location()==at))) {
                let Some(dest)=self.named(*q) else{continue};
                Fact::Store{dest,origin:None,stored:None,iterator:false}
            }else{continue};
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,"dot","acquire",name) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            out.push(Proven{execution:Default::default(),node,domain,fact,context:vec![Cut::At(at)],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),order:(0,2,0),
                evidence:format!("{at:?} {q:?} receives {op:?}"),both:None,expansion:None,capture:None,
                departure:None,last_read:None,approach:None,contrast:None});
        }
    }

    fn wildcard_places(&mut self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        use rustc_hir::{intravisit::{self, Visitor}, LetStmt, PatKind};
        #[derive(Default)]
        struct Wild(Vec<rustc_span::Span>);
        impl<'v> Visitor<'v> for Wild {
            fn visit_local(&mut self,l:&'v LetStmt<'v>){
                if matches!(l.pat.kind,PatKind::Wild) && !l.span.from_expansion(){
                    if let Some(init)=l.init { self.0.push(init.span); }
                }
                intravisit::walk_local(self,l);
            }
        }
        let mut wild=None;
        for &at in &self.reachable{
            let bb=&self.mir[at.block];
            if bb.is_cleanup{continue}
            let Some(StatementKind::PlaceMention(q))=bb.statements.get(at.statement_index).map(|s|&s.kind) else{continue};
            let l=q.local;
            if !matches!(q.projection.first(),Some(ProjectionElem::Deref))
                || !self.mir.local_decls[l].ty.is_ref() || !self.names.contains_key(&l){continue}
            let span=self.mir.source_info(at).span;
            if span.is_dummy() || span.from_expansion(){continue}
            let init=wild.get_or_insert_with(|| {
                let mut v=Wild::default();
                if let Some(body)=self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().expect_local()){
                    v.visit_body(body);
                }
                v.0
            });
            if !init.contains(&span){continue}
            self.live.seek_after_primary_effect(at);
            if !self.live.get().contains(l){continue}
            self.live.seek_before_primary_effect(at);
            if self.live.get().contains(l){continue}
            let Some(holder)=self.named(Place::from(l)) else{continue};
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,
                "dot","last_use",holder.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            out.push(Proven{execution:Default::default(),node,domain,context:vec![Cut::At(at)],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),
                evidence:format!("wildcard PlaceMention({q:?}) at {at:?}, {l:?} live on entry, dead on exit"),
                order:(0,1,l.index()),fact:Fact::DirectLimit{limit:ReferenceLimitKind::Mention,holder,exposed:self.exposed.contains(&l)},
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }

    // An assignment need not be followed by any use of that particular
    // value. Do not call the assignment a read or a loan end. Check liveness
    // immediately after the write, including any backedge before a new def.
    fn unread_references(&mut self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for &at in &self.reachable{
            let (dest,returned)=match self.term(at){
                Some(TerminatorKind::Call{destination,target:Some(bb),..})=>(*destination,Some(bb.start_location())),
                _=>match self.assignment(at){
                    Some((dest,_))=>(*dest,None),
                    _=>continue,
                }
            };
            let Some(l)=dest.as_local() else{continue};
            let decl=&self.mir.local_decls[l];
            if !decl.ty.is_ref() || !decl.is_user_variable() || self.exposed.contains(&l)
                || !self.names.contains_key(&l) || self.mir[at.block].is_cleanup {continue}
            let span=self.mir.source_info(at).span;
            if span.is_dummy() || decl.source_info.span.from_expansion(){continue}
            // FakeRead(ForLet) checks that the initializer ran. It is
            // rustc's own use of the binding, never a student read.
            // A call writes only on its normal edge. A compiler check
            // can be preceded by clean-up of the call's operand slots.
            let mut first=returned.unwrap_or_else(||at.successor_within_block());
            let block=&self.mir[first.block];
            if returned.is_some(){
                while matches!(block.statements.get(first.statement_index).map(|s|&s.kind),
                    Some(StatementKind::StorageDead(x)) if *x!=l){
                    first=first.successor_within_block();
                }
            }
            let mut after=first;
            if matches!(block.statements.get(first.statement_index).map(|s|&s.kind),
                Some(StatementKind::FakeRead(r)) if matches!(r.0,FakeReadCause::ForLet(None)) && r.1.as_local()==Some(l)){
                after=first.successor_within_block();
            }
            if matches!(block.statements.get(after.statement_index).map(|s|&s.kind),
                Some(StatementKind::AscribeUserType(a,_)) if a.0.as_local()==Some(l)){
                after=after.successor_within_block();
            }
            self.live.seek_after_primary_effect(after);
            if self.live.get().contains(l) || self.raw.mir.steps[&loc(at)].uses.contains(&l.as_u32()){continue}
            let Some(holder)=self.named(Place::from(l)) else{continue};
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span.source_callsite()).0,
                "dot","last_use",holder.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            let limit=if let Some(to)=returned{
                domain.witness=MarkWitness::Edge(at,to);
                ReferenceLimitKind::UnreadResult
            }else{
                domain.witness=MarkWitness::Point(Cut::At(at));
                ReferenceLimitKind::Unread
            };
            let arm=self.branch(at);
            out.push(Proven{execution:Default::default(),node,domain,context:vec![Cut::At(at)],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),
                evidence:format!("reference assigned to {l:?} at {at:?}, dead in MaybeLiveLocals before {after:?}"),
                order:(0,1,l.index()),fact:Fact::DirectLimit{limit,holder,exposed:false},
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }

    fn direct_limits(&mut self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for limit in &w.references{
            let (l,at)=(limit.local,limit.at);
            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup {continue}
            let Some(holder)=self.named(Place::from(l)) else{continue};
            if holder.ty==Category::Value || !self.mir.local_decls[l].ty.is_ref(){continue}
            if out.iter().any(|p|match p.fact(){
                Fact::LastUse{holder:h,..} if h.id==holder.id=>
                    matches!(p.domain.witness,MarkWitness::Point(Cut::At(x)) if x==at) && limit.after.is_none(),
                Fact::CallerBoundary{holder:h,boundary,..} if h.id==holder.id=>
                    p.last_read==Some(at) && limit.after.is_none() ||
                    matches!(p.domain.witness,MarkWitness::Edge(x,y) if x==at &&
                        (limit.after==Some(y) && matches!(boundary,Boundary::Leg|Boundary::Demand{branch:true,..}) || (limit.after.is_none() && matches!(boundary,Boundary::Direct)))),
                _=>false
            }){continue}
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            let mut arm=self.branch(at);
            let (kind,cut,evidence)=if let (Some(to),Some(TerminatorKind::FalseEdge{real_target,imaginary_target}))=
                (limit.after,self.term(at)){
                let checked=imaginary_target.start_location();
                if real_target.start_location()!=to || !self.real_edge(at,to) || !self.dead_on_entry(to,l) ||
                    self.dead_on_entry(checked,l) || self.dead_on_entry(at,l){continue}
                let kind=if self.mir.args_iter().any(|a|a==l){
                    ReferenceLimitKind::Pattern
                }else{
                    let Some([split])=self.prev.get(&at).map(Vec::as_slice) else{continue};
                    if !self.real_edge(*split,at) || self.exposed.contains(&l) ||
                        !matches!(self.term(*split),Some(TerminatorKind::SwitchInt{discr,..})
                            if discr.place().is_some_and(|q|q.local==l && q.is_indirect())){continue}
                    ReferenceLimitKind::TestedLocal
                };
                domain.witness=MarkWitness::Edge(at,to);
                (kind,Cut::OnEdge(at,to),
                    format!("{l:?} directly live at {at:?} and on checked target {checked:?}, dead at real target {to:?}"))
            }else if let Some(to)=limit.after{
                if self.invalid_choice(to) || !self.real_edge(at,to) || !matches!(self.term(at),Some(TerminatorKind::SwitchInt{..}))
                    || !self.dead_on_entry(to,l){continue}
                let Some(others)=self.next.get(&at).cloned() else{continue};
                if !others.iter().any(|&other|other!=to && !self.invalid_choice(other) && !self.dead_on_entry(other,l)){continue}
                arm=Some((at,to));
                domain.witness=MarkWitness::Edge(at,to);
                (ReferenceLimitKind::Branch,Cut::OnEdge(at,to),format!("{l:?} dead at {to:?}, live at another successor of {at:?}"))
            }else{
                // This is a direct read, including writing through
                // the slot. Dereferencing the reference is a use even
                // when it is not a right-hand-side operand.
                let s=&self.raw.mir.steps[&loc(at)];
                if !s.uses.contains(&l.as_u32()) || !self.uses.touches.get(&l).is_some_and(|v|v.contains(&at)){continue}
                if let Some(s)=self.mir[at.block].statements.get(at.statement_index){
                    let StatementKind::Assign(a)=&s.kind else{continue};
                    if matches!(a.1,Rvalue::Ref(_,BorrowKind::Fake(_),_)){continue}
                }
                self.live.seek_before_primary_effect(at);
                let replaces=self.assignment(at).is_some_and(|(p,_)|p.as_local()==Some(l)) ||
                    matches!(self.term(at),Some(TerminatorKind::Call{destination,..}) if destination.as_local()==Some(l));
                if self.live.get().contains(l) && !replaces{continue}
                domain.witness=MarkWitness::Point(Cut::At(at));
                let kind=if replaces{ReferenceLimitKind::Updated}else{ReferenceLimitKind::Current};
                (kind,Cut::At(at),format!("direct use of {l:?} at {at:?}, replaced={replaces}, successor live={}",self.live.get().contains(l)))
            };
            let span=self.mir.source_info(at).span.source_callsite();
            if span.is_dummy(){continue}
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,
                "dot","last_use",holder.name.clone()) else{continue};
            // This direct-use request can be the only one on a one-line
            // if-let. Keep the precise defining assignment when the
            // single-definition proof for a pattern reference succeeds.
            let exact=if kind==ReferenceLimitKind::Current &&
                matches!(self.definitions.get(&l).map(Vec::as_slice), Some([d])
                    if self.payload_borrow(&holder,*d).is_some()){
                self.last_use(at,&holder.id)
            }else{None};
            out.push(Proven{execution:Default::default(),node,domain,context:vec![cut],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),evidence,
                order:(0,1,l.index()),fact:exact.unwrap_or(Fact::DirectLimit{limit:kind,holder,exposed:self.exposed.contains(&l)}),
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }
}

impl Compiler<'_, '_> {
    // Guard locals are aliases of the eventual pattern variable. In
    // particular, a guard over Some(make()) has no stable named owner
    // before the match. The user can still refer to its pattern name.
    fn temporary_guards(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for &at in &self.reachable{
            let Some((tmp,Rvalue::Ref(_,BorrowKind::Shared,q)))=self.assignment(at) else{continue};
            let Some(guard)=tmp.as_local() else{continue};
            let LocalInfo::User(BindingForm::RefForGuard(actual))=self.mir.local_decls[guard].local_info() else{continue};
            let source=PlaceId::new(self.tcx,*q);
            let Some((slot,name))=self.guard_binding(at,&source) else{continue};
            let Some(binding)=self.named(Place::from(*actual)) else{continue};
            if binding.name!=name || self.mir[at.block].is_cleanup {continue}
            if out.iter().any(|p|matches!(&p.fact,Fact::Borrow{loan,to:None,formatting:None,..}
                if loan.issue==format!("{at:?}") && loan.source.id==source)){continue}
            let ty=self.tcx.erase_and_anonymize_regions(self.mir.local_decls[*actual].ty);
            let copy=self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),ty);
            let span=self.mir.source_info(at).span.source_callsite();
            if span.is_dummy(){continue}
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,"dot","guard",name) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            let evidence=format!("{at:?} {tmp:?} = &{q:?}, RefForGuard({actual:?})");
            out.push(Proven{execution:Default::default(),node,domain,context:vec![Cut::At(at)],route:vec![at],
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),evidence,order:(0,0,guard.index()),
                fact:Fact::GuardView{source,slot,binding,copy},both:None,expansion:None,capture:None,departure:None,
                last_read:None,approach:None,contrast:None});
        }
    }
}
