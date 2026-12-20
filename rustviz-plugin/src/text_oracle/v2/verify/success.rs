//! One successful ? can have two marks. The value is prepared on
//! the Continue leg, but a later argument can still return early.
//! Prove the flow backwards from the eventual call or return slot.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn success_path(
        &self,
        goal: &SuccessGoal,
        p: Place<'tcx>,
        at: Location,
        parts: &mut Vec<Component>,
        path: &mut Vec<Location>,
    ) -> Option<()> {
        if path.len() > 24 {
            return None;
        }
        let def = self.prior(p, at)?;
        if path.contains(&def) {
            return None;
        }
        path.push(def);
        if def == goal.read {
            return Some(());
        }
        let r = if self.raw.mir.steps.get(&loc(def))?.vec_list {
            let TerminatorKind::Call { destination, .. } = self.term(def)? else {
                return None;
            };
            if *destination != p || !matches!(self.store_origin(def)?, StoreOrigin::Vector { .. }) {
                return None;
            }
            let list = self.vector_array(def)?;
            path.extend([list.pass, list.build]);
            &self.assignment(list.build)?.1
        } else {
            let (out, r) = self.assignment(def)?;
            if *out != p {
                return None;
            }
            r
        };
        match r {
            Rvalue::Ref(r,BorrowKind::Shared,q)
                if q.projection[..]==[ProjectionElem::Deref]
                    && matches!(r.kind(),ty::ReVar(_))
                    && matches!(self.mir.local_decls[q.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                    && self.follow_reborrow(self.prior(Place::from(q.local),def)?,Place::from(q.local))==Some(def) =>
            {
                self.success_path(goal,Place::from(q.local),def,parts,path)
            }
            // The success value itself moved into the local. A method
            // called on that value can take a fresh mutable reborrow.
            // Prove that specific activation and the reaching definition.
            Rvalue::Ref(r,BorrowKind::Mut { .. },q)
                if q.projection[..]==[ProjectionElem::Deref]
                    && matches!(r.kind(),ty::ReVar(_))
                    && matches!(self.mir.local_decls[q.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                    && goal.call.is_some() && parts.is_empty() && !goal.copy
                    && self.prior(Place::from(q.local),def)==Some(goal.read)
                    && self.follow_reborrow(goal.read,Place::from(q.local))==Some(def) =>
            {
                self.success_path(goal,Place::from(q.local),def,parts,path)
            }
            Rvalue::Use(input) => {
                self.passing(input)?;
                self.success_path(goal, input.place()?, def, parts, path)
            }
            Rvalue::Aggregate(k, ops) => {
                for (i, op) in ops.iter().enumerate() {
                    let Some(value) = op.place() else { continue };
                    self.passing(op)?;
                    let (n, m) = (parts.len(), path.len());
                    parts.push(self.component(k, i, ops.len())?);
                    if self
                        .success_path(goal, value, *path.last()?, parts, path)
                        .is_some()
                    {
                        return Some(());
                    }
                    parts.truncate(n);
                    path.truncate(m);
                }
                None
            }
            _ => None,
        }
    }

    fn success(&self, g: &SuccessGoal) -> Option<(Delivery, Vec<Location>)> {
        let (initial, Rvalue::Use(op)) = self.assignment(g.read)? else {
            return None;
        };
        let slot = op.place()?;
        let mode = self.passing(op)?;
        if g.source != PlaceId::new(self.tcx, slot)
            || !self.question_slots.contains(&slot.local)
            || mode != if g.copy { Pass::Copy } else { Pass::Move }
            || initial.as_local().is_none()
        {
            return None;
        }
        let (origin, mut defs) = self.desugared_item(slot, g.read)?;
        let mut candidates = vec![];
        if let Some(at) = g.call {
            let TerminatorKind::Call { args, target, .. } = self.term(at)? else {
                return None;
            };
            for (i, arg) in args.iter().enumerate() {
                if let Some((j, normal)) = g.arrival {
                    if i != j
                        || target.map(|b| b.start_location()) != Some(normal)
                        || !self.real_edge(at, normal)
                    {
                        continue;
                    }
                }
                let Some(p) = arg.node.place() else { continue };
                let mut path = vec![at];
                let mut parts = vec![];
                if self.success_path(g, p, at, &mut parts, &mut path).is_none() {
                    continue;
                }
                self.passing(&arg.node)?;
                let recipient = self.parameter_target(at, i)?;
                candidates.push((recipient, parts, path));
            }
        } else {
            if g.arrival.is_some() {
                return None;
            }
            for &at in self.definitions.get(&RETURN_PLACE)? {
                let Some((out, rv)) = self.assignment(at) else {
                    continue;
                };
                let ops = match rv {
                    Rvalue::Use(op) => vec![(op, None)],
                    Rvalue::Aggregate(k, ops) => ops
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| Some((o, Some(self.component(k, i, ops.len())?))))
                        .collect(),
                    _ => continue,
                };
                for (input, part) in ops {
                    let Some(p) = input.place() else { continue };
                    let mut path = vec![at];
                    let mut parts: Vec<_> = part.into_iter().collect();
                    if at != g.read && self.success_path(g, p, at, &mut parts, &mut path).is_none()
                    {
                        continue;
                    }
                    self.passing(input)?;
                    let mut dest = self.receiving_place(*out)?;
                    let root = dest.id.clone();
                    for c in &parts {
                        c.project(&mut dest.id, &mut dest.name)
                    }
                    dest.components = parts.clone();
                    dest.ty = self.category(slot.ty(self.mir, self.tcx).ty);
                    candidates.push((Recipient::Binding { root, dest }, parts, path));
                }
            }
        }
        if candidates.len() != 1 {
            return None;
        }
        let (destination, components, mut path) = candidates.pop()?;
        let reborrow = path.iter().find(|&&point| matches!(self.assignment(point),
            Some((_,Rvalue::Ref(_,BorrowKind::Mut{..},_))))).map(|p|format!("{p:?}"));
        path.extend(defs.iter().copied());
        path.reverse();
        let parcel = Parcel::Success {
            arrow: g.arrow,
            local: g.source.clone(),
            arrival: g.arrival.map(|(_, n)| format!("{n:?}")),
        };
        Some((
            Delivery {
                or_pattern: None,
                reborrow,
                origin,
                destination,
                components,
                parcel: Some(parcel),
                mode,
                read: g.read,
                definitions: std::mem::take(&mut defs),
                operand: Some(0),
                input: Some(g.source.clone()),
                selector: None,
                binding_read: None,
                same_arm: false,
                extracted: false,
                selection: vec![],
                source_side: g.arrival.is_none(),
                receipt: false,
            },
            path,
        ))
    }

    pub(super) fn successes(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        for g in &w.successes {
            let Some((d, route)) = self.success(g) else {
                continue;
            };
            let (at, kind, label) = match (&d.destination, g.arrival, g.call) {
                (Recipient::Argument { callee, .. }, Some(_), Some(at)) => {
                    (at, "fn", callee.clone())
                }
                (_, None, _) => (g.read, "dot", "the success value from ?".into()),
                _ => continue,
            };
            let mut domain = w.base.clone();
            let Some(node) =
                extra.reserve(domain.body.def_index(), at, g.row, kind, "delivery", label)
            else {
                continue;
            };
            domain.mark = MarkRef::Operand(at);
            let cut = Cut::At(at);
            domain.witness = MarkWitness::Point(cut);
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
                fact: Fact::Handoff {
                    delivery: Box::new(d),
                },
                route,
                order: (0, 3, g.arrow),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                context: vec![cut],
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
}


// A success receipt says nothing about the other outcome. Follow the
// failure operand backwards from the conversion into the return slot.
// The conversion can change the error type. Prove the reflexive
// conversion separately and never assign Result semantics to a user Try.
impl<'tcx> Compiler<'_, 'tcx>{
    // Result::from_residual returns Err(From::from(e)). Only the
    // reflexive From<E> for E can justify naming the original error.
    // Require a real move out of Break and through every forwarding
    // slot, including the call. A copied payload has different words.
    fn parse_error_move(&self,route:&[Location])->Option<()> {
        let [branch,_,first,more @ ..,convert]=route else{return None};
        let TerminatorKind::Call{args,..}=self.term(*branch)? else{return None};
        let Operand::Move(source)=args.first()?.node else{return None};
        let &[parse]=self.definitions.get(&source.as_local()?)?.as_slice() else{return None};
        let TerminatorKind::Call{func,destination,target:Some(next),..}=self.term(parse)? else{return None};
        let (method,_)=func.const_fn_def()?;
        let imp=self.tcx.inherent_impl_of_assoc(method)?;
        let call=self.mir.source_info(parse).span;
        if self.tcx.item_name(method).as_str()!="parse"
            || !matches!(self.tcx.type_of(imp).skip_binder().kind(),ty::Str)
            || call.from_expansion() || call.is_dummy()
            || !self.mir.source_info(*branch).span.source_callsite().contains(call)
            || source!=*destination || self.exposed.contains(&source.local)
            || self.mir.local_decls[source.local].is_user_variable()
            || self.prev.get(&next.start_location())?.as_slice()!=[parse] {return None}
        self.straight(next.start_location(),*branch)?;
        let (dest,Rvalue::Use(Operand::Move(payload)))=self.assignment(*first)? else{return None};
        let mut current=*dest;
        for &at in more {
            let (dest,Rvalue::Use(Operand::Move(from)))=self.assignment(at)? else{return None};
            if *from!=current{return None}
            current=*dest;
        }
        let TerminatorKind::Call{args,..}=self.term(*convert)? else{return None};
        if !matches!(args.first()?.node,Operand::Move(v) if v==current){return None}
        let error=|ty:ty::Ty<'tcx>|{
            let ty::Adt(def,args)=ty.kind() else{return None};
            self.tcx.is_diagnostic_item(rustc_span::sym::Result,def.did()).then(||args.type_at(1))
        };
        let e=error(source.ty(self.mir,self.tcx).ty)?;
        (error(payload.ty(self.mir,self.tcx).ty)?==e && error(self.mir.return_ty())?==e
            && !self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),
                self.tcx.erase_and_anonymize_regions(e))).then_some(())
    }

    pub(super) fn failure(&self,at:Location)->Option<(Fact,Vec<Location>,Location)>{
        use rustc_hir::LangItem;
        use rustc_span::DesugaringKind::QuestionMark;
        let TerminatorKind::Call{func,args,destination,target:Some(target),..}=self.term(at)? else{return None};
        let [arg]=args.as_ref() else{return None};
        let normal=target.start_location();
        if destination.as_local()!=Some(RETURN_PLACE) || !self.real_edge(at,normal)
            || !self.tcx.is_lang_item(func.const_fn_def()?.0,LangItem::TryTraitFromResidual)
            || !self.mir.source_info(at).span.is_desugaring(QuestionMark){return None}
        let (split,leg)=self.branch(at)?;
        let Cue::Enum{choice:Choice::Residual,source,..}=self.single_cue(split,leg)? else{return None};
        let mut route=vec![at];
        let mut q=arg.node.place()?;
        let mut before=at;
        while let Some(l)=q.as_local(){
            let &[def]=self.definitions.get(&l)?.as_slice() else{return None};
            if self.exposed.contains(&l) || route.contains(&def){return None}
            let (dest,Rvalue::Use(input))=self.assignment(def)? else{return None};
            if *dest!=q || input.place().is_none(){return None}
            self.straight(def,before)?;
            route.push(def);
            before=def;
            q=input.place()?;
        }
        let [ProjectionElem::Downcast(_,v),ProjectionElem::Field(f,_)]=q.projection[..] else{return None};
        let base=Place::from(q.local);
        let ty::Adt(adt,_)=base.ty(self.mir,self.tcx).ty.kind() else{return None};
        if f.index()!=0 || PlaceId::new(self.tcx,base)!=source || self.exposed.contains(&q.local) ||
           !self.tcx.is_lang_item(adt.variant(v).def_id,LangItem::ControlFlowBreak){return None}
        // rustc inserts an imaginary edge to the Continue arm. It
        // constrains liveness but cannot transfer this payload.
        let first=match self.term(leg){
            Some(TerminatorKind::FalseEdge{real_target,..})=>real_target.start_location(),
            _=>leg,
        };
        self.straight(first,before)?;
        let &[branch]=self.definitions.get(&q.local)?.as_slice() else{return None};
        let TerminatorKind::Call{func,args,destination:out,..}=self.term(branch)? else{return None};
        if *out!=base || !self.tcx.is_lang_item(func.const_fn_def()?.0,LangItem::TryTraitBranch)
            || !self.mir.source_info(branch).span.is_desugaring(QuestionMark){return None}
        let [input]=args.as_ref() else{return None};
        let input=input.node.place()?;
        let family=match (input.ty(self.mir,self.tcx).ty.kind(),self.mir.return_ty().kind()){
            (ty::Adt(a,_),ty::Adt(b,_)) if a==b && self.tcx.is_diagnostic_item(rustc_span::sym::Result,a.did())=>"Result",
            (ty::Adt(a,_),ty::Adt(b,_)) if a==b && self.tcx.lang_items().option_type()==Some(a.did())=>"Option",
            _=>"Try"
        };
        route.extend([split,branch]);
        route.reverse();
        let moves_parse_error=family=="Result" && self.parse_error_move(&route).is_some()
            && self.cue(split,leg).is_some();
        let via=ResultPath::EarlyReturn{branch,family,input:PlaceId::new(self.tcx,input),
            residual:PlaceId::new(self.tcx,q),moves_parse_error};
        Some((Fact::Result{callee:"FromResidual::from_residual".into(),dest:self.receiving_place(*destination)?,via},route,normal))
    }
    pub(super) fn early_returns(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        use crate::row_space::RowOf;
        for bb in self.mir.basic_blocks.indices(){
            let at=self.mir.terminator_loc(bb);
            let Some((fact,route,normal))=self.failure(at) else{continue};
            let arm=self.branch(at);
            let mut domain=w.base.clone();
            let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
            let Some(node)=extra.reserve(domain.body.def_index(),at,row,"fn","result","?".into()) else{continue};
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Edge(at,normal);
            let evidence=route.iter().map(|&q|format!("{q:?} {}",self.raw.mir.steps[&loc(q)].stmt))
                .collect::<Vec<_>>().join(" → ");
            out.push(Proven{domain,node,fact,route,arm,evidence,order:(0,3,0),
                cue:arm.and_then(|(x,y)|self.cue(x,y)),context:vec![Cut::At(at),Cut::OnEdge(at,normal)],
                both:None,expansion:None,capture:None,departure:None,last_read:None,
                approach:None,contrast:None,execution:Default::default()});
        }
    }
}
