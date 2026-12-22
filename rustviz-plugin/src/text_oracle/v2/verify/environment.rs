//! One identity for a capture at the closure aggregate, its environment
//! field inside the closure, and the corresponding HIR capture. The
//! outer borrow happens at construction. A body write is a different
//! occurrence and must be presented inside the closure body.
use super::*;
use crate::row_space::RowOf;
use rustc_middle::hir::place::ProjectionKind;

fn captured_name<'tcx>(
    c: &Compiler<'_, 'tcx>, cap: &ty::CapturedPlace<'tcx>,
) -> Option<String> {
    // An upvar is a binding in its declaring body. A later shadow
    // must carry the same subscript before and after the capture.
    let root = cap.get_root_variable();
    let mut name = c.uses.captured_labels.borrow_mut().entry(root).or_insert_with(|| {
        let owner = c.tcx.hir_enclosing_body_owner(root);
        let mir = &crate::portable::get_body_with_borrowck_facts(c.tcx, owner).body;
        let column = c.binding_names.binding_name(&c.tcx, root);
        let display = crate::expr_visitor_utils::display_text(&column);
        let sites = captions::shadow::sites(c.tcx, mir, &c.binding_names, c.rows);
        match sites.values().find(|(id, _)| *id == root) {
            Some((_, site)) => site.qualified(&display),
            None => display,
        }
    }).clone();
    for (i, elem) in cap.place.projections.iter().enumerate() {
        match elem.kind {
            ProjectionKind::Deref => name.insert(0, '*'),
            ProjectionKind::Field(index, variant) => {
                let field = match cap.place.ty_before_projection(i).kind() {
                    ty::Tuple(_) => index.index().to_string(),
                    ty::Adt(adt, _) if adt.is_struct() => {
                        adt.variant(variant).fields[index].name.to_string()
                    }
                    _ => return None,
                };
                name = format!("{}.{field}", name.trim_start_matches('*'))
            }
            _ => return None,
        }
    }
    Some(name)
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Return the projection length that corresponds to the capture.
    // Reading through a by-ref field needs a further dereference.
    pub(super) fn environment(
        &self,
        p: Place<'tcx>,
    ) -> Option<(usize, String, usize, ty::UpvarCapture, ty::ClosureKind)> {
        if !self.raw.mir.closure_body || p.local.index() != 1 {
            return None;
        }
        let mut ty = self.mir.local_decls[p.local].ty;
        let mut skip = 0;
        if let ty::Ref(_, env, _) = *ty.kind() {
            if !matches!(p.projection.first(), Some(ProjectionElem::Deref)) {
                return None;
            }
            ty = env;
            skip = 1;
        }
        let ty::Closure(id, args) = *ty.kind() else {
            return None;
        };
        if id != self.mir.source.def_id() {
            return None;
        }
        let ProjectionElem::Field(slot, field) = *p.projection.get(skip)? else {
            return None;
        };
        let env = args.as_closure();
        let cap = self
            .tcx
            .closure_captures(id.expect_local())
            .get(slot.index())?;
        if self
            .tcx
            .erase_and_anonymize_regions(*env.upvar_tys().get(slot.index())?)
            != self.tcx.erase_and_anonymize_regions(field)
        {
            return None;
        }
        skip += 1;
        let mode = cap.info.capture_kind;
        if matches!(mode, ty::UpvarCapture::ByRef(_)) {
            if !field.is_ref() || !matches!(p.projection.get(skip), Some(ProjectionElem::Deref)) {
                return None;
            }
            skip += 1;
        }
        Some((
            skip,
            captured_name(self, cap)?,
            slot.index(),
            mode,
            env.kind(),
        ))
    }

    // One definition, one path to its first use, one occurrence of the
    // complete value in a source-level function argument. No ABI tuple.
    fn argument_destination(&self, at: Location, p: Place<'tcx>) -> Option<(Location, Destination)> {
        let end = self.consumer(at, p)?;
        let TerminatorKind::Call { args, func, .. } = self.term(end)? else { return None };
        if self.mir.source_info(end).span.from_expansion() { return None; }
        let i = args.iter().position(|a| matches!(a.node,Operand::Move(q) if q==p))?;
        let to @ Destination::Call { .. } = self.call_input(end,func,i)? else {return None};
        Some((end, to))
    }

    pub(super) fn passed_value(&self, at: Location, p: Place<'tcx>) -> Option<Passed> {
        let (_,Destination::Call{at,argument,callee,..})=self.argument_destination(at,p)? else {return None};
        Some(Passed{at,argument,callee})
    }

    // The capture receipt identifies an environment FIELD in this body.
    // The scratch place on the assignment is not the ultimate recipient.
    // Require the same operand in the argument list of the consuming call.
    pub(super) fn captured_inputs(&self, proofs: &mut [Proven]) {
        if !self.raw.mir.closure_body { return }
        for p in proofs {
            let Some(cap) = &p.capture else { continue };
            let MarkWitness::Point(Cut::At(read)) = p.domain.witness else { continue };
            let (source, to, moved) = match &mut p.fact {
                Fact::Move { source, to, operand: 0 } => (source, to, true),
                Fact::Copy { source, to, operand: 0 } => (source, to, false),
                _ => continue,
            };
            if !matches!(to, Destination::Unspecified) || p.route != [read]
                || p.expansion.is_some() || p.contrast.is_some() || p.both.is_some()
                || p.approach.is_some() || p.departure.is_some()
            { continue }
            let Some((tmp, Rvalue::Use(op))) = self.assignment(read) else { continue };
            let Some(place) = op.place() else { continue };
            let Some((depth, _, field, ..)) = self.environment(place) else { continue };
            if cap.field != field || depth != place.projection.len()
                || PlaceId::new(self.tcx, place) != source.id || cap.source.id != source.id
                || moved != matches!(op, Operand::Move(_))
            { continue }
            let Some((at, dest)) = self.argument_destination(read, *tmp) else { continue };
            let Destination::Call { argument, .. } = &dest else { continue };
            let Some(TerminatorKind::Call { args, func, call_source: CallSource::Normal, .. }) = self.term(at)
                else { continue };
            let Some((id, _)) = func.const_fn_def() else { continue };
            if !matches!(self.tcx.def_kind(id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn) {
                continue
            }
            let span = self.mir.source_info(read).span;
            if span.is_dummy() || span.from_expansion() || !span.source_equal(args[*argument - 1].span)
                || !self.mir.source_info(at).span.contains(span) || !self.reachable.contains(&at)
                || self.mir[at.block].is_cleanup
            { continue }
            *to = dest;
            p.route.push(at);
            p.evidence.push_str(&format!("; captured argument {at:?} {}", self.raw.mir.steps[&loc(at)].stmt));
        }
    }

    // A checked but empty closure drop belongs at the end of the
    // invocation. It says nothing about destructors run by an earlier
    // call, e.g. drop(s). Identify the move of the whole capture, not
    // just a move of one of its subfields.
    pub(super) fn empty_capture(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<Location> {
        let cap = p.capture.as_ref()?;
        let Fact::CheckedUse { place, cleanup: None, .. } = p.fact() else { return None };
        let MarkWitness::Point(Cut::At(end)) = p.domain.witness else { return None };
        let TerminatorKind::Drop { place: env, replace: false, target, .. } = self.term(end)? else {
            return None;
        };
        if !self.raw.mir.closure_body || p.arm.is_some() || !p.execution.early_exits.is_empty()
            || p.departure.is_some() || p.expansion.is_some() || p.execution.poll.is_some()
            || env.as_local()?.index() != 1 || place.id != PlaceId::new(self.tcx, *env)
            || !matches!(self.mir[*target].terminator().kind, TerminatorKind::Return)
        { return None }
        let ty::Closure(_, args) = env.ty(self.mir, self.tcx).ty.kind() else { return None };
        if args.as_closure().upvar_tys().len() != 1 || cap.field != 0 { return None }
        let mut transfers = md.moves.iter().filter_map(|m| {
            let q = md.move_paths[m.path].place;
            (q.local == env.local && self.reachable.contains(&m.source)).then_some((q, m.source))
        });
        let (field, read) = transfers.next()?;
        let (depth, _, id, ty::UpvarCapture::ByValue, _) = self.environment(field)? else { return None };
        if id != cap.field || depth != field.projection.len() || transfers.next().is_some()
            || PlaceId::new(self.tcx, field) != cap.source.id || self.run(read, end).is_none()
        { return None }
        Some(read)
    }

    // Name an owning anonymous argument at the call that receives it.
    // The inner call creating a field and the outer result have different
    // witnesses. Neither alone describes this argument.
    pub(super) fn constructed_inputs(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        for &build in &self.reachable {
            let Some((slot,Rvalue::Aggregate(k,fields)))=self.assignment(build) else{continue};
            let AggregateKind::Adt(def,tag,_,_,None)=**k else{continue};
            let adt=self.tcx.adt_def(def);
            let v=adt.variant(tag);
            let t=self.tcx.erase_and_anonymize_regions(slot.ty(self.mir,self.tcx).ty);
            if adt.is_union() || v.fields.len()!=fields.len() || self.mir[build.block].is_cleanup ||
                self.mir.source_info(build).span.from_expansion() ||
                !(t.needs_drop(self.tcx,self.mir.typing_env(self.tcx)) ||
                  v.fields.iter().any(|f|matches!(*t.kind(),ty::Adt(_,args) if crate::facts::type_parts::field_ty(self.tcx,self.mir,f,args).is_ref()))) {continue}
            let Some(passed)=self.passed_value(build,*slot) else{continue};
            let Some(at)=self.consumer(build,*slot) else{continue};
            let span=self.mir.source_info(at).span;
            if span.is_dummy() || !self.reachable.contains(&at) {continue}
            let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,
                "fn","argument",passed.callee.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            let fact=Fact::Constructed{passed,slot:PlaceId::new(self.tcx,*slot),adt:self.tcx.item_name(def).to_string(),
                tag:tag.index(),variant:v.name.to_string(),fields:fields.len(),tuple:v.ctor.is_some()};
            let evidence=format!("{build:?} {} → {at:?} {}",self.raw.mir.steps[&loc(build)].stmt,
                self.raw.mir.steps[&loc(at)].stmt);
            out.push(Proven{execution:Default::default(),node,domain,fact,evidence,order:(0,0,0),
                arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),route:vec![build,at],context:vec![Cut::At(at)],
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }

    fn captured_ref(&self, at: Location, loan: &Loan) -> Option<(BorrowUse, Location)> {
        if loan.receiver.is_some() { return None }
        self.capture_slot(at,&loan.source.id,loan.kind)
    }

    pub(super) fn capture_slot(&self, at: Location, source:&PlaceId, mode_expected:LoanKind) -> Option<(BorrowUse,Location)> {
        let (temp, Rvalue::Ref(_, _, src)) = self.assignment(at)? else {
            return None;
        };
        if *source != PlaceId::new(self.tcx, *src)
            || temp.as_local().is_none()
        {
            return None;
        }
        let aggregate = self.consumer(at, *temp)?;
        let (dest, Rvalue::Aggregate(kind, inputs)) = self.assignment(aggregate)? else {
            return None;
        };
        let AggregateKind::Closure(owner, args) = **kind else {
            return None;
        };
        let mut fields = inputs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.place() == Some(*temp));
        let (field, _) = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        let cap = self.tcx.closure_captures(owner.as_local()?).get(field)?;
        let ty::UpvarCapture::ByRef(mode) = cap.info.capture_kind else {
            return None;
        };
        if !matches!(
            (mode, mode_expected),
            (ty::BorrowKind::Immutable, LoanKind::Shared)
                | (ty::BorrowKind::Mutable, LoanKind::Mutable)
                | (ty::BorrowKind::UniqueImmutable, LoanKind::Unique)
        ) {
            return None;
        }
        let env = args.as_closure();
        if self
            .tcx
            .erase_and_anonymize_regions(*env.upvar_tys().get(field)?)
            != self
                .tcx
                .erase_and_anonymize_regions(temp.ty(self.mir, self.tcx).ty)
        {
            return None;
        }
        let closure = self.named(*dest);
        let kind = format!("{:?}", env.kind());
        Some((
            BorrowUse::Environment {
                owner: owner.index.as_u32(),
                aggregate,
                field,
                kind,
                passed: self.passed_value(aggregate,*dest),
                closure,
            },
            aggregate,
        ))
    }

    pub(super) fn describe_captures(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let Fact::Borrow {
                loan,
                usage,
                formatting: None,
                to: None,
            } = &mut p.fact
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            if usage.is_some()
                || loan.receiver.is_some()
                || !self.assignment(at).is_some_and(|(q, _)| {
                    matches!(
                        q.as_local().and_then(|l| self.capture_inputs.get(&l)),
                        Some(_)
                    )
                })
            {
                continue;
            }
            if let Some((how, aggregate)) = self.captured_ref(at, loan) {
                p.evidence.push_str(&format!(
                    "; capture {aggregate:?} {}",
                    self.raw.mir.steps[&loc(aggregate)].stmt
                ));
                *usage = Some(how);
            }
        }
    }
    // A by-value invocation may destroy the closure argument. The
    // hidden ABI parameter is not a source name, but its owned fields
    // are captures. Replay the drop of each field with destructor glue.
    pub(super) fn capture_drops(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        if !self.raw.mir.closure_body{return}
        let env=Local::from_usize(1);
        let ty::Closure(id,args)=*self.mir.local_decls[env].ty.kind() else{return};
        if id!=self.mir.source.def_id(){return}
        let owner=self.tcx.local_parent(id.expect_local());
        let upper=&crate::portable::get_body_with_borrowck_facts(self.tcx,owner).body;
        let mut replay=None;
        let mut departures=Vec::new();
        for (bb,data) in self.mir.basic_blocks.iter_enumerated(){
            let at=self.mir.terminator_loc(bb);
            let TerminatorKind::Drop{place,replace:false,..}=data.terminator().kind else{continue};
            if place.as_local()!=Some(env){continue}
            if data.is_cleanup{
                for &call in &self.reachable{
                    if let Some((_,route))=self.explicit_unwind(call,at){
                        departures.push((at,place,Some(call),route));
                    }
                }
            }else if self.reachable.contains(&at){
                departures.push((at,place,None,vec![at]));
            }
        }
        for (at,place,exit,route) in departures{
            let shown=exit.unwrap_or(at);
            let span=self.mir.source_info(shown).span.source_callsite();
            if span.is_dummy(){continue}
            let Some(rt)=replay.get_or_insert_with(||runtime::Replay::new(self)).as_ref() else{return};
            for (field,ty) in args.as_closure().upvar_tys().iter().enumerate(){
                if !ty.needs_drop(self.tcx,self.mir.typing_env(self.tcx)){continue}
                let q=place.project_deeper(&[ProjectionElem::Field(rustc_abi::FieldIdx::from_usize(field),ty)],self.tcx);
                let Some((_,name,_,ty::UpvarCapture::ByValue,_))=self.environment(q) else{continue};
                let Some(capture)=upper.local_decls.indices().find_map(|col|self.capture_column(owner,col,q,field)) else{continue};
                let target=PlaceId::new(self.tcx,q);
                if out.iter().any(|p|p.delivery()==Some(at) && matches!(p.fact(),Fact::Drop{place,exit:e,..}
                    if place.id==target && *e==exit.map(|x|(x.block.as_u32(),x.statement_index as u32)))){continue}
                let Some((fact,evidence))=rt.drop_at(self,at,&target,false,exit).or_else(||{
                    if exit.is_some() || args.as_closure().upvar_tys().len()!=1{return None}
                    rt.checked_use(self,at,&PlaceId::local(env),false)
                }) else{continue};
                let Some(node)=extra.reserve(w.base.body.def_index(),at,self.tcx.row_of(span).0,
                    "dot","capture_drop",name) else{continue};
                let mut domain=w.base.clone();
                domain.mark=MarkRef::Operand(at);
                domain.witness=MarkWitness::Point(Cut::At(at));
                let arm=self.branch(shown);
                out.push(Proven{execution:Default::default(),node,domain,fact,evidence,order:(4,1,field),
                    arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),route:route.clone(),context:vec![Cut::At(at)],
                    both:None,expansion:None,capture:Some(capture),departure:None,last_read:None,approach:None,contrast:None});
            }
        }
    }
    pub(super) fn capture_writes(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        if !self.raw.mir.closure_body {
            return;
        }
        for &at in &self.reachable {
            let Some((q, _)) = self.assignment(at) else {
                continue;
            };
            let Some((n, name, field, mode, kind)) = self.environment(*q) else {
                continue;
            };
            let exact=q.projection.len()==n && kind==ty::ClosureKind::FnMut &&
                matches!(mode, ty::UpvarCapture::ByRef(ty::BorrowKind::Mutable));
            if !exact {
                if !matches!(kind,ty::ClosureKind::FnMut|ty::ClosureKind::FnOnce) ||
                    !q.projection.iter().any(|e|matches!(e,ProjectionElem::Deref)) ||
                    q.iter_projections().skip(n).any(|(base,e)|match e{
                        ProjectionElem::Field(..)=>false,
                        ProjectionElem::Deref=>!matches!(base.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if m.is_mut()),
                        _=>true,
                    }){continue}
            }
            let Some(dest) = self.named(*q) else { continue };
            if out.iter().any(|p| {
                matches!(&p.fact,Fact::WriteThrough{dest:d,..}|Fact::Store{dest:d,..}
                if d.id==dest.id && p.delivery()==Some(at))
            }) {
                continue;
            }
            let span = self.mir.source_info(at).span;
            if span.is_dummy() || span.from_expansion() {
                continue;
            }
            let Some(node) = extra.reserve(
                w.base.body.def_index(),
                at,
                self.written_row(at),
                "dot",
                "capture_write",
                name.clone(),
            ) else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let arm = self.branch(at);
            let evidence = format!(
                "{at:?} {}; {kind:?} field {field} {mode:?}",
                self.raw.mir.steps[&loc(at)].stmt
            );
            let fact = Fact::WriteThrough {
                dest,
                closure: exact.then_some((field, name)),
            };
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                fact,
                evidence,
                order: (0, 2, 0),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route: vec![at],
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
