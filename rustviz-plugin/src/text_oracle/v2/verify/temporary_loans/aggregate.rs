//! The creation dot can identify an unnamed aggregate before its
//! borrow. A Drop by itself is too late to carry that explanation.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn aggregate_receipt<'p>(&self, p: &'p Proven) -> Option<(&'p Named, Location)> {
        let Fact::Store {
            dest,
            origin: Some(origin @ StoreOrigin::Aggregate { expanded: None, .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let (place, value @ Rvalue::Aggregate(..)) = self.assignment(at)? else {
            return None;
        };
        let local = place.as_local()?;
        let span = self.mir.source_info(at).span;
        (local.index() > self.mir.arg_count
            && !self.mir.local_decls[local].is_user_variable()
            && !self.raw.mir.names.contains_key(&local.as_u32())
            && self.definitions.get(&local)?.as_slice() == [at]
            && dest.ty == Category::Value
            && dest.id == PlaceId::local(local)
            && self.construction(value).as_ref() == Some(origin)
            && !span.from_expansion()
            && !span.is_dummy())
        .then_some((dest, at))
    }

    // A slice method can borrow the whole array. Check the unsizing
    // adjustment instead of equating the reference and slice locals.
    pub(super) fn slice_limit(&self, p: &Proven) -> Option<Interval> {
        let (dest, producer) = self.aggregate_receipt(p)?;
        let (k, issue) = self.temporary_issue(dest.id.local)?;
        let b = self.bwf.borrow_set.location_map().get(&issue)?;
        if !self.mir.local_decls[dest.id.local].ty.is_array()
            || b.kind() != BorrowKind::Shared
            || b.activation_location() != TwoPhaseActivation::NotTwoPhase
        {
            return None;
        }
        self.straight(producer, issue)?;
        let coercion = self.consumer(issue, b.assigned_place())?;
        let (
            slot,
            Rvalue::Cast(
                CastKind::PointerCoercion(
                    ty::adjustment::PointerCoercion::Unsize,
                    CoercionSource::Implicit,
                ),
                Operand::Move(ptr),
                target,
            ),
        ) = self.assignment(coercion)?
        else {
            return None;
        };
        if *ptr != b.assigned_place()
            || !matches!(target.kind(), ty::Ref(_, slice, Mutability::Not) if slice.is_slice())
        {
            return None;
        }
        let from = self.consumer(coercion, *slot)?;
        let TerminatorKind::Call {
            args,
            func,
            target: Some(bb),
            call_source: CallSource::Normal,
            ..
        } = self.term(from)?
        else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        let span = self.mir.source_info(producer).span;
        let outer = self.mir.source_info(from).span;
        if !self.tcx.opt_associated_item(id)?.is_method()
            || !matches!(args.first()?.node,Operand::Move(q) if q==*slot)
            || args.first()?.span != span
            || self.mir.source_info(issue).span != span
            || self.mir.source_info(coercion).span != span
            || outer.from_expansion()
            || !outer.contains(span)
            || outer.lo() != span.lo()
            || self.tcx.row_of(span) != self.tcx.row_of(outer.shrink_to_hi())
        {
            return None;
        }
        let loan = Loan {
            source: dest.clone(),
            kind: LoanKind::Shared,
            issue: format!("{issue:?}"),
            index: Some(k),
            region: b.region().as_u32(),
            receiver: None,
            reborrow_through: None,
            needs_mut: None,
            via: None,
        };
        let to = bb.start_location();
        self.ends(issue, &loan, from, to).then_some(Interval {
            issue,
            loan,
            from,
            to,
            limit: Limit::Receiver {
                producer,
                receiver: PlaceId::new(self.tcx, *slot),
                method: self.tcx.opt_item_name(id)?.to_string(),
                on: ReceiverOn::Slice { coercion },
            },
        })
    }

    // Work back from the receiver move and check the actual types
    // and assignments, including the specific region rustc inferred.
    pub(super) fn check_slice_limit(
        &self,
        p: &Proven,
        h: &Interval,
        producer: Location,
        coercion: Location,
        receiver: &PlaceId,
        method: &str,
    ) -> Option<()> {
        let (dest, at) = self.aggregate_receipt(p)?;
        let TerminatorKind::Call {
            args,
            func,
            target: Some(bb),
            call_source: CallSource::Normal,
            ..
        } = self.term(h.from)?
        else {
            return None;
        };
        let Operand::Move(slot) = args.first()?.node else {
            return None;
        };
        let cast = self.prior(slot, h.from)?;
        let (
            adjusted,
            Rvalue::Cast(
                CastKind::PointerCoercion(
                    ty::adjustment::PointerCoercion::Unsize,
                    CoercionSource::Implicit,
                ),
                Operand::Move(ptr),
                target,
            ),
        ) = self.assignment(cast)?
        else {
            return None;
        };
        let issue = self.prior(*ptr, cast)?;
        let (address, Rvalue::Ref(r, BorrowKind::Shared, source)) = self.assignment(issue)? else {
            return None;
        };
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        let ty::Array(element, _) = source.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let ty::Ref(_, inner, Mutability::Not) = target.kind() else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        let span = self.mir.source_info(at).span;
        let outer = self.mir.source_info(h.from).span;
        (at == producer
            && self.run(at, issue).is_some()
            && self.run(issue, cast).is_some()
            && self.run(cast, h.from).is_some()
            && h.issue == issue
            && h.loan.kind == LoanKind::Shared
            && h.loan.region == region.as_u32()
            && h.loan.source == *dest
            && source.as_local() == Some(dest.id.local)
            && address == ptr
            && coercion == cast
            && *adjusted == slot
            && *receiver == PlaceId::new(self.tcx, slot)
            // rustc can assign different region variables to the
            // cast and its destination. Compare their type shapes.
            // The exact index and region belong to the original &.
            && self.tcx.erase_and_anonymize_regions(slot.ty(self.mir, self.tcx).ty)
                == self.tcx.erase_and_anonymize_regions(*target)
            && matches!(inner.kind(), ty::Slice(t) if self.tcx.erase_and_anonymize_regions(*t)
                == self.tcx.erase_and_anonymize_regions(*element))
            && self.tcx.opt_associated_item(id)?.is_method()
            && self.tcx.opt_item_name(id)?.as_str() == method
            && self.mir.source_info(issue).span == span
            && self.mir.source_info(cast).span == span
            && span == args.first()?.span
            && !outer.from_expansion()
            && outer.contains(span)
            && outer.lo() == span.lo()
            && bb.start_location() == h.to)
            .then_some(())
    }
}
