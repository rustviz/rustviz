//! A whole or an address of a whole can supply a view of its contents
//! for exactly one call. Keep the original address in the history.
use super::*;
use rustc_middle::ty::adjustment::{
    Adjust, Adjustment as Step, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};
use rustc_span::sym;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn argument(
        &mut self,
        e: &hir::Expr<'tcx>,
        i: usize,
        views: &mut Views,
    ) -> Check<Expr> {
        if let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, x) = e.kind {
            if self.types.expr_ty(x).is_ref() {
                return self.pointer_argument(e, x, i, views);
            }
        }
        match self.view(e, None, i, views)? {
            Some(input) => Ok(input),
            None => self.expr(e, Use::Argument),
        }
    }

    pub(super) fn view(
        &mut self,
        e: &hir::Expr<'tcx>,
        receiver: Option<Ty<'tcx>>,
        index: usize,
        views: &mut Views,
    ) -> Check<Option<Expr>> {
        let bad = (Adjustment, e.span);
        let [prefix @ .., Step {
            kind: Adjust::Deref(DerefAdjustKind::Overloaded(deref)),
            target: place,
        }, Step {
            kind: Adjust::Borrow(AutoBorrow::Ref(m)),
            target,
        }] = self.types.expr_adjustments(e)
        else {
            return Ok(None);
        };
        let mutable = match m {
            AutoBorrowMutability::Not => false,
            AutoBorrowMutability::Mut {
                allow_two_phase_borrow: AllowTwoPhase::Yes,
            } => true,
            _ => return Err(bad),
        };
        if mutable != deref.mutbl.is_mut()
            || !matches!(target.kind(),ty::Ref(_, t, q) if t == place && q.is_mut()==mutable)
            || receiver.is_some_and(|t| t != *place)
        {
            return Err(bad);
        }
        let raw = self.types.expr_ty(e);
        let owner = match (*raw.kind(), prefix) {
            (
                ty::Ref(_, base, q),
                [Step {
                    kind: Adjust::Deref(DerefAdjustKind::Builtin),
                    target: t,
                }],
            ) if base == *t && (!mutable || q.is_mut()) => base,
            (_, []) if receiver.is_some() && !raw.is_ref() => raw,
            _ => return Err(bad),
        };
        let tcx = self.cx;
        let ty::Adt(adt, args) = *owner.kind() else {
            return Err(bad);
        };
        let view = match *place.kind() {
            ty::Str if !mutable && Some(adt.did()) == tcx.lang_items().string() => View::Text,
            ty::Slice(item)
                if tcx.is_diagnostic_item(sym::Vec, adt.did()) && args.type_at(0) == item =>
            {
                if mutable {
                    View::MutableSlice
                } else {
                    View::Slice
                }
            }
            _ => return Err(bad),
        };
        if views.insert(index, view).is_some() {
            return Err(bad);
        }
        let Kind::Value(t) = kind(tcx, self.file, self.types.hir_owner.def_id, owner, e.span)?
        else {
            return Err(bad);
        };
        // DerefMut borrows the owner immediately. The reservation is
        // a later instruction on *its returned pointer*.
        let (ty, mode) = if mutable {
            (Kind::Mutable(t), BorrowKind::Mutable)
        } else {
            (Kind::Shared(t), BorrowKind::Shared)
        };
        let base = if let E::AddrOf(hir::BorrowKind::Ref, m, x) = e.kind {
            source(tcx, e.hir_id, e.span)?;
            if m.is_mut()
                || mutable
                || self.types.expr_ty(x) != owner
                || !self.types.expr_adjustments(x).is_empty()
            {
                return Err(bad);
            }
            x
        } else {
            e
        };
        if base.span.from_expansion()
            || matches!(base.kind, E::Call(..) | E::MethodCall(..) | E::Binary(..))
        {
            return self.lend_temporary(base, ty, mode).map(Some);
        }
        source(tcx, base.hir_id, base.span)?;
        let p = match base.kind {
            E::Unary(hir::UnOp::Deref, _) => self.dereference(base, mutable)?,
            _ => self.local(base)?,
        };
        let access = Access {
            kind: mode,
            through: self.bindings[p.slot].ty.is_reference(),
        };
        self.lent_as(e, p, access, None, ty).map(Some)
    }
}
