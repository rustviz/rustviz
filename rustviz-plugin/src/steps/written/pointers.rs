//! A pointer lent to a comparison keeps its own supplier type.
//! The extra shared address is local to this argument.
use super::*;
use rustc_middle::ty::adjustment::{
    Adjust, Adjustment as Step, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn compared(
        &mut self,
        e: &hir::Expr<'tcx>,
        expected: Ty<'tcx>,
        i: usize,
        views: &mut Views,
    ) -> Check<Expr> {
        if expected.is_ref() {
            if expected != self.types.expr_ty(e) {
                return Err((Adjustment, e.span));
            }
            return self.pointer_argument(e, e, i, views);
        }
        let arg = self.receiver(e, expected)?;
        if !matches!(arg.ty, Kind::Shared(_)) {
            return Err((Adjustment, e.span));
        }
        Ok(arg)
    }

    pub(super) fn pointer_argument(
        &mut self,
        e: &hir::Expr<'tcx>,
        x: &hir::Expr<'tcx>,
        i: usize,
        views: &mut Views,
    ) -> Check<Expr> {
        source(self.cx, e.hir_id, e.span)?;
        let raw = self.types.expr_ty(x);
        let adjusted = self.types.expr_ty_adjusted(e);
        let bad = (Adjustment, e.span);
        if !matches!(*adjusted.kind(),ty::Ref(_,p,m) if !m.is_mut() && p==raw) {
            return Err(bad);
        }
        let implicit = e.hir_id == x.hir_id;
        let reborrow = match self.types.expr_adjustments(e) {
            [Step {
                kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
                ..
            }] if implicit => None,
            [Step {
                kind: Adjust::Deref(DerefAdjustKind::Builtin),
                target,
            }, Step {
                kind: Adjust::Borrow(AutoBorrow::Ref(m)),
                target: again,
            }, Step {
                kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
                ..
            }] if implicit
                && *again == raw
                && matches!(*raw.kind(),ty::Ref(_,p,_) if p==*target) =>
            {
                Some(match m {
                    AutoBorrowMutability::Not => BorrowKind::Shared,
                    AutoBorrowMutability::Mut {
                        allow_two_phase_borrow: AllowTwoPhase::No,
                    } => BorrowKind::Mutable,
                    _ => return Err(bad),
                })
            }
            [Step {
                kind: Adjust::Deref(DerefAdjustKind::Builtin),
                target,
            }, Step {
                kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
                ..
            }] if !implicit && *target == raw => None,
            [] if !implicit => None,
            _ => return Err(bad),
        };
        if !implicit && !self.types.expr_adjustments(x).is_empty() {
            return Err(bad);
        }
        let ty = kind(self.cx, self.file, self.types.hir_owner.def_id, raw, x.span)?;
        if !ty.is_reference() {
            return Err(bad);
        }
        if let E::Lit(l) = x.kind {
            let rustc_ast::LitKind::Str(t, _) = l.node else {
                return Err(bad);
            };
            let site = self.file.written(l.span)?;
            views.insert(
                i,
                View::PromotedText {
                    site: self.file.written(x.span)?,
                    text: t.to_string(),
                    reborrow: reborrow.is_some(),
                },
            );
            return Ok(Expr {
                site: self.file.written(e.span)?,
                ungrouped: self.file.ungrouped(e)?,
                ty,
                form: Form::Literal(site),
            });
        }
        if let E::AddrOf(hir::BorrowKind::Ref, m, target) = x.kind {
            if !m.is_mut() && self.closed(target) {
                let value = self.constant_target(x, target, ty)?;
                views.insert(
                    i,
                    View::PromotedAddress {
                        site: value.site,
                        reborrow: reborrow.is_some(),
                    },
                );
                return Ok(value);
            }
            views.insert(i, View::SavedPointer);
            return self.argument_address(x, m, target, reborrow.filter(|_| m.is_mut()), ty);
        }
        if matches!(x.kind, E::Call(..) | E::MethodCall(..)) {
            // A call can fill the private slot directly. The extra
            // shared address belongs to this argument. Only an
            // intervening reborrow of a mutable result needs a new loan.
            let inner = reborrow.filter(|_| ty.is_mutable_reference());
            let arg = self.expr_in(x, Some(Use::SavedResult(inner)))?;
            if arg.ty != ty || !matches!(arg.form, Form::Call { .. }) {
                return Err(bad);
            }
            views.insert(i, View::SavedPointer);
            return Ok(arg);
        }
        if let E::Block(block, None) = x.kind {
            if reborrow.is_some() {
                return Err(bad);
            }
            let block = self.block(block, false, Use::Argument)?;
            if block.tail.as_ref().map(|a| &a.ty) != Some(&ty) {
                return Err(bad);
            }
            views.insert(i, View::SavedPointer);
            return Ok(Expr {
                site: self.file.written(x.span)?,
                ungrouped: self.file.ungrouped(x)?,
                ty,
                form: Form::Block(Box::new(block)),
            });
        }
        let place = self.local(x)?;
        if let Some(kind) = reborrow {
            views.insert(i, View::SavedPointer);
            return self.lent_as(
                x,
                place,
                Access {
                    kind,
                    through: true,
                },
                None,
                ty,
            );
        }
        views.insert(i, View::Pointer);
        self.lent_as(e, place, Access::SHARED, None, ty)
    }
}
