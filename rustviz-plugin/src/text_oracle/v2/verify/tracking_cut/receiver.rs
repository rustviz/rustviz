use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Unsize keeps the array as the source of the loan. The eventual
    // callee receives a slice, so follow both typed operands.
    pub(super) fn temporary_method(&self, maker: Location, issue: Location) -> Option<Bound> {
        let (r, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(issue)? else {
            return None;
        };
        let use_at = self.consumer(issue, *r)?;
        let mut route = vec![maker, issue];
        let (slot, call) = if let Some((
            pass,
            Rvalue::Cast(
                CastKind::PointerCoercion(
                    ty::adjustment::PointerCoercion::Unsize,
                    CoercionSource::Implicit,
                ),
                Operand::Move(input),
                ty,
            ),
        )) = self.assignment(use_at)
        {
            let ty::Array(item, _) = source.ty(self.mir, self.tcx).ty.kind() else {
                return None;
            };
            if input != r
                || !matches!(ty.kind(),ty::Ref(_,slice,Mutability::Not)
                if matches!(slice.kind(),ty::Slice(element) if element==item))
                || self.mir.source_info(use_at).span != self.mir.source_info(issue).span
            {
                return None;
            }
            route.push(use_at);
            (pass, self.consumer(use_at, *pass)?)
        } else {
            // The written macro result is the String, not any of the
            // formatter's internal slots.
            if !matches!(self.store_origin(maker)?, StoreOrigin::Formatted { .. }) {
                return None;
            }
            (r, use_at)
        };
        let TerminatorKind::Call {
            func,
            args,
            target: Some(normal),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        let span = self.mir.source_info(issue).span;
        let full = self.mir.source_info(call).span;
        if !self.tcx.opt_associated_item(id)?.is_method()
            || args.len() != 1
            || !matches!(args[0].node,Operand::Move(q) if q==*slot)
            || args[0].span != span
            || self.mir.source_info(maker).span != span
            || full.from_expansion()
            || !full.contains(span.source_callsite())
            || full.lo() != span.source_callsite().lo()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
        {
            return None;
        }
        let callee = self.tcx.opt_item_name(id)?.to_string();
        let after = normal.start_location();
        route.extend([call, after]);
        let view = View::Call {
            callee,
            subject: Subject::Temporary,
            position: None,
        };
        Some(Bound::new(
            view,
            self.tracking_end(issue, call, after)?,
            route,
        ))
    }

    // The receiver is the payload extracted on this ?'s Continue
    // edge. The arrow is for the replacement returned by the method.
    pub(super) fn question_borrow(
        &self,
        call: Location,
        after: Location,
        name: &str,
    ) -> Option<Bound> {
        let TerminatorKind::Call {
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let slot = arg.node.place()?;
        let issue = self.prior(slot, call)?;
        let (_, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(issue)? else {
            return None;
        };
        let (maker, origin) = self.tracking_temp(source.as_local()?)?;
        let (dest, Rvalue::Use(input)) = self.assignment(maker)? else {
            return None;
        };
        let payload = input.place()?;
        let site = self.mir.source_info(issue).span;
        let full = self.mir.source_info(call).span;
        if origin != issue
            || dest != source
            || !self.question_slots.contains(&payload.as_local()?)
            || self.activation_method(issue, call)?.method != name
            || site.from_expansion()
            || site != arg.span
            || !full.contains(site)
            || site.lo() != full.lo()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
        {
            return None;
        }
        let (_, mut route) = self.desugared_item(payload, maker)?;
        route.extend([maker, issue, call, after]);
        let view = View::Call {
            callee: name.to_owned(),
            subject: Subject::Question,
            position: None,
        };
        Some(Bound::new(
            view,
            self.tracking_end(issue, call, after)?,
            route,
        ))
    }

    pub(super) fn comparison_borrows(
        &self,
        call: Location,
        after: Location,
        name: &str,
    ) -> Option<Bound> {
        let TerminatorKind::Call {
            func,
            args,
            call_source: CallSource::OverloadedOperator,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        let full = self.mir.source_info(call).span;
        if self.tcx.trait_of_assoc(id)? != self.tcx.lang_items().eq_trait()?
            || self.tcx.item_name(id).as_str() != name
            || !matches!(name, "eq" | "ne")
            || full.from_expansion()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
            || args.len() != 2
            || args[0].span.hi() >= args[1].span.lo()
        {
            return None;
        }
        let mut route = vec![];
        let mut loans = vec![];
        for arg in args {
            let Operand::Move(p) = arg.node else {
                return None;
            };
            let issue = self.prior(p, call)?;
            let (_, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(issue)? else {
                return None;
            };
            let (maker, origin) = self.tracking_temp(q.as_local()?)?;
            if origin != issue
                || self.consumer(issue, p) != Some(call)
                || !matches!(q.ty(self.mir, self.tcx).ty.kind(),ty::Tuple(parts) if !parts.is_empty())
                || self.mir.source_info(issue).span != arg.span
                || arg.span.from_expansion()
                || self.mir.source_info(maker).span != arg.span
                || !full.contains(arg.span)
            {
                return None;
            }
            route.extend([maker, issue]);
            loans.push(self.tracking_end(issue, call, after)?);
        }
        if loans[0].source == loans[1].source {
            return None;
        }
        route.extend([call, after]);
        let view = View::Call {
            callee: name.to_owned(),
            subject: Subject::Tuples,
            position: None,
        };
        Some(Bound {
            view,
            loans,
            route,
            activation: None,
        })
    }
}
