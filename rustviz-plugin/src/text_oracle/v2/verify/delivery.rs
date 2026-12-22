//! Transport is directional. Start at an actual MIR operand, recover
//! its origin by tracing definitions backwards, then follow the value
//! to the operand or component that receives it. Both walks must meet
//! at the same place and occurrence. Candidate labels never enter here.
use super::*;
use crate::row_space::RowOf;

impl<'tcx> Compiler<'_, 'tcx> {
    // These macros call a real method on the writer. It can be
    // user-defined and can even take its receiver by value. Infer
    // nothing about its effects or success from the spelling.
    pub(super) fn writer(&self, at: Location) -> Option<&'static str> {
        let TerminatorKind::Call { args, func, .. } = self.term(at)? else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        if args.len() != 2 || !self.tcx.opt_associated_item(id)?.is_method() {
            return None;
        }
        let span = self.mir.source_info(at).span;
        let first = span.macro_backtrace().find_map(|e| e.macro_def_id)?;
        if self
            .tcx
            .is_diagnostic_item(rustc_span::sym::write_macro, first)
        {
            Some("write!")
        } else if self
            .tcx
            .is_diagnostic_item(rustc_span::Symbol::intern("writeln_macro"), first)
        {
            Some("writeln!")
        } else {
            None
        }
    }

    pub(super) fn item_call(&self, at: Location, func: &Operand<'tcx>) -> Option<String> {
        let ty = func.ty(self.mir, self.tcx);
        if !matches!(ty.kind(), ty::FnDef(..) | ty::FnPtr(..)) {
            return None;
        }
        let input = func.place()?;
        let name = if let Some(n) = self.named(input) {
            n
        } else {
            let def = self.prior(input, at)?;
            let (slot, Rvalue::Use(arg)) = self.assignment(def)? else {
                return None;
            };
            if *slot != input
                || self
                    .tcx
                    .erase_and_anonymize_regions(arg.ty(self.mir, self.tcx))
                    != self.tcx.erase_and_anonymize_regions(ty)
            {
                return None;
            }
            self.named(arg.place()?)?
        };
        Some(name.name)
    }

    pub(super) fn from_call(&self, at: Location) -> Option<(ItemOrigin, Place<'tcx>)> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(next),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let normal = next.start_location();
        if !self.real_edge(at, normal) {
            return None;
        }
        let callee = if func.const_fn_def().is_some_and(|(id, _)| {
            self.tcx
                .is_lang_item(id, rustc_hir::LangItem::ResidualIntoTryType)
        }) {
            "the try block".into()
        } else if let Some(writer) = self.writer(at) {
            writer.into()
        } else if self.mir.source_info(at).span.from_expansion() {
            match self.store_origin(at) {
                Some(StoreOrigin::Vector { .. }) => "vec!".into(),
                Some(StoreOrigin::Formatted { .. }) => "format!".into(),
                _ if self
                    .mir
                    .source_info(at)
                    .span
                    .ctxt()
                    .outer_expn()
                    .expn_data()
                    .macro_def_id
                    .is_some_and(|id| id.is_local()) =>
                {
                    let id = self
                        .mir
                        .source_info(at)
                        .span
                        .ctxt()
                        .outer_expn()
                        .expn_data()
                        .macro_def_id?;
                    format!("a call in {}!", self.tcx.opt_item_name(id)?)
                }
                _ => return None,
            }
        } else {
            self.callee(at, func).or_else(|| self.item_call(at, func))?
        };
        let slot = PlaceId::new(self.tcx, *destination);
        Some((
            ItemOrigin::Call {
                producer: at,
                normal,
                slot,
                callee,
            },
            *destination,
        ))
    }

    // The temporary at a borrow is its own place. Even if a call
    // provided it, do not give it a local's name or imply the result
    // already reached the binding for the reference.
    pub(super) fn temporary_subject(&self, at: Location, p: Place<'tcx>) -> Option<Named> {
        if p.projection.first() == Some(&ProjectionElem::Deref) {
            let base = Place::from(p.local);
            let def = self.relay_def(base, at)?;
            if base.ty(self.mir, self.tcx).ty.is_box() {
                let (ItemOrigin::Call { callee, .. }, slot) = self.from_call(def)? else {
                    return None;
                };
                if slot != base {
                    return None;
                }
                return self.name_projection(p, 1, format!("the boxed value returned by {callee}"));
            }
            if !base.ty(self.mir, self.tcx).ty.is_ref() {
                return None;
            }
            let label = if let Some((_, Rvalue::Use(op))) = self.assignment(def) {
                let source = self.named(op.place()?)?;
                match self.passing(op)? {
                    Pass::Move => {
                        format!("the value behind the reference moved from {}", source.name)
                    }
                    Pass::Copy | Pass::ByValue => {
                        format!("the value behind {}", source.name)
                    }
                }
            } else {
                let (ItemOrigin::Call { callee, .. }, slot) = self.from_call(def)? else {
                    return None;
                };
                if slot != base {
                    return None;
                }
                format!("the target of {callee}’s result")
            };
            return self.name_projection(p, 1, label);
        }
        let def = self.prior(p, at)?;
        let (ItemOrigin::Call { callee, .. }, slot) = self.from_call(def)? else {
            return None;
        };
        if slot.as_local() != Some(p.local) {
            return None;
        }
        self.name_projection(p, 0, format!("{callee}’s result"))
    }

    // No integer conversions, opaque casts or arithmetic are
    // identities. A reborrow is a new reference, not a move of the old
    // one. It must project through a proven reference to the same place.
    fn referent(
        &self,
        at: Location,
        defs: &mut Vec<Location>,
        selection: Option<&[Location]>,
    ) -> Option<ItemOrigin> {
        let mut issue = at;
        let mut requested = None;
        for _ in 0..32 {
            let (slot, Rvalue::Ref(r, k, p)) = self.assignment(issue)? else {
                return None;
            };
            let kind = match k {
                BorrowKind::Shared => LoanKind::Shared,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                } => LoanKind::Mutable,
                // A two-phase reborrow is a mutable reference at the
                // activating operand. Never state this at reservation.
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                } if issue == at
                    && (!defs.is_empty()
                        || self.activation_in_product(issue, *slot)
                        || self
                            .first_after(issue, *slot)
                            .and_then(|x| self.writer(x))
                            .is_some()) =>
                {
                    let index = *self.issues.get(&at)?;
                    let (_, loan) = self.bwf.borrow_set.location_map().get_index(index)?;
                    let TwoPhaseActivation::ActivatedAt(input) = loan.activation_location() else {
                        return None;
                    };
                    if self.first_after(issue, *slot) != Some(input) {
                        return None;
                    }
                    LoanKind::Mutable
                }
                _ => return None,
            };
            if requested == Some(LoanKind::Mutable) && kind != LoanKind::Mutable {
                return None;
            }
            let ty::ReVar(vid) = r.kind() else {
                return None;
            };
            let k = self.issues.get(&issue).copied();
            if let Some(i) = k {
                let (&a, bd) = self.bwf.borrow_set.location_map().get_index(i)?;
                if a != issue
                    || bd.region() != vid
                    || bd.borrowed_place() != *p
                    || !self.raw.issued.contains(&(i as u32, loc(a)))
                {
                    return None;
                }
            } else if kind != LoanKind::Shared {
                return None;
            }
            if let Some(source) = self.direct_place(*p) {
                return Some(ItemOrigin::Borrow {
                    producer: None,
                    source,
                    kind: requested.unwrap_or(kind),
                    issue: at,
                });
            }
            // Auto-deref through a fresh shared view of a
            // reference (e.g. &&T coerced to &T). Both Derefs are
            // built in; the first cancels the exact defining Ref.
            if p.projection[..] == [ProjectionElem::Deref, ProjectionElem::Deref]
                && self
                    .relay_def(Place::from(p.local), issue)
                    .is_some_and(|x| matches!(self.assignment(x), Some((_, Rvalue::Ref(..)))))
            {
                let base = Place::from(p.local);
                let parent = self.relay_def(base, issue)?;
                let (out, Rvalue::Ref(r, k, q)) = self.assignment(parent)? else {
                    return None;
                };
                if !matches!(
                    (k, kind),
                    (BorrowKind::Shared, LoanKind::Shared)
                        | (
                            BorrowKind::Mut {
                                kind: MutBorrowKind::Default
                            },
                            LoanKind::Mutable
                        )
                ) {
                    return None;
                }
                let ty::ReVar(v) = r.kind() else { return None };
                if out != &base
                    || defs.contains(&parent)
                    || !(q.ty(self.mir, self.tcx).ty.is_ref()
                        || q.ty(self.mir, self.tcx).ty.is_box())
                    || !self.live_since(
                        parent,
                        self.issues.get(&parent).copied(),
                        v.as_u32(),
                        issue,
                    )
                {
                    return None;
                }
                let source = self.named(self.tcx.mk_place_deref(*q))?;
                defs.push(parent);
                return Some(ItemOrigin::Borrow {
                    producer: None,
                    source,
                    kind: requested.unwrap_or(kind),
                    issue: at,
                });
            }
            if p.as_local().is_some()
                && p.ty(self.mir, self.tcx).ty.is_ref()
                && !self.names.contains_key(&p.local)
            {
                // An address of the anonymous reference itself.
                // Observe the exact adjacent initializer, not the
                // current contents of a previously exposed slot.
                let prev = Location {
                    block: issue.block,
                    statement_index: issue.statement_index.checked_sub(1)?,
                };
                if let Some((dst, Rvalue::Ref(r, BorrowKind::Shared, q))) = self.assignment(prev) {
                    if *dst == *p
                        && matches!(r.kind(), ty::ReVar(_))
                        && self.definitions.get(&p.local)?.as_slice() == [prev]
                    {
                        let referent = self.named(*q)?;
                        let source = self.name_projection(
                            *p,
                            0,
                            format!(immutable!("an ", " reference to {}"), referent.name),
                        )?;
                        return Some(ItemOrigin::Borrow {
                            producer: None,
                            source,
                            kind: requested.unwrap_or(kind),
                            issue: at,
                        });
                    }
                }
            }
            if p.projection[..] == [ProjectionElem::Deref] && defs.len() < 30 {
                let base = Place::from(p.local);
                if let Some(parent) = self.relay_def(base, issue) {
                    if matches!(self.assignment(parent), Some((_, Rvalue::Use(_))))
                        && !defs.contains(&parent)
                    {
                        let mut trial = defs.clone();
                        let traced = self.trace_item(None, base, Pass::ByValue, issue, &mut trial);
                        if let Some(ItemOrigin::Borrow {
                            source,
                            kind: LoanKind::Shared,
                            producer,
                            ..
                        }) = &traced
                        {
                            if kind != LoanKind::Shared {
                                return None;
                            }
                            *defs = trial;
                            return Some(ItemOrigin::Borrow {
                                producer: producer.clone(),
                                source: source.clone(),
                                kind,
                                issue: at,
                            });
                        }
                        if let Some(ItemOrigin::Binding { place, mode }) = traced {
                            let phrase = match mode {
                                Pass::Move => {
                                    format!("the target of the reference moved from {}", place.name)
                                }
                                Pass::Copy => format!(
                                    "what the copy of {} points to",
                                    place.name
                                ),
                                _ => format!("the target of the reference from {}", place.name),
                            };
                            let source = self.name_projection(*p, 1, phrase)?;
                            *defs = trial;
                            return Some(ItemOrigin::Borrow {
                                producer: None,
                                source,
                                kind: requested.unwrap_or(kind),
                                issue: at,
                            });
                        }
                    }
                }
            }
            if let Some(source) = self.temporary_subject(issue, *p) {
                let parent = self.relay_def(Place::from(p.local), issue)?;
                let producer = if self.term(parent).is_some() {
                    defs.push(parent);
                    Some(format!("{parent:?}"))
                } else {
                    None
                };
                return Some(ItemOrigin::Borrow {
                    producer,
                    source,
                    kind: requested.unwrap_or(kind),
                    issue: at,
                });
            }
            if p.projection[..] != [ProjectionElem::Deref]
                || self.exposed.contains(&p.local)
                || self.mir.local_decls[p.local].is_user_variable()
                || self.raw.mir.names.contains_key(&p.local.as_u32())
            {
                return None;
            }
            let parent = match self.definitions.get(&p.local)?.as_slice() {
                &[parent] if self.relay_def(Place::from(p.local), issue) == Some(parent) => parent,
                parents => {
                    let selected = *selection?.get(defs.len())?;
                    if !parents.contains(&selected) || self.branch(selected).is_none() {
                        return None;
                    }
                    self.along_arm(selected, Place::from(p.local), issue)?;
                    selected
                }
            };
            if defs.contains(&parent) || self.assignment(parent)?.0.as_local() != Some(p.local) {
                return None;
            }
            if kind == LoanKind::Shared {
                match &self.assignment(parent)?.1 {
                    Rvalue::Use(o @ Operand::Copy(q))
                        if self.passing(o)? == Pass::Copy
                            && q.ty(self.mir, self.tcx).ty.is_ref() =>
                    {
                        let source = self.named(self.tcx.mk_place_deref(*q))?;
                        defs.push(parent);
                        return Some(ItemOrigin::Borrow {
                            producer: None,
                            source,
                            kind,
                            issue: at,
                        });
                    }
                    Rvalue::Cast(
                        CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                        op,
                        ty,
                    ) if matches!(ty.kind(),ty::Ref(_,t,m) if !m.is_mut() && matches!(t.kind(),ty::Dynamic(..)))
                        && matches!(op.ty(self.mir,self.tcx).kind(),ty::Ref(_,_,m) if !m.is_mut()) =>
                    {
                        defs.push(parent);
                        let input = op.place()?;
                        let borrow = self.prior(input, parent)?;
                        if !matches!(self.assignment(borrow),Some((dst,Rvalue::Ref(_,BorrowKind::Shared,_))) if *dst==input)
                            || defs.contains(&borrow)
                        {
                            return None;
                        }
                        defs.push(borrow);
                        issue = borrow;
                        requested.get_or_insert(kind);
                        continue;
                    }
                    _ => (),
                }
            }
            requested.get_or_insert(kind);
            issue = parent;
            defs.push(issue);
        }
        None
    }

    // Describe just the physical read/write in unsafe MIR. No
    // assertion about aliasing, a union's active field or permissions.
    pub(super) fn direct_place(&self, p: Place<'tcx>) -> Option<Named> {
        if let Some(place) = self.named(p) {
            return Some(place);
        }
        let base = self.named(Place::from(p.local))?;
        let ty = self.mir.local_decls[p.local].ty;
        let name = match &p.projection[..] {
            [ProjectionElem::Deref] if ty.is_raw_ptr() => format!("*{}", base.name),
            [ProjectionElem::Field(i, _), ProjectionElem::Index(_)]
                if ty.ty_adt_def()?.is_union() =>
            {
                let field = ty.ty_adt_def()?.non_enum_variant().fields.get(*i)?.name;
                return self.name_projection(p, 1, format!("field {field} of union {}", base.name));
            }
            [ProjectionElem::Field(i, _)] if ty.ty_adt_def()?.is_union() => {
                let field = ty.ty_adt_def()?.non_enum_variant().fields.get(*i)?.name;
                format!("field {field} of union {}", base.name)
            }
            _ => return None,
        };
        self.name_projection(p, p.projection.len(), name)
    }

    fn from_operand(
        &self,
        selection: Option<&[Location]>,
        op: &Operand<'tcx>,
        at: Location,
        defs: &mut Vec<Location>,
    ) -> Option<ItemOrigin> {
        if matches!(op, Operand::Constant(_)) && self.primitive_constant(op) {
            return Some(ItemOrigin::Constant);
        }
        let p = op.place()?;
        self.trace_item(selection, p, self.passing(op)?, at, defs)
    }
    fn trace_item(
        &self,
        selection: Option<&[Location]>,
        mut p: Place<'tcx>,
        mut mode: Pass,
        at: Location,
        defs: &mut Vec<Location>,
    ) -> Option<ItemOrigin> {
        let mut cursor = at;
        for _ in 0..32 {
            if let Some((source,pass,read))=self.ready_binding(p,cursor){
                if defs.contains(&read){return None}
                defs.push(read);
                p=source;
                mode=pass;
                cursor=read;
            }
            if let Some(place) = self
                .direct_place(p)
                .filter(|_| !self.question_slots.contains(&p.local))
            {
                return Some(ItemOrigin::Binding { place, mode });
            }
            if p.is_indirect() && matches!(p.projection.first(), Some(ProjectionElem::Downcast(..)))
            {
                if let Some((origin, via)) = self.desugared_item(p, cursor) {
                    if via.iter().any(|x| defs.contains(x)) {
                        return None;
                    }
                    defs.extend(via);
                    return Some(origin);
                }
            }
            if p.is_indirect() {
                // A borrow or copy through the result pointer reads
                // the pointee at this occurrence. Prove only where
                // the pointer came from, never pointee identity over time.
                let end = p
                    .projection
                    .iter()
                    .position(|e| matches!(e, ProjectionElem::Deref))?;
                let pointer = Place {
                    local: p.local,
                    projection: self.tcx.mk_place_elems(&p.projection[..end]),
                };
                let ty = pointer.ty(self.mir, self.tcx).ty;
                if !ty.is_ref() && !ty.is_box() {
                    return None;
                }
                let producer=self.prior(pointer,cursor).or_else(||{
                    // A guard reads the reference introduced by
                    // the pattern. It is a user binding but its slot
                    // has exactly one assignment on this trace.
                    let &[def]=self.definitions.get(&p.local)?.as_slice() else{return None};
                    if !matches!(self.assignment(def),Some((dst,Rvalue::Ref(_,BorrowKind::Shared,_))) if *dst==pointer)
                        || pointer.as_local()!=Some(p.local) || self.run(def,cursor).is_none(){return None}
                    self.assertion_binding(p.local,def,cursor)?;
                    Some(def)
                })?;
                if end == 0
                    && p.projection.len() == 1
                    && mode == Pass::Copy
                    && !defs.contains(&producer)
                {
                    if let Some((out, Rvalue::Ref(r, BorrowKind::Shared, q))) =
                        self.assignment(producer)
                    {
                        let ty::ReVar(v) = r.kind() else { return None };
                        if *out != pointer
                            || !self.live_since(
                                producer,
                                self.issues.get(&producer).copied(),
                                v.as_u32(),
                                cursor,
                            )
                        {
                            return None;
                        }
                        let place = self.named(*q)?;
                        defs.push(producer);
                        return Some(ItemOrigin::Binding { place, mode });
                    }
                }
                // A whole Box in an unaliased staging slot carries every
                // field of its pointee. The Box can itself be a field
                // of a moved value. For deeper projections within the
                // Box require a direct move and structural projections.
                if ty.is_box() && mode == Pass::ByValue &&
                    (end+1==p.projection.len() || end==0 &&
                     p.projection[1..].iter().all(|s| matches!(s,ProjectionElem::Field(..)))) {
                    if let Some((dest, Rvalue::Use(o @ Operand::Move(owner)))) =
                        self.assignment(producer)
                    {
                        if dest.as_local() != Some(p.local)
                            || self.passing(o)? != Pass::Move
                            || self
                                .tcx
                                .erase_and_anonymize_regions(dest.ty(self.mir, self.tcx).ty)
                                != self
                                    .tcx
                                    .erase_and_anonymize_regions(owner.ty(self.mir, self.tcx).ty)
                        {
                            return None;
                        }
                        let place = self.named(owner.project_deeper(p.projection, self.tcx))?;
                        defs.push(producer);
                        return Some(ItemOrigin::Binding { place, mode });
                    }
                }
                let (ItemOrigin::Call { normal, callee, .. }, out) = self.from_call(producer)?
                else {
                    return None;
                };
                if out.as_local() != Some(p.local) {
                    return None;
                }
                let part = self.name_projection(p, 0, format!("the result of {callee}"))?;
                defs.push(producer);
                return Some(ItemOrigin::Projection {
                    part,
                    producer,
                    normal,
                });
            }
            if let Some((origin, via)) = self.desugared_item(p, cursor) {
                if via.iter().any(|x| defs.contains(x)) {
                    return None;
                }
                defs.extend(via);
                return Some(origin);
            }
            let def = if let Some(d) = self.relay_def(p, cursor) {
                d
            } else {
                let chosen = *selection?.get(defs.len())?;
                if self.branch(chosen).is_none()
                    || self
                        .along_arm(chosen, p, cursor)
                        .or_else(|| self.crosses_choice(chosen, p, cursor))
                        .is_none()
                {
                    return None;
                }
                chosen
            };
            if defs.contains(&def) {
                return None;
            }
            defs.push(def);
            cursor = def;
            if self.term(def).is_some() {
                let (origin, dest) = self.from_call(def)?;
                if dest == p {
                    return Some(origin);
                }
                let ItemOrigin::Call {
                    callee,
                    producer,
                    normal,
                    ..
                } = origin
                else {
                    return None;
                };
                if dest.as_local() != Some(p.local) {
                    return None;
                }
                let part = self.name_projection(p, 0, format!("the result of {callee}"))?;
                return Some(ItemOrigin::Projection {
                    part,
                    producer,
                    normal,
                });
            }
            let (dest, rv) = self.assignment(def)?;
            if *dest == p && matches!(rv,Rvalue::Use(op) if self.primitive_constant(op)) {
                return Some(ItemOrigin::Constant);
            }
            if *dest == p && matches!(rv, Rvalue::Ref(..)) {
                return self.referent(def, defs, selection);
            }
            if let Rvalue::Cast(
                CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                op,
                t,
            ) = rv
            {
                // The contained allocation passes through a built-in
                // Box unsizing. No general cast preserves provenance.
                if *dest != p
                    || !t.is_box()
                    || !op.ty(self.mir, self.tcx).is_box()
                    || !matches!(t.boxed_ty()?.kind(), ty::Dynamic(..))
                    || self.passing(op)? != Pass::Move
                {
                    return None;
                }
                p = op.place()?;
                mode = Pass::Move;
            } else {
                (p, mode) = self.unpack(p, def)?;
            }
        }
        None
    }
    // The lowered Ready arm introduces a debug binding even though
    // it is not a user local. Require fresh storage, the exact projection
    // of Poll::Ready, and a use in the very next MIR operation.
    fn ready_binding(&self,p:Place<'tcx>,at:Location)->Option<(Place<'tcx>,Pass,Location)>{
        if self.mir.coroutine.is_none() || at.statement_index<2{return None}
        let l=p.as_local()?;
        let read=Location{block:at.block,statement_index:at.statement_index-1};
        if !matches!(self.mir.basic_blocks[at.block].statements[read.statement_index-1].kind,StatementKind::StorageLive(slot) if slot==l)
            || self.definitions.get(&l)?.as_slice()!=[read] || self.names.contains_key(&l)
            || self.mir.source_info(read).span.desugaring_kind()!=Some(rustc_span::DesugaringKind::Await){return None}
        let (dest,Rvalue::Use(op))=self.assignment(read)? else{return None};
        if *dest!=p{return None}
        let source=op.place()?;
        self.poll_output(read,source)?;
        Some((source,self.passing(op)?,read))
    }
    // A Ready payload has no source spelling of its own. Tie it to
    // this poll, the discriminant of this result, and its Ready edge.
    // Pending may loop back, so use the latest definition on *all*
    // predecessors, not reachability from a poll somewhere in the loop.
    fn poll_output(&self,at:Location,p:Place<'tcx>)->Option<(Named,Location)>{
        use rustc_hir::LangItem;
        let [ProjectionElem::Downcast(_,variant),ProjectionElem::Field(f,_)]=&p.projection[..] else{return None};
        let ty::Adt(adt,_)=self.mir.local_decls[p.local].ty.kind() else{return None};
        if f.index()!=0 || !self.tcx.is_lang_item(adt.variant(*variant).def_id,LangItem::PollReady){return None}
        let &[poll]=self.definitions.get(&p.local)?.as_slice() else{return None};
        let TerminatorKind::Call{func,destination,target:Some(normal),..}=self.term(poll)? else{return None};
        if destination.as_local()!=Some(p.local) || !self.tcx.is_lang_item(func.const_fn_def()?.0,LangItem::FuturePoll)
            || self.mir.source_info(poll).span.desugaring_kind()!=Some(rustc_span::DesugaringKind::Await){return None}
        let (switch,edge)=self.branch(at)?;
        let TerminatorKind::SwitchInt{discr,targets}=self.term(switch)? else{return None};
        let tag=discr.place()?.as_local()?;
        let &[test]=self.definitions.get(&tag)?.as_slice() else{return None};
        self.straight(normal.start_location(),test)?;
        self.straight(test,switch)?;
        self.run(edge,at)?;
        let (dst,Rvalue::Discriminant(q))=self.assignment(test)? else{return None};
        if dst.as_local()!=Some(tag) || q!=destination || targets.target_for_value(adt.discriminant_for_variant(self.tcx,*variant).val)!=edge.block
            || adt.variants().indices().any(|v|v!=*variant && targets.target_for_value(adt.discriminant_for_variant(self.tcx,v).val)==edge.block){return None}
        Some((Named{id:PlaceId::new(self.tcx,p),components:vec![],name:"the output of .await".into(),ty:self.category(p.ty(self.mir,self.tcx).ty)},poll))
    }

    // The source-level value is the successful payload, never
    // the compiler-generated ControlFlow or Option that contains it.
    // Match the discriminator and the exact projection selected by
    // the operand, including destructuring within an iterator item.
    pub(super) fn desugared_item(
        &self,
        p: Place<'tcx>,
        at: Location,
    ) -> Option<(ItemOrigin, Vec<Location>)> {
        let mut via = vec![];
        let (part, producer) = if self.question_slots.contains(&p.local) {
            let root = Place::from(p.local);
            let slot = self.named(root)?;
            let Supply::Payload {
                call,
                question: true,
                selected,
                ..
            } = self.projected_input(root, at, &slot, &mut via)?
            else {
                return None;
            };
            let mut part = self.name_projection(p, 0, slot.name)?;
            if p == root {
                part.id = selected
            }
            (part, call)
        } else {
            if !matches!(p.projection.first(), Some(ProjectionElem::Downcast(..)))
                || p.projection.len() < 2
            {
                return None;
            }
            let outer = Place {
                local: p.local,
                projection: self.tcx.mk_place_elems(&p.projection[..2]),
            };
            let (item,call)=self.item(at,outer).map(|(_,q,op)|(q,op))
                .or_else(||self.poll_output(at,outer))?;
            if p.is_indirect() {
                // A deref of a yielded reference reads its target
                // *now*. Establish the provenance of the pointer and
                // the typed projection without extending any snapshot.
                if p.projection.get(2) != Some(&ProjectionElem::Deref)
                    || !outer.ty(self.mir, self.tcx).ty.is_ref()
                    || self.prior_value(outer, at, true) != Some(call)
                {
                    return None;
                }
            } else if self.prior(p, at) != Some(call) {
                return None;
            }
            via.push(call);
            (self.name_projection(p, 2, item.name)?, call)
        };
        let TerminatorKind::Call {
            target: Some(target),
            ..
        } = self.term(producer)?
        else {
            return None;
        };
        let normal = target.start_location();
        if !self.real_edge(producer, normal) {
            return None;
        }
        Some((
            ItemOrigin::Projection {
                part,
                producer,
                normal,
            },
            via,
        ))
    }

    pub(super) fn parameter_target(&self, call: Location, slot: usize) -> Option<Recipient> {
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        args.get(slot)?;
        if let Some(kind) = self.invocation_kind(call, func) {
            let callee = match (kind, slot) {
                (InvocationKind::Closure, 0) => "this closure",
                (_, 0) => "this callable",
                (InvocationKind::Closure, 1) => "the closure's arguments",
                (_, 1) => "the invocation arguments",
                _ => return None,
            };
            if slot == 1 && !matches!(args[slot].node.ty(self.mir, self.tcx).kind(), ty::Tuple(..))
            {
                return None;
            }
            return Some(Recipient::Argument {
                slot,
                callee: callee.into(),
            });
        }
        let span = self.mir.source_info(call).span;
        let callee = if span.from_expansion() {
            let (id, _) = func.const_fn_def()?;
            if self.tcx.is_lang_item(id,rustc_hir::LangItem::IntoFutureIntoFuture) &&
                slot==0 && args.len()==1 && self.mir.source_info(call).span.desugaring_kind()==Some(rustc_span::DesugaringKind::Await){
                ".await".into()
            }else if let (Some(writer), 0) = (self.writer(call), slot) {
                writer.into()
            } else if self.tcx.is_lang_item(id, rustc_hir::LangItem::PanicDisplay)
                && slot == 0
                && args.len() == 1
                && span
                    .macro_backtrace()
                    .filter_map(|e| e.macro_def_id)
                    .any(|m| {
                        [
                            "std_panic_macro",
                            "core_panic_macro",
                            "core_panic_2021_macro",
                        ]
                        .iter()
                        .any(|s| {
                            self.tcx
                                .is_diagnostic_item(rustc_span::Symbol::intern(s), m)
                        })
                    })
            {
                "the panic! message".into()
            } else if self
                .tcx
                .is_diagnostic_item(rustc_span::Symbol::intern("vec_from_elem"), id)
                && matches!(self.store_origin(call), Some(StoreOrigin::Vector { .. }))
                && args.len() == 2
            {
                "the vec! repetition".into()
            } else if self
                .tcx
                .is_lang_item(id, rustc_hir::LangItem::TryTraitBranch)
            {
                "the ? operator".to_string()
            } else if self
                .tcx
                .is_lang_item(id, rustc_hir::LangItem::IntoIterIntoIter)
            {
                "into_iter".to_string()
            } else {
                return None;
            }
        } else {
            self.callee(call, func)?
        };
        Some(Recipient::Argument { slot, callee })
    }

    // Work backwards when a product is dismantled between the
    // source and destination cuts. The value may be packed before a
    // switch. State the installation only if the recipient is reached.
    fn extracted(
        &self,
        goal: &Demand,
        initial: Place<'tcx>,
        path: &[Component],
        route: &mut Vec<Location>,
    ) -> Option<Recipient> {
        if goal.argument.is_some() || goal.read == goal.at {
            return None;
        }
        let (dest, Rvalue::Use(op)) = self.assignment(goal.at)? else {
            return None;
        };
        self.passing(op)?;
        let mut place = op.place()?;
        let mut sought = PlaceId::new(self.tcx, initial);
        for c in path {
            c.project(&mut sought, &mut String::new())
        }
        let mut steps = vec![goal.at];
        let mut cursor = goal.at;
        for _ in 0..32 {
            let hit = PlaceId::new(self.tcx, place) == sought;
            let at = if hit && path.is_empty() && self.first_after(goal.read, place) == Some(cursor)
            {
                goal.read
            } else if let Some(def) = self.relay_def(place, cursor) {
                def
            } else {
                // A shared scratch place can have one definition
                // per predecessor. Prove which one is downstream of
                // this exact input before following the extraction.
                let mut possible =
                    self.definitions
                        .get(&place.local)?
                        .iter()
                        .copied()
                        .filter(|&def| {
                            self.run(goal.read, def).is_some()
                                && self.branch(def).is_some()
                                && self.along_arm(def, place, cursor).is_some()
                        });
                let def = possible.next()?;
                if possible.next().is_some() {
                    return None;
                }
                def
            };
            if steps.contains(&at) {
                return None;
            }
            if at == goal.read
                && place == initial
                && !path.is_empty()
                && !goal.receipt
                && !goal.source_side
            {
                // A selected outer product was opened, but the
                // inner product still reaches the final slot intact.
                // Destructuring assignment lowers to pack, extract,
                // stage, drop old value and install. A selected route
                // requires its own selector. Otherwise replay *every*
                // projection backwards from the final use and require a
                // unique definition at every step, including after drops.
                if goal.selection.is_none() {
                    let mut q=op.place()?;
                    for pair in steps.windows(2) {
                        let [use_at,pack]=*pair else {return None};
                        if self.relay_def(q,use_at)!=Some(pack) {return None}
                        q=self.unpack(q,pack)?.0;
                    }
                    if q!=initial || self.relay_def(q,*steps.last()?)!=Some(at) {return None}
                }else{
                    let [_,pack]=steps.as_slice() else {return None};
                    if goal.selection.as_deref() != Some(&[*pack, at])
                        || self.run(at, *pack).is_none() {return None}
                }
                let mut dest = self.receiving_place(*dest).or_else(||self.direct_place(*dest))?;
                let root = dest.id.clone();
                for c in path {
                    c.project(&mut dest.id, &mut dest.name)
                }
                dest.components = path.to_vec();
                route.truncate(1);
                route.extend(steps.into_iter().rev());
                return Some(Recipient::Binding { root, dest });
            }
            if path.is_empty()
                && (goal.source_side || goal.receipt)
                && goal.selection.is_none()
                && place.as_local().is_some()
            {
                // The projected value extracted from the outer
                // tuple is itself a product. Identify the inner slot
                // by its sole operand and the reaching definition.
                if let Some((dst, Rvalue::Aggregate(k, ops))) = self.assignment(at) {
                    if *dst == place
                        && self.relay_def(initial, at) == Some(goal.read)
                        && ops.iter().filter(|o| o.place() == Some(initial)).count() == 1
                    {
                        let i = ops.iter().position(|o| o.place() == Some(initial))?;
                        self.passing(ops.iter().nth(i)?)?;
                        let part = self.component(k, i, ops.len())?;
                        let mut dest = self.receiving_place(*dest)?;
                        let root = dest.id.clone();
                        part.project(&mut dest.id, &mut dest.name);
                        dest.components = vec![part];
                        route.truncate(1);
                        route.push(at);
                        route.extend(steps.into_iter().rev());
                        return Some(Recipient::Binding { root, dest });
                    }
                }
            }
            if at == goal.read && hit {
                let dest = self.receiving_place(*dest)?;
                route.truncate(1);
                route.extend(steps.into_iter().rev());
                return Some(Recipient::Binding {
                    root: dest.id.clone(),
                    dest,
                });
            }
            if at == goal.read {
                return None;
            }
            if let Some((out, Rvalue::Ref(region, kind, q))) = self.assignment(at) {
                if place != *out
                    || q.projection[..] != [ProjectionElem::Deref]
                    || !matches!(region.kind(), ty::ReVar(_))
                    || !matches!(
                        kind,
                        BorrowKind::Shared
                            | BorrowKind::Mut {
                                kind: MutBorrowKind::Default
                            }
                    )
                {
                    return None;
                }
                place = Place::from(q.local);
                if !place.ty(self.mir, self.tcx).ty.is_ref() {
                    return None;
                }
            } else {
                place = self.unpack(place, at)?.0;
            }
            cursor = at;
            steps.push(at);
        }
        None
    }

    fn trace_recipient(
        &self,
        goal: &Demand,
        initial: Place<'tcx>,
        parts: &mut Vec<Component>,
        route: &mut Vec<Location>,
        ty: Category,
        extracted: &mut bool,
    ) -> Option<Recipient> {
        let n = parts.len();
        if let Some(recipient) = self.receive(goal, initial, parts, route, ty) {
            return Some(recipient);
        }
        parts.drain(..parts.len() - n);
        let dest = self.extracted(goal, initial, parts, route)?;
        if let Recipient::Binding { dest, .. } = &dest {
            *parts = dest.components.clone()
        }
        *extracted = true;
        Some(dest)
    }

    // Build the complete aggregate path from the inside out. Each
    // use of a scratch local must be its first real input occurrence.
    pub(super) fn follow_reborrow(&self, start: Location, value: Place<'tcx>) -> Option<Location> {
        let local = value.as_local()?;
        let ty = value.ty(self.mir, self.tcx).ty;
        if !ty.is_ref() {
            return None;
        }
        let mut cursor = start;
        for _ in 0..self.next.len() {
            cursor = *self
                .next
                .get(&cursor)?
                .iter()
                .find(|&&n| self.real_edge(cursor, n) && self.only_return(cursor, n))?;
            if let Some((dest, Rvalue::Ref(r, k, p))) = self.assignment(cursor) {
                if p.local == local
                    && p.projection[..] == [ProjectionElem::Deref]
                    && matches!(r.kind(), ty::ReVar(_))
                    && (self.relay_def(value, cursor) == Some(start)
                        || self.branch(start).is_some()
                            && self.along_arm(start, value, cursor).is_some())
                {
                    match k {
                        BorrowKind::Shared => (),
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        } if matches!(ty.kind(),ty::Ref(_,_,m) if m.is_mut()) => (),
                        BorrowKind::Mut {
                            kind: MutBorrowKind::TwoPhaseBorrow,
                        } if self.activated_input(cursor, *dest)
                            || self.activation_in_product(cursor, *dest) =>
                        {
                            ()
                        }
                        _ => return None,
                    }
                    return Some(cursor);
                }
            }
            if self.raw.mir.steps[&loc(cursor)]
                .uses
                .contains(&local.as_u32())
                || cursor == start
            {
                return None;
            }
        }
        None
    }

    // For Fn* calls activation may be the argument tuple
    // construction. Certify the activating input independently.
    fn activation_in_product(&self, issue: Location, temp: Place<'tcx>) -> bool {
        let Some(&i) = self.issues.get(&issue) else {
            return false;
        };
        let Some((&at, loan)) = self.bwf.borrow_set.location_map().get_index(i) else {
            return false;
        };
        let TwoPhaseActivation::ActivatedAt(pack) = loan.activation_location() else {
            return false;
        };
        at == issue
            && loan.assigned_place() == temp
            && self.first_after(issue, temp) == Some(pack)
            && matches!(self.assignment(pack),Some((_,Rvalue::Aggregate(k,ops))) if
                matches!(**k,AggregateKind::Tuple|AggregateKind::Adt(_,_,_,_,None))
                && ops.iter().filter(|o|o.place()==Some(temp)).count()==1)
    }

    fn receive(
        &self,
        goal: &Demand,
        mut value: Place<'tcx>,
        parts: &mut Vec<Component>,
        route: &mut Vec<Location>,
        ty: Category,
    ) -> Option<Recipient> {
        for _ in 0..32 {
            let at = *route.last()?;
            if at == goal.at {
                if goal.argument.is_some() {
                    return None;
                }
                let mut dest = self
                    .receiving_place(value)
                    .or_else(|| self.direct_place(value))
                    .or_else(|| {
                        // This name is internal. Only vector_element can
                        // turn the compiler's array into a final recipient.
                        if goal.boxed.as_ref() == Some(&PlaceId::new(self.tcx, value))
                            && value.is_indirect()
                            && matches!(self.assignment(at)?.1, Rvalue::Aggregate(..))
                        {
                            Some(Named {
                                id: PlaceId::new(self.tcx, value),
                                ty,
                                name: "the boxed array".into(),
                                components: vec![],
                            })
                        } else {
                            None
                        }
                    })?;
                let root = dest.id.clone();
                for part in parts.iter() {
                    part.project(&mut dest.id, &mut dest.name);
                }
                dest.components = parts.clone();
                dest.ty = ty;
                return Some(Recipient::Binding { root, dest });
            }
            if parts.is_empty() && (goal.source_side || goal.receipt) {
                if let Some(reborrow) = self.follow_reborrow(at, value) {
                    if route.contains(&reborrow) {
                        return None;
                    }
                    route.push(reborrow);
                    value = self.assignment(reborrow)?.0;
                    continue;
                }
            }
            let use_at = self.consumer(at, value).or_else(|| {
                // The final packing step can be after a residual
                // exit. The value must reach exactly one operand on
                // *all* paths into that assignment. No assertion
                // that the assignment must in fact be reached.
                if goal.source_side {
                    if let Some(TerminatorKind::Call { args, .. }) = self.term(goal.at) {
                        if args
                            .iter()
                            .filter(|o| o.node.place() == Some(value))
                            .count()
                            == 1
                            && self.relay_def(value, goal.at) == Some(at)
                        {
                            return Some(goal.at);
                        }
                    }
                    // Recover a unique intermediate pack on every
                    // incoming path to the eventual recipient. It
                    // need not be reached on a residual exit.
                    let container =
                        if let Some((_, Rvalue::Aggregate(_, inputs))) = self.assignment(goal.at) {
                            inputs.iter().collect::<Vec<_>>()
                        } else if let Some(TerminatorKind::Call { args, .. }) = self.term(goal.at) {
                            args.iter().map(|a| &a.node).collect()
                        } else {
                            vec![]
                        };
                    if !container.is_empty() {
                        let mut path = container.into_iter().filter_map(|o| {
                            let field = o.place()?;
                            let pack = self.relay_def(field, goal.at)?;
                            let (slot, Rvalue::Aggregate(_, ops)) = self.assignment(pack)? else {
                                return None;
                            };
                            if *slot != field
                                || ops.iter().filter(|o| o.place() == Some(value)).count() != 1
                                || self.relay_def(value, pack) != Some(at)
                            {
                                return None;
                            }
                            Some(pack)
                        });
                        if let Some(pack) = path.next() {
                            if path.next().is_none() {
                                return Some(pack);
                            }
                        }
                    }
                }
                if let Some((_, rv)) = self.assignment(goal.at) {
                    let unique = match rv {
                        Rvalue::Use(op) => op.place() == Some(value),
                        Rvalue::Aggregate(_, ops) => {
                            ops.iter().filter(|o| o.place() == Some(value)).count() == 1
                        }
                        _ => false,
                    };
                    if unique && self.relay_def(value, goal.at) == Some(at) {
                        return Some(goal.at);
                    }
                }
                if !(goal.source_side || goal.receipt || goal.selection.as_deref() == Some(&[at])) {
                    return None;
                }
                if self.branch(at).is_none() {
                    self.path_union(at)?;
                }
                self.first_after(at, value)
            })?;
            if route.contains(&use_at) {
                return None;
            }
            route.push(use_at);
            if let Some(TerminatorKind::Call { args, .. }) = self.term(use_at) {
                if use_at != goal.at {
                    // Deref implementations can return unrelated
                    // storage. This is only an input to the conversion.
                    if !goal.source_side
                        || goal.argument != Some(1)
                        || !parts.is_empty()
                        || args.len() != 1
                        || args[0].node.place() != Some(value)
                        || !matches!(value.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                    {
                        return None;
                    }
                    let TerminatorKind::Call {
                        func,
                        destination,
                        target: Some(_),
                        ..
                    } = self.term(use_at)?
                    else {
                        return None;
                    };
                    let trait_id = self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
                    if Some(trait_id) != self.tcx.lang_items().deref_trait()
                        || !matches!(destination.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                        || self.relay_def(value, use_at) != Some(at)
                    {
                        return None;
                    }
                    value = *destination;
                    continue;
                }
                let arg = args.iter().position(|op| op.node.place() == Some(value))?;
                self.passing(&args[arg].node)?;
                return self.parameter_target(use_at, arg);
            }
            let (next, rv) = self.assignment(use_at)?;
            match rv {
                Rvalue::Use(op) if op.place() == Some(value) => {
                    self.passing(op)?;
                }
                Rvalue::Cast(
                    CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                    op,
                    t,
                ) if t.is_box()
                    && op.ty(self.mir, self.tcx).is_box()
                    && matches!(t.boxed_ty()?.kind(), ty::Dynamic(..))
                    && self.passing(op)? == Pass::Move
                    && op.place() == Some(value) =>
                {
                    ()
                }
                Rvalue::Aggregate(k, ops) => {
                    let i = ops.iter().position(|op| op.place() == Some(value))?;
                    self.passing(ops.iter().nth(i)?)?;
                    let part = if let AggregateKind::Adt(id, v, _, _, Some(f)) = **k {
                        let adt = self.tcx.adt_def(id);
                        if !adt.is_union() || i != 0 || ops.len() != 1 {
                            return None;
                        }
                        let variant = adt.variant(v);
                        Component::Field {
                            index: f.index(),
                            field: variant.fields.get(f)?.name.to_string(),
                            adt: variant.name.to_string(),
                        }
                    } else {
                        self.component(k, i, ops.len())?
                    };
                    parts.insert(0, part);
                }
                _ => return None,
            }
            value = *next;
        }
        None
    }

    // An owned field accompanies a move of its parent. Recompute
    // the projection on the operand side using the concrete MIR type
    // of each prefix. Dereferencing a reference never carries its target.
    fn carried(&self, g: &Demand, id: &PlaceId) -> Option<(Delivery, Vec<Location>)> {
        let at = g.read;
        if g.source_side || g.at != at || g.selection.is_some() {
            return None;
        }
        let (dst, Rvalue::Use(op @ Operand::Move(src))) = self.assignment(at)? else {
            return None;
        };
        if self.passing(op)? != Pass::Move
            || !PlaceId::new(self.tcx, *dst).contains(id)
            || dst.projection.len() >= id.projection.len()
        {
            return None;
        }
        let mut target = *dst;
        for step in &id.projection[dst.projection.len()..] {
            use crate::facts::EndProjection as E;
            let ty = target.ty(self.mir, self.tcx).ty;
            let elem = match *step {
                E::Deref if ty.is_box() => ProjectionElem::Deref,
                E::Field(i) => {
                    let f = rustc_abi::FieldIdx::from_usize(i);
                    let t = match ty.kind() {
                        ty::Tuple(ts) => ts.iter().nth(i)?,
                        ty::Adt(d, args) if d.is_struct() => {
                            crate::facts::type_parts::field_ty(self.tcx, self.mir, d.non_enum_variant().fields.get(f)?, args)
                        }
                        _ => return None,
                    };
                    ProjectionElem::Field(f, t)
                }
                _ => return None,
            };
            target = target.project_deeper(&[elem], self.tcx)
        }
        if PlaceId::new(self.tcx, target) != *id {
            return None;
        }
        if self
            .tcx
            .erase_and_anonymize_regions(src.ty(self.mir, self.tcx).ty)
            != self
                .tcx
                .erase_and_anonymize_regions(dst.ty(self.mir, self.tcx).ty)
        {
            return None;
        }
        let field = src.project_deeper(&target.projection[dst.projection.len()..], self.tcx);
        let mut steps = vec![];
        let by = self.named(*src);
        let origin = self.trace_item(None, field, Pass::ByValue, at, &mut steps)?;
        let mut definitions = vec![];
        let mut producer = None;
        if self.question_slots.contains(&src.local) {
            let ItemOrigin::Projection { producer: call, .. } = origin else {
                return None;
            };
            if steps.len() != 2 || steps.last() != Some(&call) {
                return None;
            }
            definitions = steps.clone();
            producer = Some(format!("{call:?}"));
        } else if by.is_none() {
            let first = self.relay_def(*src, at)?;
            if steps.first() != Some(&first) {
                return None;
            }
            if let Some((ItemOrigin::Call { .. }, _)) = self.from_call(first) {
                producer = Some(format!("{first:?}"));
            } else if !matches!(
                self.assignment(first)?.1,
                Rvalue::Aggregate(..) | Rvalue::Use(Operand::Move(_))
            ) {
                return None;
            }
            if matches!(
                self.assignment(first),
                Some((_, Rvalue::Use(Operand::Move(_))))
            ) || !src.projection.is_empty()
            {
                // Follow moves of the enclosing product, stopping
                // at its constructor rather than at a field input.
                let mut container = *src;
                let mut cursor = at;
                for _ in 0..32 {
                    if self.named(container).is_some() {
                        break;
                    }
                    let def = self.relay_def(container, cursor)?;
                    if steps.get(definitions.len()) != Some(&def) {
                        return None;
                    }
                    definitions.push(def);
                    if let Some((ItemOrigin::Call { .. }, _)) = self.from_call(def) {
                        producer = Some(format!("{def:?}"));
                        break;
                    }
                    let (slot, r) = self.assignment(def)?;
                    if !PlaceId::new(self.tcx, *slot).contains(&PlaceId::new(self.tcx, container)) {
                        return None;
                    }
                    if matches!(r, Rvalue::Aggregate(..)) && slot == &container {
                        break;
                    }
                    container = self.unpack(container, def)?.0;
                    cursor = def;
                }
            } else {
                definitions.push(first)
            }
        }
        // A residual branch can be nested inside a destructuring
        // assignment. The projected success value still carries the
        // complete producing chain back through Try::branch.
        if let ItemOrigin::Projection{producer:call,..}=&origin {
            if let Some(&last)=definitions.last(){
                if let Some((_,Rvalue::Use(Operand::Move(success))))=self.assignment(last) {
                    if self.question_slots.contains(&success.local) {
                        let (ItemOrigin::Projection{producer:branch,..},extended)=self.desugared_item(*success,last)? else{return None};
                        if branch!=*call || !steps.starts_with(&definitions) || steps[definitions.len()..]!=extended {
                            return None
                        }
                        definitions.extend(extended);
                        producer=Some(format!("{branch:?}"));
                    }
                }
            }
        }
        let dest = self.named(target)?;
        let parcel = Parcel::Carried {
            from: PlaceId::new(self.tcx, field),
            by,
            producer,
        };
        let route = steps.into_iter().rev().chain([at]).collect();
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector: None,
                parcel: Some(parcel),
                origin,
                selection: vec![],
                definitions,
                extracted: false,
                mode: Pass::Move,
                destination: Recipient::Binding {
                    root: dest.id.clone(),
                    dest,
                },
                read: at,
                source_side: false,
                receipt: false,
                components: vec![],
                input: Some(PlaceId::new(self.tcx, *src)),
                operand: None,
            },
            route,
        ))
    }

    fn contents(
        &self,
        at: Location,
        out: Place<'tcx>,
        source: Place<'tcx>,
    ) -> Option<(Delivery, Vec<Location>)> {
        let issue = self.at_issue(at)?;
        if issue.source.id != PlaceId::new(self.tcx, source) || self.named(source).is_some() {
            return None;
        }
        let dest = self.named(out)?;
        if issue.receiver.as_ref() != Some(&dest) {
            return None;
        }
        let mut via = vec![];
        let origin = self.trace_item(None, source, Pass::ByValue, at, &mut via)?;
        if via.is_empty() {
            return None;
        }
        let route = via.iter().copied().rev().chain([at]).collect();
        let parcel = Parcel::Contents { issue, via };
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector: None,
                parcel: Some(parcel),
                origin,
                selection: vec![],
                definitions: vec![],
                extracted: false,
                mode: Pass::ByValue,
                destination: Recipient::Binding {
                    root: dest.id.clone(),
                    dest,
                },
                read: at,
                source_side: false,
                receipt: false,
                components: vec![],
                input: Some(PlaceId::new(self.tcx, source)),
                operand: None,
            },
            route,
        ))
    }

    // vec![...] is a list of source elements, not N parameters
    // of an arbitrary macro. Require the standard builder, the
    // compiler's boxed array and the exact operand of that array.
    fn vector_element(
        &self,
        g: &Demand,
        call: Location,
        output: Place<'tcx>,
        outer: Vec<Component>,
        unique: Option<String>,
        d: &mut Delivery,
        route: &mut Vec<Location>,
    ) -> Option<()> {
        let StoreOrigin::Vector { normal, .. } = self.store_origin(call)? else {
            return None;
        };
        if !self.real_edge(call, normal) {
            return None;
        }
        let list = self.vector_array(call)?;
        let Some((array, Rvalue::Aggregate(k, ops))) = self.assignment(list.build) else {
            return None;
        };
        let index = if g.source_side {
            if g.argument != Some(0) || !outer.is_empty() || route.last() != Some(&list.build) {
                return None;
            }
            let Some(Component::Array { index, .. }) = d.components.first() else {
                return None;
            };
            let i = *index;
            ops.iter().nth(i)?;
            d.components.remove(0);
            d.destination = Recipient::Argument {
                slot: 0,
                callee: "vec!".into(),
            };
            i
        } else {
            if g.argument.is_some() || route.last() != Some(&list.build) {
                return None;
            }
            let Some(Component::Array { index, .. }) = d.components.first() else {
                return None;
            };
            let i = *index;
            let mut dest = self.receiving_place(output)?;
            let root = dest.id.clone();
            dest.components = outer.iter().chain(&d.components).cloned().collect();
            // The field receiving the vector is a real projection
            // of the outer aggregate. Slots within the vector belong
            // to a separate allocation, not to the enclosing place.
            for part in &outer {
                part.project(&mut dest.id, &mut dest.name)
            }
            let mut element = list.array.clone();
            for part in &d.components {
                part.project(&mut element, &mut dest.name)
            }
            let Recipient::Binding { dest: input, .. } = &d.destination else {
                return None;
            };
            dest.ty = input.ty;
            d.destination = Recipient::Binding { root, dest };
            i
        };
        if !matches!(self.component(k,index,ops.len())?,Component::Array{length,..} if length==list.arity)
            || list.array != PlaceId::new(self.tcx, *array)
        {
            return None;
        }
        // A fresh reference and the reference stored in the vector
        // can be two different MIR values. Retain the second issue on
        // the first proof only when its output reaches this exact slot.
        let reborrow_input = if g.source_side {
            self.vector_reborrow(d, route, ops.iter().nth(index)?, list.build)
                .map(|(next, place)| {
                    if next != d.read {
                        d.reborrow = Some(format!("{next:?}"));
                    }
                    place
                })
        } else {
            None
        };
        route.extend([list.pass, call]);
        d.parcel = Some(Parcel::Vector {
            list,
            index,
            reborrow_input,
            normal,
            outer,
            unique,
            pack: None,
        });
        Some(())
    }

    fn vector_reborrow(
        &self,
        d: &Delivery,
        route: &[Location],
        input: &Operand<'tcx>,
        build: Location,
    ) -> Option<(Location, PlaceId)> {
        let ItemOrigin::Borrow { issue, .. } = &d.origin else { return None };
        let offset = route.len().checked_sub(d.components.len() + 3)?;
        let [first, next, tail @ ..] = &route[offset..] else { return None };
        if (first != issue && next != issue) || *issue != d.read || tail.last() != Some(&build) {
            return None;
        }
        let (reference, Rvalue::Ref(_, kind, _)) = self.assignment(*first)? else { return None };
        let (stored, Rvalue::Ref(_, again, source)) = self.assignment(*next)? else { return None };
        if kind != again || self.follow_reborrow(*first, *reference) != Some(*next) {
            return None;
        }
        // A reference inside a struct (or tuple) element first enters
        // that field. Prove each operand in order up to the array.
        let (mut place, mut at) = (*stored, *next);
        for (&owner, part) in tail.iter().zip(d.components.iter().rev()) {
            let (dest, Rvalue::Aggregate(k, args)) = self.assignment(owner)? else { return None };
            let mut slots = args.iter().enumerate().filter(|(_, op)| op.place() == Some(place));
            let (i, _) = slots.next()?;
            if slots.next().is_some() || self.component(k, i, args.len()).as_ref() != Some(part)
                || self.prior(place, owner) != Some(at)
            {
                return None;
            }
            (place, at) = (*dest, owner);
        }
        (input.place() == Some(place) && self.prior(place, build) == Some(at))
            .then(|| (*next, PlaceId::new(self.tcx, *source)))
    }

    // A format argument builder is a call on a reborrow of
    // one particular tuple field. Check back to the initial Ref,
    // then replay the complete forward proof and require identity.
    fn formatting_argument(&self, at: Location) -> Option<(Delivery, Vec<Location>)> {
        let TerminatorKind::Call { args, .. } = self.term(at)? else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let input = arg.node.place()?;
        let via = self.relay_def(input, at)?;
        let (_, Rvalue::Ref(_, BorrowKind::Shared, tuple)) = self.assignment(via)? else {
            return None;
        };
        let [ProjectionElem::Field(index, _), ProjectionElem::Deref] = &tuple.projection[..] else {
            return None;
        };
        let &[pack] = self.definitions.get(&tuple.local)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::Aggregate(_, fields)) = self.assignment(pack)? else {
            return None;
        };
        let place = fields.iter().nth(index.index())?.place()?;
        let issue = self.relay_def(place, pack)?;
        let loan = self.at_issue(issue)?;
        let proof = self.formatting(issue, &loan)?;
        if (proof.builder, proof.reborrow, proof.packed, proof.field)
            != (at, via, pack, index.index())
        {
            return None;
        }
        let destination = Recipient::Argument {
            slot: 0,
            callee: format!("{}!", proof.mac),
        };
        let (_, Rvalue::Ref(_, _, src)) = self.assignment(issue)? else {
            return None;
        };
        let mut definitions = vec![via, pack, issue];
        let producer = if src.is_indirect()
            && self.named(*src).is_none()
            && src.projection.first() == Some(&ProjectionElem::Deref)
            && self.mir.local_decls[src.local].ty.is_ref()
        {
            let ptr = Place::from(src.local);
            if let Some(call) = self.relay_def(ptr, issue).filter(|&x| {
                matches!(self.term(x),
                Some(TerminatorKind::Call{target:Some(_),destination,..}) if *destination==ptr)
            }) {
                definitions.push(call);
                Some(format!("{call:?}"))
            } else {
                None
            }
        } else {
            None
        };
        let origin = ItemOrigin::Borrow {
            producer,
            source: loan.source,
            kind: LoanKind::Shared,
            issue,
        };
        let route = definitions.iter().rev().copied().chain([at]).collect();
        Some((
            Delivery {
                or_pattern: None,
                origin,
                destination,
                parcel: Some(Parcel::Formatting { proof }),
                mode: self.passing(&arg.node)?,
                definitions,
                source_side: false,
                extracted: false,
                receipt: false,
                input: Some(PlaceId::new(self.tcx, input)),
                read: at,
                operand: None,
                components: vec![],
                binding_read: None,
                same_arm: false,
                reborrow: None,
                selection: vec![],
                selector: None,
            },
            route,
        ))
    }
    // A field assignment has two identities: the store already
    // contains the field, and the product path also names it. Check
    // each step against the concrete owner before recording both.
    fn field_path(&self, at: Location, root: &PlaceId) -> Option<Vec<Component>> {
        let (dest, _) = self.assignment(at)?;
        if PlaceId::new(self.tcx, *dest) != *root {
            return None;
        }
        dest.iter_projections()
            .map(|(prefix, e)| {
                let ProjectionElem::Field(f, _) = e else {
                    return None;
                };
                let index = f.index();
                match prefix.ty(self.mir, self.tcx).ty.kind() {
                    ty::Tuple(ts) if index < ts.len() => Some(Component::Tuple(index)),
                    ty::Adt(def, _) if def.is_struct() || def.is_union() => {
                        let v = def.non_enum_variant();
                        Some(Component::Field {
                            index,
                            field: v.fields.get(f)?.name.to_string(),
                            adt: v.name.to_string(),
                        })
                    }
                    _ => None,
                }
            })
            .collect()
    }
    fn fixed_value(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        use rustc_hir::def::DefKind;
        use ty::adjustment::PointerCoercion;
        if g.source_side
            || g.receipt
            || g.at != g.read
            || g.argument.is_some()
            || g.carried.is_some()
            || g.operand.is_some()
            || g.selection.is_some()
            || !self.reachable.contains(&g.at)
        {
            return None;
        }
        let (dest, rv) = self.assignment(g.at)?;
        let mut defs = vec![];

        // Unsize is also used between two instantiations of the
        // same trait object. Compare the source of the whole
        // delivery, before any intermediate unsizing, with its
        // recipient. A lifetime check does not make a new object.
        let conversion = |from: ty::Ty<'tcx>, to: ty::Ty<'tcx>, target, boxed| {
            if (from.is_box() || from.is_ref())
                && self.tcx.erase_and_anonymize_regions(from)
                    == self.tcx.erase_and_anonymize_regions(to)
            {
                Parcel::Lifetime { target }
            } else {
                Parcel::Cast { target, boxed }
            }
        };
        let (parcel, origin, input, mode) = match rv {
            Rvalue::Cast(k, op, ty) => {
                let mut source = op.ty(self.mir, self.tcx);
                let (target, boxed) = match k {
                    CastKind::IntToInt
                    | CastKind::FloatToInt
                    | CastKind::FloatToFloat
                    | CastKind::IntToFloat
                        if (ty.is_integral() || ty.is_floating_point())
                            && (source.is_integral() || source.is_floating_point()) =>
                    {
                        (ty.to_string(), false)
                    }
                    CastKind::PointerCoercion(PointerCoercion::Unsize, _)
                        if matches!(
                        (source.kind(),ty.kind()),(ty::Ref(_,arr,m),ty::Ref(_,slice,n))
                        if m==n && matches!((arr.kind(),slice.kind()),(ty::Array(a,_),ty::Slice(b)) if a==b)) =>
                    {
                        (
                            if matches!(ty.kind(),ty::Ref(_,_,m) if m.is_mut()) {
                                "a mutable slice"
                            } else {
                                immutable!("an "," slice")
                            }
                            .into(),
                            false,
                        )
                    }
                    CastKind::PointerCoercion(PointerCoercion::Unsize, _)
                        if matches!(
                        (source.kind(),ty.kind()),(ty::Ref(_,_,m),ty::Ref(_,dyn_ty,n)) if m==n &&
                            matches!(dyn_ty.kind(),ty::Dynamic(..))) =>
                    {
                        (
                            if matches!(ty.kind(),ty::Ref(_,_,m) if m.is_mut()) {
                                "a mutable trait object reference"
                            } else {
                                immutable!("an ", " trait object reference")
                            }
                            .into(),
                            false,
                        )
                    }
                    CastKind::PointerCoercion(PointerCoercion::Unsize, _)
                        if source.is_box()
                            && ty.is_box()
                            && matches!(ty.boxed_ty()?.kind(), ty::Dynamic(..)) =>
                    {
                        ("a boxed trait object".into(), true)
                    }
                    _ => return None,
                };
                let input = PlaceId::new(self.tcx, op.place()?);
                let origin = if boxed {
                    let def = self.prior(op.place()?, g.at)?;
                    if let Some((
                        out,
                        Rvalue::Cast(
                            CastKind::PointerCoercion(PointerCoercion::Unsize, _),
                            prior,
                            t,
                        ),
                    )) = self.assignment(def)
                    {
                        if Some(*out) != op.place()
                            || !t.is_box()
                            || !prior.ty(self.mir, self.tcx).is_box()
                            || !matches!(t.boxed_ty()?.kind(), ty::Dynamic(..))
                        {
                            return None;
                        }
                        defs.push(def);
                        source = prior.ty(self.mir, self.tcx);
                        self.from_operand(None, prior, def, &mut defs)?
                    } else {
                        self.from_operand(None, op, g.at, &mut defs)?
                    }
                } else {
                    self.from_operand(None, op, g.at, &mut defs)?
                };
                (
                    conversion(source, *ty, target, boxed),
                    origin,
                    Some(input),
                    self.passing(op)?,
                )
            }
            Rvalue::Use(o) if o.place().is_some() && o.ty(self.mir, self.tcx).is_ref() => {
                let p = o.place()?;
                let def = self.prior(p, g.at)?;
                let (
                    slot,
                    Rvalue::Cast(CastKind::PointerCoercion(PointerCoercion::Unsize, _), prior, ty),
                ) = self.assignment(def)?
                else {
                    return None;
                };
                if *slot != p {
                    return None;
                }
                let ty::Ref(_, from, m) = prior.ty(self.mir, self.tcx).kind() else {
                    return None;
                };
                let ty::Ref(_, to, n) = ty.kind() else {
                    return None;
                };
                if m != n {
                    return None;
                }
                let target = match (from.kind(), to.kind()) {
                    (ty::Array(a, _), ty::Slice(b)) if a == b => {
                        if m.is_mut() {
                            "a mutable slice"
                        } else {
                            immutable!("an "," slice")
                        }
                    }
                    (_, ty::Dynamic(..)) => {
                        if m.is_mut() {
                            "a mutable trait object reference"
                        } else {
                            immutable!("an ", " trait object reference")
                        }
                    }
                    _ => return None,
                };
                defs.push(def);
                let origin = self.from_operand(None, prior, def, &mut defs)?;
                (
                    conversion(prior.ty(self.mir, self.tcx), *ty, target.into(), false),
                    origin,
                    Some(PlaceId::new(self.tcx, p)),
                    self.passing(o)?,
                )
            }
            Rvalue::Use(Operand::Constant(c)) => {
                let Const::Unevaluated(u, _) = c.const_ else {
                    return None;
                };
                if u.promoted.is_some()
                    || !u.def.is_local()
                    || !matches!(self.tcx.def_kind(u.def), DefKind::Const { .. })
                {
                    return None;
                }
                let item = self.tcx.def_path_str(u.def);
                if self.tcx.opt_item_name(u.def)?.as_str() != item {
                    return None;
                }
                (
                    Parcel::Constant { item },
                    ItemOrigin::Constant,
                    None,
                    Pass::ByValue,
                )
            }
            _ => return None,
        };
        let dest = self.receiving_place(*dest)?;
        let destination = Recipient::Binding {
            root: dest.id.clone(),
            dest,
        };
        let route = defs.iter().copied().rev().chain([g.at]).collect();
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector: None,
                parcel: Some(parcel),
                origin,
                selection: vec![],
                definitions: defs,
                extracted: false,
                mode,
                destination,
                read: g.read,
                source_side: false,
                receipt: false,
                components: vec![],
                input,
                operand: None,
            },
            route,
        ))
    }

    pub(super) fn item_loan(&self, at: Location) -> Option<(Delivery, Vec<Location>)> {
        let (out, Rvalue::Ref(region, k, p)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(v) = region.kind() else {
            return None;
        };
        let kind = match k {
            BorrowKind::Shared => LoanKind::Shared,
            BorrowKind::Mut {
                kind: MutBorrowKind::Default,
            } => LoanKind::Mutable,
            _ => return None,
        };
        let (origin, via) = self.desugared_item(*p, at)?;
        let ItemOrigin::Projection { producer, part, .. } = &origin else {
            return None;
        };
        if via != [*producer]
            || part.id != PlaceId::new(self.tcx, *p)
            || !self.raw.mir.steps[&loc(*producer)].for_next
        {
            return None;
        }
        let dest = self.named(*out)?;
        let index = self.issues.get(&at).copied();
        if let Some(i) = index {
            let (&location, loan) = self.bwf.borrow_set.location_map().get_index(i)?;
            if location != at
                || loan.region() != v
                || loan.assigned_place() != *out
                || loan.borrowed_place() != *p
                || !self.raw.issued.contains(&(i as u32, loc(at)))
            {
                return None;
            }
        } else if kind != LoanKind::Shared {
            return None;
        }
        let parcel = Parcel::YieldLoan {
            kind,
            index,
            region: v.as_u32(),
        };
        let route = vec![*producer, at];
        Some((
            Delivery {
                or_pattern: None,
                origin,
                destination: Recipient::Binding {
                    root: dest.id.clone(),
                    dest,
                },
                parcel: Some(parcel),
                mode: Pass::ByValue,
                definitions: via,
                source_side: false,
                extracted: false,
                receipt: false,
                input: Some(PlaceId::new(self.tcx, *p)),
                read: at,
                operand: None,
                components: vec![],
                binding_read: None,
                same_arm: false,
                reborrow: None,
                selection: vec![],
                selector: None,
            },
            route,
        ))
    }

    // A single borrow is packed by the standard macro. Recover
    // the *same* field for the comparison and, separately, for
    // its conditional failure report. Reporting is not implied by
    // evaluation of either operand.
    pub(super) fn assertion_delivery(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        if g.receipt || g.selection.is_some() || g.staged || g.carried.is_some() {
            return None;
        }
        let slot = g.argument?;
        let TerminatorKind::Call { args, target, .. } = self.term(g.at)? else {
            return None;
        };
        let expansion = self.mir.source_info(g.at).span.ctxt().outer_expn();
        let id = expansion.expn_data().macro_def_id?;
        if !self
            .tcx
            .is_diagnostic_item(rustc_span::sym::assert_eq_macro, id)
            && !self
                .tcx
                .is_diagnostic_item(rustc_span::sym::assert_ne_macro, id)
        {
            return None;
        }
        let failure = target.is_none();
        if failure && args.len() != 4 {
            return None;
        }
        let operand = slot.checked_sub(usize::from(failure))?;
        if operand > 1 {
            return None;
        }
        let input = args.get(slot)?.node.place()?;
        let mut pointer = input;
        let mut suffix = vec![g.at];
        let mut cursor = g.at;
        for _ in 0..if failure { 2 } else { 1 } {
            let via = self.relay_def(pointer, cursor)?;
            let (out, Rvalue::Ref(r, BorrowKind::Shared, p)) = self.assignment(via)? else {
                return None;
            };
            if *out != pointer
                || !matches!(r.kind(), ty::ReVar(_))
                || p.projection[..] != [ProjectionElem::Deref]
                || self.mir.source_info(via).span.ctxt().outer_expn() != expansion
            {
                return None;
            }
            cursor = via;
            suffix.push(via);
            pointer = Place::from(p.local)
        }
        let &[unpack] = self.definitions.get(&pointer.local)?.as_slice() else {
            return None;
        };
        self.assertion_binding(pointer.local, unpack, cursor)?;
        let (binding, Rvalue::Use(Operand::Copy(field))) = self.assignment(unpack)? else {
            return None;
        };
        if *binding != pointer
            || !matches!(&field.projection[..],[ProjectionElem::Field(f,_)] if f.index()==operand)
        {
            return None;
        }
        let &[pack] = self.definitions.get(&field.local)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::Aggregate(_, ops)) = self.assignment(pack)? else {
            return None;
        };
        let start = ops.iter().nth(operand)?.place()?;
        let issue = self.relay_def(start, pack)?;
        let (dst, Rvalue::Ref(r, BorrowKind::Shared, base)) = self.assignment(issue)? else {
            return None;
        };
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        if *dst != start || self.mir.source_info(issue).span.ctxt().outer_expn() != expansion {
            return None;
        }
        let index = self.issues.get(&issue).copied();
        let BorrowUse::Assertion {
            mac,
            operand: i,
            packed,
            unpacked,
            comparison,
            read,
            ..
        } = self.comparison_use(issue, index, region.as_u32())?
        else {
            return None;
        };
        if (packed, unpacked, i) != (pack, unpack, operand) {
            return None;
        }
        if failure {
            if !self.live_since(issue, index, region.as_u32(), g.at) {
                return None;
            }
            let (split, leg) = self.branch(g.at)?;
            let other = *self.next.get(&split)?.iter().find(|&&x| x != leg)?;
            let Cue::AssertSuccess {
                mac: which,
                failure: end,
            } = self.assertion_success(split, other)?
            else {
                return None;
            };
            if self.run(comparison, split).is_none() || which != mac || end != format!("{:?}", g.at)
            {
                return None;
            }
            suffix.extend([split, comparison, read]);
        } else if comparison != g.at || read != cursor {
            return None;
        }
        let parcel = Some(Parcel::Assertion {
            mac,
            operand,
            failure,
            comparison: format!("{comparison:?}"),
        });
        let destination = Recipient::Argument {
            slot,
            callee: format!("{mac}!"),
        };
        let mut parts = vec![];
        let mut defs = vec![];
        let mut prefix = vec![];
        let (origin, mode, source, number) = if !g.source_side {
            if g.at != g.read || failure {
                return None;
            }
            let loan = self.at_issue(issue)?;
            let origin = ItemOrigin::Borrow {
                producer: None,
                kind: LoanKind::Shared,
                source: loan.source,
                issue,
            };
            defs = vec![read, unpack, pack, issue];
            (
                origin,
                self.passing(&args[slot].node)?,
                PlaceId::new(self.tcx, input),
                None,
            )
        } else {
            let mut pos = *base;
            if g.read != issue {
                let mut at = issue;
                for _ in 0..16 {
                    let def=self.relay_def(pos,at).or_else(||{
                        // The comparison takes a shared address of
                        // the completed product itself. At this cut
                        // its defining tuple is already complete.
                        let l=pos.as_local()?;
                        if at!=issue || l.index()<=self.mir.arg_count || self.names.contains_key(&l) ||
                            self.mir.local_decls[l].is_user_variable(){return None}
                        let &[def]=self.definitions.get(&l)?.as_slice() else{return None};
                        if !matches!(self.assignment(def),Some((slot,Rvalue::Aggregate(..))) if *slot==pos)
                            || def.block!=issue.block || def.statement_index>=issue.statement_index ||
                            self.mir[def.block].statements[def.statement_index+1..issue.statement_index].iter().any(|s|
                                !matches!(s.kind,StatementKind::StorageDead(tmp) if tmp!=l)){return None}
                        Some(def)
                    })?;
                    if def == g.read {
                        break;
                    }
                    let (slot, Rvalue::Aggregate(k, ops)) = self.assignment(def)? else {
                        return None;
                    };
                    if *slot != pos {
                        return None;
                    }
                    let mut candidates = ops.iter().enumerate().filter_map(|(i, o)| {
                        let q = o.place()?;
                        (self.relay_def(q, def) == Some(g.read)).then_some((i, q))
                    });
                    let (i, next) = candidates.next()?;
                    if candidates.next().is_some() {
                        return None;
                    }
                    parts.push(self.component(k, i, ops.len())?);
                    prefix.push(def);
                    pos = next;
                    at = def
                }
                if self.relay_def(pos, at) != Some(g.read) || self.run(g.read, issue).is_none() {
                    return None;
                }
                prefix.push(g.read);
                prefix.reverse()
            }
            let (out, r) = self.assignment(g.read)?;
            if g.read != issue && *out != pos {
                return None;
            }
            let (origin, mode, p) = match r {
                Rvalue::Ref(_, BorrowKind::Shared, q) => {
                    let loan = self.at_issue(g.read)?;
                    let producer = if q.is_indirect() && self.named(*q).is_none() {
                        let call = self.relay_def(Place::from(q.local), g.read)?;
                        if self.from_call(call)?.1.as_local() != Some(q.local) {
                            return None;
                        }
                        defs.push(call);
                        Some(format!("{call:?}"))
                    } else {
                        None
                    };
                    (
                        ItemOrigin::Borrow {
                            producer,
                            issue: g.read,
                            source: loan.source,
                            kind: LoanKind::Shared,
                        },
                        Pass::ByValue,
                        *q,
                    )
                }
                Rvalue::Use(o) if g.read != issue => (
                    self.from_operand(None, o, g.read, &mut defs)?,
                    self.passing(o)?,
                    o.place()?,
                ),
                _ => return None,
            };
            (origin, mode, PlaceId::new(self.tcx, p), Some(0))
        };
        let mut route = vec![];
        if g.source_side {
            route.extend(defs.iter().rev().copied())
        }
        route.extend(prefix);
        route.extend([issue, pack, unpack]);
        route.extend(suffix.into_iter().rev());
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector: None,
                parcel,
                origin,
                selection: vec![],
                definitions: defs,
                extracted: false,
                mode,
                destination,
                read: g.read,
                source_side: g.source_side,
                receipt: false,
                components: parts,
                input: Some(source),
                operand: number,
            },
            route,
        ))
    }

    // The destination of an already evaluated operand can be
    // identified from a dead continuation. It cannot be described
    // as a completed vector. Require that the intervening element's
    // call has no real return path, as checked on the closure MIR.
    fn interrupted_vector(&self, g:&Demand, list:VectorList) -> Option<(Delivery, Vec<Location>)> {
        if !g.source_side || g.receipt || g.argument!=Some(0) || g.selection.is_some()
            || g.operand!=Some(0) || !self.reachable.contains(&g.read)
            || [list.build,list.pass,g.at].iter().any(|x|self.reachable.contains(x)) {return None}
        let (tmp,Rvalue::Use(op))=self.assignment(g.read)? else{return None};
        let (input,mode)=match op {
            Operand::Move(p)=>(*p,Pass::Move),
            Operand::Copy(p)=>(*p,Pass::Copy),
            _=>return None,
        };
        let place=self.named(input)?;
        let id=PlaceId::new(self.tcx,input);
        let stop=self.mir.terminator_loc(g.read.block);
        let TerminatorKind::Call{destination,target:Some(dead),..}=self.term(stop)? else{return None};
        if place.id!=id || !self.reachable.contains(&stop) || *dead!=list.build.block ||
            self.consumer(g.read,*tmp)!=Some(list.build) || self.exposed.contains(&tmp.local)
            || self.consumer(stop,*destination)!=Some(list.build) {return None}
        let (_,Rvalue::Aggregate(_,ops))=self.assignment(list.build)? else{return None};
        let index=ops.iter().position(|o|matches!(o,Operand::Move(p) if p==tmp))?;
        if !ops.iter().skip(index+1).any(|o|matches!(o,Operand::Move(p) if p==destination)){return None}
        let route=vec![g.read,list.build,list.pass,g.at];
        Some((Delivery{
            or_pattern:None,reborrow:None,binding_read:None,same_arm:false,selector:None,
            parcel:Some(Parcel::InterruptedVector{list,index,diverges:format!("{stop:?}")}),
            extracted:false,selection:vec![],origin:ItemOrigin::Binding{place,mode},
            mode,operand:Some(0),input:Some(id),
            destination:Recipient::Argument{slot:0,callee:"vec!".into()},
            read:g.read,source_side:true,receipt:false,components:vec![],definitions:vec![],
        },route))
    }

    fn delivery(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        if g.argument.is_some() {
            if let Some(pair) = self.assertion_delivery(g) {
                return Some(pair);
            }
        }
        if g.at == g.read
            && !g.source_side
            && !g.receipt
            && g.argument.is_none()
            && g.carried.is_none()
        {
            if let Some(pair) = self.item_loan(g.at) {
                return Some(pair);
            }
        }
        if g.at == g.read && !g.source_side && !g.receipt && g.argument == Some(0) {
            if let Some(pair) = self.formatting_argument(g.read) {
                return Some(pair);
            }
        }
        let vector = g
            .selection
            .as_ref()
            .and_then(|v| match v.as_slice() {
                [at] => Some(*at),
                _ => None,
            })
            .unwrap_or(g.at);
        if g.read != g.at && !g.receipt && self.raw.mir.steps.get(&loc(vector))?.vec_list {
            let list = self.vector_array(vector)?;
            if !self.reachable.contains(&vector) {
                return self.interrupted_vector(g,list);
            }
            let TerminatorKind::Call { destination, .. } = self.term(vector)? else {
                return None;
            };
            let mut outer = vec![];
            let mut unique = None;
            let mut intermediate = None;
            let output = if vector == g.at {
                *destination
            } else {
                // Selection in the vector ledger also records a
                // singleton producer for an unconditional later store.
                // That case needs the reverse all-path proof as well.
                if g.source_side {
                    return None;
                }
                let first = self.first_after(vector, *destination)?;
                let (slot, rv) = self.assignment(g.at)?;
                if first != g.at {
                    let Rvalue::Use(Operand::Move(tmp)) = rv else {
                        return None;
                    };
                    let (container, Rvalue::Aggregate(k, inputs)) = self.assignment(first)? else {
                        return None;
                    };
                    if g.alternative
                        || *container != *tmp
                        || self.prior(*tmp, g.at) != Some(first)
                        || self.prior(*destination, first) != Some(vector)
                    {
                        return None;
                    }
                    let i = inputs
                        .iter()
                        .position(|op| matches!(op,Operand::Move(q) if q==destination))?;
                    outer.push(self.component(k, i, inputs.len())?);
                    unique = Some(format!("{vector:?}"));
                    intermediate = Some(first);
                } else {
                    if self.prior(*destination, g.at) == Some(vector) && !g.alternative {
                        unique = Some(format!("{vector:?}"))
                    } else {
                        self.branch(vector)?;
                    }
                    match rv {
                        Rvalue::Use(Operand::Move(arg)) if arg == destination => (),
                        Rvalue::Aggregate(k, inputs) => {
                            let i = inputs
                                .iter()
                                .position(|op| matches!(op,Operand::Move(q) if q==destination))?;
                            outer.push(self.component(k, i, inputs.len())?);
                        }
                        _ => return None,
                    }
                }
                *slot
            };
            let elem = Demand {
                staged: false,
                alternative: false,
                boxed: Some(list.array),
                at: list.build,
                argument: None,
                selection: None,
                carried: None,
                index: g.index,
                row: g.row,
                read: g.read,
                operand: g.operand,
                source_side: g.source_side,
                receipt: false,
            };
            let (mut d, mut route) = self.direct_delivery(&elem)?;
            let arm = unique.is_none();
            self.vector_element(g, vector, output, outer, unique, &mut d, &mut route)?;
            if vector != g.at {
                if arm {
                    d.selection.push(vector);
                    d.selector = Some(0)
                }
                if let Some(at) = intermediate {
                    let Some(Parcel::Vector { pack, .. }) = &mut d.parcel else {
                        return None;
                    };
                    *pack = Some(format!("{at:?}"));
                    route.push(at);
                }
                route.push(g.at);
            }
            return Some((d, route));
        }
        if let Some(pair) = self.static_output(g) {
            return Some(pair);
        }
        if let Some(pair) = self.fixed_value(g) {
            return Some(pair);
        }
        if let Some(pair) = self.calculated(g) {
            return Some(pair);
        }
        let (mut d, route) = self.direct_delivery(g)?;
        if d.source_side && d.parcel.is_none() && self.writer(g.at).is_some() {
            if let Some((
                slot,
                Rvalue::Ref(
                    _,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::TwoPhaseBorrow,
                    },
                    _,
                ),
            )) = self.assignment(g.read)
            {
                if self.first_after(g.read, *slot) != Some(g.at) || route != [g.read, g.at] {
                    return None;
                }
                d.parcel = Some(Parcel::Writer {
                    activation: format!("{:?}", g.at),
                    issue: format!("{:?}", g.read),
                })
            }
        }
        // The tuple in Fn::call is the ABI of the *invocation*.
        // A tuple field there is a source argument, not a field of it.
        if d.source_side && d.parcel.is_none() {
            if let Recipient::Argument { slot: 1, .. } = &d.destination {
                let TerminatorKind::Call { func, .. } = self.term(g.at)? else {
                    return None;
                };
                if self.invocation(g.at, func)
                    && matches!(d.components.first(), Some(Component::Tuple(_)))
                {
                    let Component::Tuple(argument) = d.components.remove(0) else {
                        return None;
                    };
                    let reservation = if let Some((
                        slot,
                        Rvalue::Ref(
                            _,
                            BorrowKind::Mut {
                                kind: MutBorrowKind::TwoPhaseBorrow,
                            },
                            _,
                        ),
                    )) = self.assignment(g.read)
                    {
                        if !self.activation_in_product(g.read, *slot) {
                            return None;
                        }
                        Some(format!("{:?}", g.read))
                    } else {
                        None
                    };
                    let deref = route
                        .iter()
                        .skip_while(|a| **a != g.read)
                        .skip(1)
                        .find(|&&a| a != g.at && self.term(a).is_some())
                        .map(|a| format!("{a:?}"));
                    if deref.is_some()
                        && (reservation.is_some()
                            || !matches!(
                                d.origin,
                                ItemOrigin::Borrow {
                                    kind: LoanKind::Shared,
                                    ..
                                }
                            ))
                    {
                        return None;
                    }
                    d.parcel = Some(Parcel::Invocation {
                        argument,
                        reservation,
                        deref,
                    })
                }
            }
        }
        if d.parcel.is_none()
            && d.mode == Pass::Copy
            && !d.source_side
            && !d.receipt
            && g.read == g.at
            && !g.staged
            && !g.alternative
            && d.components.is_empty()
            && g.argument.is_none()
        {
            if let ItemOrigin::Projection { producer, .. } = &d.origin {
                if d.definitions == [*producer]
                    && self.raw.mir.steps[&loc(*producer)].for_next
                    && matches!(self.assignment(g.at),Some((out,Rvalue::Use(Operand::Copy(p)))) if
                        matches!(out.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut()) &&
                        self.reference_iteration(g.at,*p).is_some())
                {
                    d.parcel = Some(Parcel::YieldCopy)
                }
            }
        }
        // A direct return of &*f() reads the dereferenced call
        // result at the return assignment. The callee is evidence
        // about the address, not an earlier delivery of this loan.
        if !d.source_side
            && g.at == g.read
            && d.parcel.is_none()
            && matches!(&d.destination,Recipient::Binding{root,..} if root.local==RETURN_PLACE)
        {
            if let ItemOrigin::Borrow {
                producer, issue, ..
            } = &d.origin
            {
                if *issue == g.at
                    && !d.definitions.is_empty()
                    && self
                        .assignment(g.at)
                        .is_some_and(|(_, r)| matches!(r, Rvalue::Ref(..)))
                    && route
                        .iter()
                        .copied()
                        .eq(d.definitions.iter().rev().copied().chain([g.at]))
                {
                    d.parcel = Some(Parcel::ReturnBorrow {
                        producer: producer.clone(),
                        via: std::mem::take(&mut d.definitions),
                    });
                }
            }
        }
        // A reference to a temporary is produced by Ref. The
        // earlier call supplied storage, not the value being sent.
        if !d.source_side
            && d.parcel.is_none()
            && d.selection.is_empty()
            && d.definitions.len() >= 2
        {
            if let ItemOrigin::Borrow {
                producer: Some(producer),
                issue,
                ..
            } = &d.origin
            {
                let call = *d.definitions.last()?;
                let referent = *d.definitions.iter().rev().nth(1)?;
                let (slot, Rvalue::Ref(_, _, p)) = self.assignment(referent)? else {
                    return None;
                };
                if *producer == format!("{call:?}")
                    && !p.is_indirect()
                    && self.prior(*p, referent) == Some(call)
                    && slot.as_local().is_some()
                    && d.definitions.contains(issue)
                {
                    d.parcel = Some(Parcel::TemporaryLoan {
                        producer: producer.clone(),
                    });
                    d.definitions.pop();
                }
            }
        }
        if d.source_side || d.receipt {
            if let Recipient::Binding { root, .. } = &d.destination {
                if !root.projection.is_empty() {
                    if let Some(mut path) = self.field_path(g.at, root) {
                        path.append(&mut d.components);
                        d.components = path
                    }
                }
            }
            if let Some(at) = route
                .iter()
                .skip_while(|&&x| x != g.read)
                .skip(1)
                .find(|&&x| matches!(self.assignment(x), Some((_, Rvalue::Ref(..)))))
            {
                d.reborrow = Some(format!("{at:?}"))
            }
        }
        if (d.source_side || d.receipt)
            && d.parcel.is_none()
            && !d.extracted
            && !d.components.is_empty()
            && self.run(g.read, g.at).is_none()
            && g.staged
        {
            d.parcel = Some(Parcel::Pending {
                store: format!("{:?}", g.at),
            })
        }
        Some((d, route))
    }

    fn direct_delivery(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        let read = g.read;
        if !self.reachable.contains(&read) || !self.reachable.contains(&g.at) {
            return None;
        }
        if let Some(id) = &g.carried {
            return self.carried(g, id);
        }
        let mut parts = vec![];
        let mut defs = vec![];
        let mut tail = vec![read];
        let mut extracted = false;
        let (origin, mode, operand, input, destination) = if g.receipt {
            let (origin, dest) = self.from_call(read)?;
            let ty = self.category(dest.ty(self.mir, self.tcx).ty);
            let recipient =
                self.trace_recipient(g, dest, &mut parts, &mut tail, ty, &mut extracted)?;
            (origin, Pass::ByValue, None, None, recipient)
        } else if let Some((out, Rvalue::Ref(..))) = self.assignment(read) {
            if !g.source_side {
                let (_, Rvalue::Ref(_, _, p)) = self.assignment(read)? else {
                    return None;
                };
                if read == g.at && self.named(*p).is_none() && out.local != RETURN_PLACE {
                    return self.contents(read, *out, *p);
                }
            }
            let origin = self.referent(read, &mut defs, g.selection.as_deref())?;
            let (_, Rvalue::Ref(_, _, p)) = self.assignment(read)? else {
                return None;
            };
            let ty = self.category(out.ty(self.mir, self.tcx).ty);
            let recipient =
                self.trace_recipient(g, *out, &mut parts, &mut tail, ty, &mut extracted)?;
            (
                origin,
                Pass::ByValue,
                g.source_side.then_some(0),
                Some(PlaceId::new(self.tcx, *p)),
                recipient,
            )
        } else {
            let (op, operand, value) = if let Some((out, rv)) = self.assignment(read) {
                let (op, operand) = match rv {
                    Rvalue::Use(op) => (op, g.source_side.then_some(0)),
                    Rvalue::Aggregate(k, ops) => {
                        let i = g.operand?;
                        let component = if let AggregateKind::Adt(id, v, _, _, Some(f)) = **k {
                            let adt = self.tcx.adt_def(id);
                            if !adt.is_union() || i != 0 || ops.len() != 1 {
                                return None;
                            }
                            let variant = adt.variant(v);
                            Component::Field {
                                index: f.index(),
                                field: variant.fields.get(f)?.name.to_string(),
                                adt: variant.name.to_string(),
                            }
                        } else {
                            self.component(k, i, ops.len())?
                        };
                        parts.push(component);
                        (ops.iter().nth(i)?, Some(i))
                    }
                    _ => return None,
                };
                (op, operand, Some(*out))
            } else {
                let TerminatorKind::Call { args, .. } = self.term(read)? else {
                    return None;
                };
                if read != g.at {
                    return None;
                }
                let i = g.argument?;
                (&args.get(i)?.node, g.source_side.then_some(i), None)
            };
            let input = op.place().map(|p| PlaceId::new(self.tcx, p));
            let mode = if self.primitive_constant(op) {
                Pass::Copy
            } else {
                self.passing(op)?
            };
            let origin = self.from_operand(g.selection.as_deref(), op, read, &mut defs)?;
            let ty = self.category(op.ty(self.mir, self.tcx));
            let recipient = match value {
                Some(out) => {
                    self.trace_recipient(g, out, &mut parts, &mut tail, ty, &mut extracted)?
                }
                None => self.parameter_target(read, g.argument?)?,
            };
            (origin, mode, operand, input, recipient)
        };
        // Prove which definition introduces the path. Earlier
        // definitions in the backwards trace are downstream of the
        // selecting write. Each step after it must follow without a
        // switch on normal continuation, including the delivery itself.
        let (selection, selector) = if extracted
            && !parts.is_empty()
            && !g.source_side
            && !g.receipt
            && g.selection.is_some()
        {
            let [start, pack, last] = tail.as_slice() else {
                return None;
            };
            if g.selection.as_deref() != Some(&[*pack, *start]) || (*start, *last) != (read, g.at) {
                return None;
            }
            let (_, Rvalue::Use(op)) = self.assignment(*last)? else {
                return None;
            };
            let projected = op.place()?;
            self.along_arm(*pack, projected, *last)?;
            self.branch(*pack)?;
            (vec![*pack, *start], Some(0))
        } else if !g.source_side
            && !g.receipt
            && !extracted
            && !parts.is_empty()
            && tail.len() >= 2
            && g.selection.as_deref() == Some(&[tail[tail.len() - 2]])
        {
            let pack = tail[tail.len() - 2];
            if self.branch(pack).is_none() {
                self.path_union(pack)?;
            }
            let (slot, Rvalue::Aggregate(..)) = self.assignment(pack)? else {
                return None;
            };
            if self.run(read, pack).is_none()
                || tail.last() != Some(&g.at)
                || self.first_after(pack, *slot) != Some(g.at)
            {
                return None;
            }
            (vec![pack], Some(0))
        } else if let Some(choice) = &g.selection {
            if *choice != defs {
                // The selected definition of the reference and
                // its referent's producer are separate identities.
                // Keep the latter in the evidence route below.
                if !matches!(&origin,ItemOrigin::Borrow{producer:Some(call),..} if
                    defs.last().is_some_and(|x|*call==format!("{x:?}")) && choice.as_slice()==&defs[..defs.len()-1])
                {
                    return None;
                }
                defs.pop();
            }
            if g.source_side || g.receipt {
                return None;
            }
            let mut selected = None;
            for (i, &def) in defs.iter().enumerate() {
                let output = if let Some(TerminatorKind::Call { destination, .. }) = self.term(def)
                {
                    *destination
                } else {
                    self.assignment(def)?.0
                };
                let to = if i == 0 { read } else { defs[i - 1] };
                let inner=i>0 && self.assignment(to).is_some_and(|(_,r)|matches!(r,Rvalue::Use(op)
                    if op.place().is_some_and(|p|p.local==output.local && !p.projection.is_empty() &&
                        self.along_arm(def,p,to).is_some() && self.definitions.get(&p.local).is_some_and(|v| v.contains(&def)))));
                let projected=i==0 && input.as_ref().is_some_and(|p|p.local==output.local && !p.projection.is_empty()) &&
                    self.assignment(read).is_some_and(|(_,r)|matches!(r,Rvalue::Use(op) if op.place().is_some_and(|p|self.along_arm(def,p,read).is_some() && Some(PlaceId::new(self.tcx,p))==input)));
                let reborrow = self.assignment(to).is_some_and(|(_, r)| {
                    matches!(r,Rvalue::Ref(_,_,q)
                    if q.projection[..]==[ProjectionElem::Deref] && output.as_local()==Some(q.local)
                    && self.along_arm(def,output,to).is_some())
                });
                let packed=self.assignment(to).is_some_and(|(_,r)|matches!(r,Rvalue::Aggregate(_,ops)
                    if ops.iter().filter(|o|o.place()==Some(output)).count()==1 && self.crosses_choice(def,output,to).is_some()));
                if self.branch(def).is_some()
                    && (inner
                        || projected
                        || reborrow
                        || packed
                        || self.first_after(def, output) == Some(to))
                {
                    selected = Some(i);
                    break;
                }
                self.run(def, to)?;
            }
            self.run(read, g.at)?;
            (choice.clone(), Some(selected?))
        } else {
            (vec![], None)
        };
        let mut route = defs.iter().rev().copied().chain(tail).collect::<Vec<_>>();
        let mut parcel = None;
        if selector.is_some() {
            if let ItemOrigin::Borrow {
                producer: Some(call),
                issue,
                ..
            } = &origin
            {
                if defs.last().is_none_or(|def| format!("{def:?}") != *call) {
                    let (_, Rvalue::Ref(_, _, q)) = self.assignment(*issue)? else {
                        return None;
                    };
                    let producer = self.prior(*q, *issue)?;
                    if format!("{producer:?}") != *call
                        || q.is_indirect()
                        || defs.contains(&producer)
                        || defs.last() != Some(issue)
                    {
                        return None;
                    }
                    route.insert(0, producer);
                    parcel = Some(Parcel::TemporaryLoan {
                        producer: call.clone(),
                    })
                }
            }
        }
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector,
                parcel,
                extracted,
                selection,
                origin,
                mode,
                operand,
                input,
                destination,
                read,
                source_side: g.source_side,
                receipt: g.receipt,
                components: parts,
                definitions: defs,
            },
            route,
        ))
    }

    // A slot can receive its value on an initializer arm before
    // the let completes. Follow the normal continuation from this
    // write to the matching ForLet read. Joins are permitted because
    // this is a forward implication, specific to this incoming arm.
    fn before_binding(&self, at: Location, root: &PlaceId) -> Option<Location> {
        if !root.projection.is_empty() || !self.names.contains_key(&root.local) {
            return None;
        }
        let l = root.local;
        let mut cursor = at;
        for _ in 0..self.next.len() {
            cursor = *self
                .next
                .get(&cursor)?
                .iter()
                .find(|&&n| self.real_edge(cursor, n) && self.only_return(cursor, n))?;
            if cursor == at {
                return None;
            }
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                match &s.kind {
                    StatementKind::StorageDead(a) | StatementKind::StorageLive(a) if *a == l => {
                        return None
                    }
                    StatementKind::FakeRead(r)
                        if matches!(r.0, FakeReadCause::ForLet(None))
                            && r.1.as_local() == Some(l) =>
                    {
                        return Some(cursor)
                    }
                    _ => (),
                }
            }
            let step = self.raw.mir.steps.get(&loc(cursor))?;
            if step.uses.contains(&l.as_u32()) || step.defs.contains(&l.as_u32()) {
                return None;
            }
        }
        None
    }

    pub(super) fn handoffs(
        &self,
        w: &Unplaced,
        goals: &[Demand],
        accept: &dyn Fn(usize, &Proven) -> bool,
        extra: &mut marks::Extra<'_>,
        nodes: &[roxmltree::Node<'_, '_>],
        out: &mut Vec<Proven>,
    ) {
        if goals.is_empty() {
            return;
        }
        let prior = out.len();
        let mut pending = vec![];
        for g in goals {
            let Some((mut d, route)) = self.delivery(g) else {
                continue;
            };
            if g.staged && !(d.read != g.at && (d.source_side || d.receipt)) {
                let Recipient::Binding { root, .. } = &d.destination else {
                    continue;
                };
                let container = if matches!(d.parcel, Some(Parcel::Carried { .. }))
                    && !root.projection.is_empty()
                    && matches!(self.assignment(g.at),Some((p,Rvalue::Use(Operand::Move(_)))) if p.as_local()==Some(root.local))
                {
                    PlaceId::local(root.local)
                } else {
                    root.clone()
                };
                let Some(done) = self.before_binding(g.at, &container) else {
                    continue;
                };
                d.binding_read = Some(format!("{done:?}"));
            }
            if g.alternative
                && d.read != g.at
                && !d.source_side
                && !d.receipt
                && d.selector.is_none()
            {
                if self.branch(d.read) != self.branch(g.at) || self.run(d.read, g.at).is_none() {
                    continue;
                }
                if self.branch(d.read).is_none()
                    && self.completed_join(g.at).is_none()
                    && self.path_union(g.at).is_none()
                {
                    continue;
                }
                d.same_arm = true;
            }
            let body = w.base.body.def_index();
            let at = if d.source_side || d.receipt {
                d.read
            } else {
                g.at
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            let cut = if d.receipt
                || !d.source_side
                    && d.selector.is_none()
                    && matches!(d.parcel, Some(Parcel::Vector { unique: None, .. }))
            {
                Cut::AfterNormal(at)
            } else {
                Cut::At(at)
            };
            domain.witness = MarkWitness::Point(cut);
            let arm = self.branch(d.selector.map(|i| d.selection[i]).unwrap_or(at));
            let mut execution = Execution::default();
            if g.alternative {
                let point = d.selector.map(|i| d.selection[i]).unwrap_or(at);
                if let Some((binding, choice)) = self.or_binding(point) {
                    d.or_pattern = Some(binding);
                    execution.pattern_choice = choice.map(|n| (point, n));
                }
            }
            let proof = Proven {
                execution,
                node: 0,
                domain,
                fact: Fact::Handoff {
                    delivery: Box::new(d),
                },
                route,
                order: (0, 3, g.operand.or(g.argument).unwrap_or(0)),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                context: vec![cut],
                evidence: String::new(),
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            };
            let mut proof = proof;
            self.qualify_paths(std::slice::from_mut(&mut proof));
            if proof.cue.is_none() && (g.alternative || g.selection.is_some()) {
                // A path can be fully identified without having short
                // student names for every test in its conjunction.
                if let Some((split, leg)) = arm {
                    if let Some(mut route) = self.prerequisites(split) {
                        route.push((split, leg));
                        if route.iter().all(|&(x, y)| self.real_edge(x, y)) {
                            proof.cue = Some(Cue::Route {
                                choices: route
                                    .into_iter()
                                    .map(|(x, y)| (format!("{x:?}"), format!("{y:?}")))
                                    .collect(),
                            })
                        }
                    }
                }
            }
            if proof.cue.is_none() && (g.alternative || g.selection.is_some()) {
                let Fact::Handoff { delivery: d } = &proof.fact else {
                    unreachable!()
                };
                let target = d.selector.map(|i| d.selection[i]).unwrap_or(at);
                proof.cue = self.path_union(target).or_else(|| {
                    if d.selector.is_none()
                        && (d.read == g.at || d.same_arm)
                        && arm.is_none()
                        && !d.source_side
                        && !d.receipt
                    {
                        self.completed_join(target)
                    } else {
                        None
                    }
                });
            }
            if !accept(g.index, &proof) {
                continue;
            }
            let Fact::Handoff { delivery: d } = &proof.fact else {
                unreachable!()
            };
            let (role, label, subject) = match (&d.origin, &d.destination) {
                (ItemOrigin::Call { callee, .. }, _) if d.receipt => ("fn", callee.as_str(), None),
                (
                    ItemOrigin::Binding { place, .. } | ItemOrigin::Borrow { source: place, .. },
                    _,
                ) if d.source_side => ("dot", place.name.as_str(), Some(&place.id)),
                (_, Recipient::Binding { dest, .. }) => ("dot", dest.name.as_str(), Some(&dest.id)),
                (_, Recipient::Argument { callee, .. }) => ("fn", callee.as_str(), None),
            };
            let existing = out[..prior].iter().find(|p| {
                if p.delivery() != Some(at) || p.arm != arm || p.capture.is_some() {
                    return false;
                }
                let Some(n) = nodes.get(p.node) else {
                    return false;
                };
                if n.attribute("data-rv-kind") != Some(role) {
                    return false;
                }
                match (&p.fact, subject) {
                    (Fact::Store { dest, .. } | Fact::WriteThrough { dest, .. }, Some(id)) => {
                        dest.id == *id && !g.source_side
                    }
                    (Fact::Copy { source, .. } | Fact::Move { source, .. }, Some(id)) => {
                        source.id == *id && g.source_side
                    }
                    (Fact::Result { .. }, None) => true,
                    _ => false,
                }
            });
            let row = if role == "dot" && !g.source_side && !g.receipt {
                g.row.max(self.written_row(at))
            } else if g.row == 0 {
                self.tcx.row_of(self.mir.source_info(at).span).0
            } else {
                g.row
            };
            let Some(node) = existing
                .map(|p| p.node)
                .or_else(|| extra.reserve(body, at, row, role, "delivery", label.to_owned()))
            else {
                continue;
            };
            let mut proof = proof;
            proof.node = node;
            // Allocation numbers are invocation-local. Preserve the
            // compiler-checked static identity across independent runs.
            proof.evidence = proof
                .route
                .iter()
                .map(|&x| {
                    if let Fact::Handoff { delivery } = &proof.fact {
                        if let Some(Parcel::Static { item, address, .. }) = &delivery.parcel {
                            if proof.route.first() == Some(&x) {
                                return format!(
                                    "{x:?} {:?} = address of static {item}",
                                    address.local
                                );
                            }
                        }
                    }
                    format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt)
                })
                .collect::<Vec<_>>()
                .join(" → ");
            pending.push(proof);
        }

        out.extend(pending)
    }
}
