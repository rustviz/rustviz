//! A shared reference to a fixed array can be coerced to a slice
//! reference before an inherent method takes it. Track both reference
//! temporaries separately. The lifetime of the original borrow is
//! proved independently. For instance, iter can return a live iterator.
use super::*;
use rustc_hir::def_id::DefId;

pub(super) struct SliceCall<'tcx> {
    pub array: Place<'tcx>,
    input: Place<'tcx>,
    result: Place<'tcx>,
    pub method: DefId,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn slice_call(&self, issue: Location) -> Option<SliceCall<'tcx>> {
        let (input, Rvalue::Ref(_, BorrowKind::Shared, array)) = self.assignment(issue)? else {
            return None;
        };
        let ty::Array(element, _) = *array.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !self.reachable.contains(&issue)
            || !matches!(array.projection.as_slice(), [] | [ProjectionElem::Index(_)])
            || self.exposed.contains(&input.local)
        {
            return None;
        }
        let cast = self.consumer(issue, *input)?;
        let (
            result,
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
        let ty::Ref(_, slice, Mutability::Not) = *target.kind() else {
            return None;
        };
        let ty::Slice(inner) = *slice.kind() else {
            return None;
        };
        if ptr != input
            || self.exposed.contains(&result.local)
            || self.tcx.erase_and_anonymize_regions(element)
                != self.tcx.erase_and_anonymize_regions(inner)
        {
            return None;
        }
        let call = self.consumer(cast, *result)?;
        let TerminatorKind::Call {
            call_source: CallSource::Normal,
            func,
            args,
            target: Some(next),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [receiver] = args.as_ref() else {
            return None;
        };
        let method = func.const_fn_def()?.0;
        let operand = receiver.span;
        let site = self.mir.source_info(call).span;
        if !matches!(receiver.node, Operand::Move(p) if p == *result)
            || !self.real_edge(call, next.start_location())
            || !self.tcx.opt_associated_item(method)?.is_method()
            || self.tcx.trait_of_assoc(method).is_some()
            || method.krate != self.tcx.lang_items().sized_trait()?.krate
            || operand.from_expansion()
            || operand.is_dummy()
            || site.from_expansion()
            || !site.contains(operand)
            || site.lo() != operand.lo()
            || self.mir.source_info(issue).span != operand
            || self.mir.source_info(cast).span != operand
        {
            return None;
        }
        Some(SliceCall {
            array: *array,
            input: *input,
            result: *result,
            method,
        })
    }

    pub(super) fn array_adjustment(&self, p: &Proven) -> Option<Adjustment> {
        let Fact::Borrow {
            loan,
            to: None,
            usage: None,
            formatting: None,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        if loan.kind != LoanKind::Shared
            || loan.via.is_some()
            || loan.receiver.is_some()
            || loan.reborrow_through.is_some()
            || loan.issue != format!("{at:?}")
            || loan.index != Some(*self.issues.get(&at)?)
            || p.capture.is_some()
        {
            return None;
        }
        let call = self.slice_call(at)?;
        let (_, data) = self.bwf.borrow_set.location_map().get_index(loan.index?)?;
        if data.borrowed_place() != call.array
            || data.assigned_place() != call.input
            || data.region().as_u32() != loan.region
            || self.named(call.array)? != loan.source
        {
            return None;
        }
        if let [ProjectionElem::Index(index)] = call.array.projection.as_slice() {
            let key = self.index_local(*index, at)?;
            let root = self.names.get(&call.array.local)?;
            if loan.source.name != format!("{root}[{key}]") {
                return None;
            }
        }
        Some(Adjustment {
            input: PlaceId::new(self.tcx, call.input),
            result: PlaceId::new(self.tcx, call.result),
            standard: true,
            slice_owner: Some(loan.source.clone()),
        })
    }
}
