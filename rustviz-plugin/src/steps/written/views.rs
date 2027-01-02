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
            None => self.borrowed_argument(e),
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
        let text = view == View::Text;
        if text
            && self.string_slice(e)
            && !matches!(e.kind,E::AddrOf(_,_,x) if self.produced(x) || matches!(x.kind,E::Unary(..)))
        {
            return self.expr_in(e, Some(Use::Argument)).map(Some);
        }
        let converted = |value: Expr| {
            Some(if text {
                Expr {
                    site: value.site,
                    ungrouped: value.ungrouped,
                    ty: Kind::STR,
                    form: Form::Slice(Box::new(value)),
                }
            } else {
                value
            })
        };
        if !text && views.insert(index, view).is_some() {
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
        if let E::AddrOf(hir::BorrowKind::Ref, m, x) = e.kind {
            source(tcx, e.hir_id, e.span)?;
            if mutable && !m.is_mut()
                || self.types.expr_ty(x) != owner
                || !self.types.expr_adjustments(x).is_empty()
            {
                return Err(bad);
            }
            return self
                .argument_address(e, m, x, m.is_mut().then_some(mode), ty)
                .map(converted);
        }
        if matches!(e.kind, E::Index(..)) && mode == BorrowKind::Shared && raw == owner {
            return self.indexed_place(e).map(converted);
        }
        if self.produced(e) {
            return self.lend_temporary(e, ty, mode, None).map(converted);
        }
        source(tcx, e.hir_id, e.span)?;
        let p = match e.kind {
            E::Unary(hir::UnOp::Deref, _) => self.dereference(e, mutable)?,
            _ => self.local(e)?,
        };
        let access = Access {
            kind: mode,
            through: self.bindings[p.slot].ty.is_reference(),
        };
        self.lent_as(e, p, access, None, ty).map(converted)
    }
}
