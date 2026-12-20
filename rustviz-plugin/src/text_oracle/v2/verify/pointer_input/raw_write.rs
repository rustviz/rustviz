//! An unnamed raw address may be the destination of the very next
//! assignment. This says which dereference is written, never which
//! earlier binding the reference currently points into.
use super::*;
use rustc_hir::{ExprKind, UnOp};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Write {
    #[serde(serialize_with = "location")]
    address: Location,
    raw: PlaceId,
    #[serde(serialize_with = "location")]
    store: Location,
    pub through: Named,
    pub source: Named,
    #[serde(serialize_with = "location")]
    issue: Location,
    loan: usize,
    #[serde(serialize_with = "location")]
    reborrow: Location,
    reference: PlaceId,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn raw_write(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<Write> {
        let Fact::DirectLimit {
            holder,
            limit: ReferenceLimitKind::Current,
            exposed: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(address)) = p.domain.witness else {
            return None;
        };
        let (raw, Rvalue::RawPtr(RawPtrKind::Mut, src)) = self.assignment(address)? else {
            return None;
        };
        let local = raw.as_local()?;
        let store = address.successor_within_block();
        if src.projection.as_slice() != [ProjectionElem::Deref]
            || holder.id != PlaceId::local(src.local)
            || holder.ty != Category::MutRef
            || !self.independent_slot(local)
            || !self.real_edge(address, store)
            || self.definitions.get(&local)?.as_slice() != [address]
            || self.names.contains_key(&local)
            || self.mir.local_decls[local].is_user_variable()
        {
            return None;
        }
        let (dest, Rvalue::Use(Operand::Move(value))) = self.assignment(store)? else {
            return None;
        };
        if dest.local != local
            || dest.projection.as_slice() != [ProjectionElem::Deref]
            || md.loc_map[store]
                .iter()
                .filter(|&&i| md.move_paths[md.moves[i].path].place == *value)
                .count()
                != 1
        {
            return None;
        }
        // The RHS is a shared reborrow from a fresh &place, staged
        // before evaluating the LHS. Follow both pointer values.
        let reborrow = self.prior_value(*value, store, true)?;
        let (temp, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(reborrow)? else {
            return None;
        };
        if *temp != *value
            || from.projection.as_slice() != [ProjectionElem::Deref]
            || self.run(reborrow, address)? == 0
        {
            return None;
        }
        let input = Place::from(from.local);
        let issue = self.prior_value(input, reborrow, true)?;
        let (ref_slot, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(issue)? else {
            return None;
        };
        let loan = *self.issues.get(&issue)?;
        let (&start, bd) = self.bwf.borrow_set.location_map().get_index(loan)?;
        if start != issue
            || *ref_slot != input
            || bd.assigned_place() != input
            || bd.kind() != BorrowKind::Shared
            || bd.borrowed_place() != *place
            || place.as_local().is_none()
            || issue.successor_within_block() != reborrow
        {
            return None;
        }
        let source = self.named(*place)?;
        let raw_expr = self.written_pointer(address)?;
        let rhs = self.written_pointer(issue)?;
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Raw, Mutability::Mut, deref) = raw_expr.kind
        else {
            return None;
        };
        let ExprKind::Unary(UnOp::Deref, base) = deref.kind else {
            return None;
        };
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, Mutability::Not, inner) = rhs.kind else {
            return None;
        };
        let whole = self.mir.source_info(store).span;
        if whole.from_expansion()
            || !whole.contains(raw_expr.span)
            || !whole.contains(rhs.span)
            || !rhs.span.source_equal(self.mir.source_info(reborrow).span)
            || self.pointer_spelling(base.span)? != holder.name
            || self.pointer_spelling(inner.span)? != source.name
        {
            return None;
        }
        Some(Write {
            address,
            raw: PlaceId::local(local),
            store,
            through: holder.clone(),
            source,
            issue,
            loan,
            reborrow,
            reference: PlaceId::new(self.tcx, *value),
        })
    }
}
