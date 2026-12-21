//! Join construction to a specific holder by its MIR operands. Verify
//! each intermediate place and normal edge before naming the route.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Identical call names on a nested expression normally make a
    // caption ambiguous. A direct Box::new feeding a second Box::new
    // has a uniquely identifiable *inner* call on this run.
    pub(super) fn enclosing_box(&self, md: &MoveData<'tcx>, inner: Location) -> Option<Location> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(next),
            ..
        } = self.term(inner)?
        else {
            return None;
        };
        let new = self.tcx.get_diagnostic_item(rustc_span::sym::box_new)?;
        if func.const_fn_def()?.0 != new || !self.real_edge(inner, next.start_location()) {
            return None;
        }
        let outer = self.consumer(inner, *destination)?;
        let TerminatorKind::Call {
            func,
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(outer)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let (slot, origin) = self.prior_member(md, outer, &arg.node)?;
        if func.const_fn_def()?.0 != new
            || origin != inner
            || slot != *destination
            || self.mir.source_info(outer).span.from_expansion()
        {
            return None;
        }
        self.run(inner, outer)?;
        Some(outer)
    }

    pub(in super::super) fn loop_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Store {
            dest,
            iterator: true,
            origin: None,
            stored: None,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let (iter, Rvalue::Use(input)) = self.assignment(at)? else {
            return None;
        };
        if !self.iterators.contains(&iter.as_local()?) || PlaceId::new(self.tcx, *iter) != dest.id {
            return None;
        }
        let (product, call) = self.prior_member(md, at, input)?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(next),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        if product != *destination
            || !self.real_edge(call, next.start_location())
            || !self
                .mir
                .source_info(call)
                .span
                .is_desugaring(rustc_span::DesugaringKind::ForLoop)
            || !self.tcx.is_lang_item(
                func.const_fn_def()?.0,
                rustc_hir::LangItem::IntoIterIntoIter,
            )
        {
            return None;
        }
        let (vector, make) = self.prior_member(md, call, &arg.node)?;
        let StoreOrigin::Vector { normal, .. } = self.store_origin(make)? else {
            return None;
        };
        if !self.real_edge(make, normal) || self.consumer(make, vector) != Some(call) {
            return None;
        }
        self.run(make, at)?;
        let list = self.vector_array(make)?;
        self.run(list.build, make)?;
        let mut m = Members {
            home: Home::Vector { only_input: true },
            moves: vec![],
        };
        self.members_at(md, at, list.build, vec![], true, &mut m);
        let (Detail::Members(m), evidence) = m.finish(at)? else {
            return None;
        };
        let [a, b] = &m.moves[..] else { return None };
        let (
            Source::Constructor(first),
            Source::Constructor(second),
            [Component::Array {
                index: 0,
                length: 2,
            }],
            [Component::Array {
                index: 1,
                length: 2,
            }],
        ) = (&a.source, &b.source, &a.into[..], &b.into[..])
        else {
            return None;
        };
        Some((Detail::LoopInput{first:first.clone(),second:second.clone()},
            format!("{evidence} vec! {make:?} {vector:?} -> IntoIterator {call:?} {product:?} -> {iter:?} at {at:?}")))
    }

    // The argument owns a reference, never the temporary enum. Follow
    // the adjacent shared reborrow and require the very same slot.
    pub(in super::super) fn referenced_variant(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Result {
            via: ResultPath::Whole,
            callee,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(call, to) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            args,
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        if p.route() != [call]
            || !self.real_edge(call, to)
            || self.mir.source_info(call).span.from_expansion()
            || self.invocation(call, func)
            || self
                .tcx
                .opt_associated_item(func.const_fn_def()?.0)
                .is_some_and(|m| m.is_method())
        {
            return None;
        }
        let arg = arg.node.place()?;
        let ty::Ref(_, inner, m) = *arg.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if m.is_mut() || !inner.ty_adt_def()?.is_enum() {
            return None;
        }
        let reborrow = self.prior(arg, call)?;
        let (out, Rvalue::Ref(_, BorrowKind::Shared, target)) = self.assignment(reborrow)? else {
            return None;
        };
        if *out != arg
            || target.projection[..] != [ProjectionElem::Deref]
            || self.consumer(reborrow, arg) != Some(call)
        {
            return None;
        }
        let ptr = Place::from(target.local);
        let issue = self.prior(ptr, reborrow)?;
        let (out, Rvalue::Ref(_, BorrowKind::Shared, root)) = self.assignment(issue)? else {
            return None;
        };
        if out != &ptr || root.as_local().is_none() || self.run(issue, reborrow)? != 1 {
            return None;
        }
        let make = self.prior(*root, issue)?;
        let (out, Rvalue::Aggregate(kind, fields)) = self.assignment(make)? else {
            return None;
        };
        if out != root
            || fields.len() != 2
            || [make, issue, reborrow]
                .iter()
                .any(|q| self.mir.source_info(*q).span.from_expansion())
        {
            return None;
        }
        self.run(make, call)?;
        let mut steps=fields.iter().enumerate().filter_map(|(i,op)| {
            let (slot,def)=self.prior_member(md,make,op)?;
            if self.consumer(def,slot)!=Some(make) {return None}
            self.run(def,make)?;
            let Source::Constructor(from)=self.written_constructor(def)? else{return None};
            let Component::Variant{variant_name,field,..}=self.component(kind,i,fields.len())? else{return None};
            if field!=i.to_string() {return None}
            let field=if i==0 {"the first field"}else{"the second field"};
            Some((Detail::ReferencedVariant{from,variant:variant_name,field:field.into(),callee:callee.clone()},
                format!("{def:?} {slot:?} -> {make:?} operand {i} of {root:?}, shared {issue:?} {ptr:?} -> {reborrow:?} {arg:?} -> {call:?}")))
        });
        let only = steps.next()?;
        steps.next().is_none().then_some(only)
    }
}
