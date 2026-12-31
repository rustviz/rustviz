//! Borrowing an owner and reborrowing through a pointer save
//! different arguments. Recover both from the ordered adjustments.
use super::*;
use rustc_middle::ty::adjustment::{
    Adjust, Adjustment as Step, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};

impl<'tcx> Reader<'_, 'tcx> {
    // All accepted implicit borrows have one of two shapes:
    // borrow this named value, or dereference once and then borrow.
    fn autoref(&self, e: &hir::Expr<'tcx>) -> Check<(Ty<'tcx>, BorrowKind)> {
        use BorrowKind::*;
        let ty = self.types.expr_ty(e);
        let (prefix, last) = self
            .types
            .expr_adjustments(e)
            .split_last()
            .map(|(last, prefix)| (prefix, last))
            .ok_or((Adjustment, e.span))?;
        let base = match (ty.kind(), prefix) {
            (
                ty::Ref(_, t, hir::Mutability::Mut),
                [Step {
                    kind: Adjust::Deref(DerefAdjustKind::Builtin),
                    target,
                }],
            ) if t == target => *t,
            (_, []) if !ty.is_ref() => ty,
            _ => return Err((Adjustment, e.span)),
        };
        let Adjust::Borrow(AutoBorrow::Ref(m)) = last.kind else {
            return Err((Adjustment, e.span));
        };
        let mode = match m {
            AutoBorrowMutability::Not => Shared,
            AutoBorrowMutability::Mut {
                allow_two_phase_borrow: AllowTwoPhase::Yes,
            } => Reserved,
            AutoBorrowMutability::Mut {
                allow_two_phase_borrow: AllowTwoPhase::No,
            } => Mutable,
        };
        if !matches!(*last.target.kind(),ty::Ref(_,t,q) if t == base && q.is_mut() == (mode != Shared))
        {
            return Err((Adjustment, e.span));
        }
        Ok((base, mode))
    }

    fn lent(
        &mut self,
        e: &hir::Expr<'tcx>,
        source: Place,
        access: Access,
        forward: Option<BorrowKind>,
    ) -> Check<Expr> {
        let site = self.file.written(e.span)?;
        let ty = kind(
            self.cx,
            self.types.hir_owner.def_id,
            self.types.expr_ty_adjusted(e),
            e.span,
        )?;
        self.charge(source.token);
        Ok(Expr {
            site,
            ty,
            form: Form::Borrow {
                source,
                access,
                forward,
            },
        })
    }

    pub(super) fn argument(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        if !matches!(
            self.types.expr_ty(e).kind(),
            ty::Ref(_, _, hir::Mutability::Mut)
        ) {
            return self.expr(e, Use::Argument);
        }
        source(self.cx, e.hir_id, e.span)?;
        let (_, mode) = self.autoref(e)?;
        match e.kind {
            E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Mut, place)
                if mode == BorrowKind::Reserved =>
            {
                let source = self.place(place)?;
                if self.bindings[source.slot].ty.is_reference() {
                    return Err((Type, e.span));
                }
                let access = Access {
                    kind: BorrowKind::Mutable,
                    through: false,
                };
                self.lent(e, source, access, Some(mode))
            }
            E::Path(..) => {
                let access = Access {
                    kind: mode,
                    through: true,
                };
                self.lent(e, self.local(e)?, access, None)
            }
            _ => Err((Expression, e.span)),
        }
    }

    // A direct path can take &s or an existing shared reference.
    // Method notation on that reference can also add a built-in
    // dereference and reborrow. plain() checks that exact adjustment.
    pub(super) fn string_view(
        &mut self,
        path: Site,
        id: DefId,
        result: Kind,
        receiver: &hir::Expr<'tcx>,
    ) -> Check<Form> {
        if result != Kind::STR {
            return Err((Call, receiver.span));
        }
        let arg = self.expr(receiver, Use::Argument)?;
        if arg.ty != Kind::Shared(Ground::String) {
            return Err((Type, receiver.span));
        }
        let slot = match arg.form {
            Form::Read(p) if self.bindings[p.slot].ty == arg.ty => p.slot,
            Form::Borrow {
                source,
                access,
                forward: None,
            } if access.direct_shared() && self.bindings[source.slot].ty == Kind::STRING => {
                source.slot
            }
            _ => return Err((Expression, receiver.span)),
        };
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            args: vec![arg],
            selected: vec![0],
            slice_of: Some(slot),
            text: None,
        })
    }

    pub(super) fn method(&mut self, e: &hir::Expr<'tcx>, result: Kind) -> Check<Form> {
        let E::MethodCall(segment, receiver, rest, _) = e.kind else {
            return Err((Call, e.span));
        };
        source(self.cx, receiver.hir_id, receiver.span)?;
        let id = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Call, e.span))?;
        if !id.is_local()
            && self
                .cx
                .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id)
            && matches!(
                self.types.expr_ty(receiver).kind(),
                ty::Ref(_, _, hir::Mutability::Not)
            )
        {
            if !rest.is_empty() || !self.types.node_args(e.hir_id).is_empty() {
                return Err((Call, e.span));
            }
            let path = self.file.written(segment.ident.span)?;
            self.charge(path);
            return self.string_view(path, id, result, receiver);
        }
        let source = self.local(receiver)?;
        let (base, mode) = self.autoref(receiver)?;
        let ty::Adt(adt, _) = *base.kind() else {
            return Err((Type, receiver.span));
        };
        let string = self.cx.is_lang_item(adt.did(), hir::LangItem::String);
        let vector = self.cx.is_diagnostic_item(rustc_span::sym::Vec, adt.did());
        let length = Kind::Value(Ground::Usize);
        let slice = string
            && !id.is_local()
            && self
                .cx
                .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id);
        let expected = if self.cx.lang_items().clone_fn() == Some(id) {
            string && rest.is_empty() && result == Kind::STRING && mode == BorrowKind::Shared
        } else {
            let imp = self.cx.inherent_impl_of_assoc(id).ok_or((Call, e.span))?;
            let actual = self
                .cx
                .type_of(imp)
                .instantiate(self.cx, self.types.node_args(e.hir_id))
                .skip_norm_wip();
            if actual != base {
                return Err((Call, e.span));
            }
            match self.cx.item_name(id).as_str() {
                "as_str" => {
                    slice
                        && rest.is_empty()
                        && result == Kind::STR
                        && mode == BorrowKind::Shared
                        && !self.types.expr_ty(receiver).is_ref()
                }
                "len" => {
                    (string || vector)
                        && rest.is_empty()
                        && result == length
                        && mode == BorrowKind::Shared
                }
                "push_str" => {
                    string
                        && rest.len() == 1
                        && result == Kind::UNIT
                        && mode == BorrowKind::Reserved
                }
                "push" => {
                    vector
                        && rest.len() == 1
                        && result == Kind::UNIT
                        && mode == BorrowKind::Reserved
                }
                _ => false,
            }
        };
        if !expected {
            return Err((Call, e.span));
        }
        let access = Access {
            kind: mode,
            through: self.types.expr_ty(receiver).is_ref(),
        };
        let mut args = vec![self.lent(receiver, source, access, None)?];
        for a in rest {
            args.push(self.argument(a)?);
        }
        let path = self.file.written(segment.ident.span)?;
        self.charge(path);
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            text: None,
            slice_of: slice.then_some(source.slot),
            selected: if slice { vec![0] } else { vec![] },
            args,
        })
    }
}
