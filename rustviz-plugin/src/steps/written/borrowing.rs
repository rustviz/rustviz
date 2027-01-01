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
                ty::Ref(_, t, _),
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
        field: Option<Selection>,
        access: Access,
        forward: Option<Forwarding>,
    ) -> Check<Expr> {
        let site = self.file.written(e.span)?;
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            self.types.expr_ty_adjusted(e),
            e.span,
        )?;
        self.charge(source.token);
        // Reborrowing through a shared pointer has a region edge but
        // no new issue. Its value still has the same supplier.
        let base = &self.bindings[source.slot].ty;
        let form = if access.through && matches!(base, Kind::Shared(_)) {
            let correct = match &field {
                Some(sel) => matches!(&ty,Kind::Shared(t) if Kind::Value(t.clone())==sel.ty),
                None => &ty == base,
            };
            if access.kind != BorrowKind::Shared || !correct || forward.is_some() {
                return Err((Adjustment, e.span));
            }
            Form::Share { source, field }
        } else {
            Form::Borrow {
                source,
                field,
                access,
                forward,
            }
        };
        Ok(Expr {
            site,
            ungrouped: self.file.ungrouped(e)?,
            ty,
            form,
        })
    }

    // A Ref taken through a temporary can outlive that temporary.
    // Predict the end of its base's storage from the original
    // expression, including extended and edition-specific scopes.
    fn forward(&self, e: &hir::Expr<'tcx>, kind: BorrowKind) -> Check<Forwarding> {
        let storage = if kind == BorrowKind::Reserved {
            None
        } else {
            let tree = self.cx.region_scope_tree(e.hir_id.owner.def_id);
            let lifetime = tree.temporary_scope(e.hir_id.local_id);
            let scope = lifetime.temp_lifetime.ok_or((Adjustment, e.span))?;
            let mut span = scope.span(self.cx, tree);
            // A generated scope may keep an address temporary
            // until the end of the surrounding format invocation.
            // There is no written insertion in its hidden suffix.
            if span.from_expansion() {
                let inv = crate::steps::formatting::Invocation::read(self.cx, span)?;
                if !inv.span.contains(e.span) {
                    return Err((Adjustment, span));
                }
                span = inv.span;
            }
            Some(
                self.file
                    .written(self.cx.sess.source_map().end_point(span))?,
            )
        };
        Ok(Forwarding { kind, storage })
    }

    // Read the original value first, then apply the ordered adjustment.
    // Only a remaining place used by value can move the pointer.
    pub(super) fn reference(&mut self, e: &hir::Expr<'tcx>, raw: Kind, usage: Use) -> Check<Expr> {
        source(self.cx, e.hir_id, e.span)?;
        let adjustment = if raw.is_mutable_reference() && !self.types.expr_adjustments(e).is_empty()
        {
            Some(self.autoref(e)?.1)
        } else {
            self.plain(e)?;
            None
        };
        match e.kind {
            E::Block(b, None) if raw.is_mutable_reference() => {
                let mut block = self.block(b, false, usage)?;
                if block.tail.as_ref().map(|t| &t.ty) != Some(&raw)
                    || adjustment == Some(BorrowKind::Shared)
                {
                    return Err((MutableBlock, e.span));
                }
                // Apply the outer adjustment to the completed block,
                // independently of any adjustment on its tail.
                block.outgoing = adjustment.map(|k| self.forward(e, k)).transpose()?;
                Ok(Expr {
                    site: self.file.written(e.span)?,
                    ungrouped: self.file.ungrouped(e)?,
                    ty: raw,
                    form: Form::Block(Box::new(block)),
                })
            }
            E::Path(..) if raw.is_mutable_reference() => {
                let base = self.local(e)?;
                if let Some(kind) = adjustment {
                    return self.lent(
                        e,
                        base,
                        None,
                        Access {
                            kind,
                            through: true,
                        },
                        None,
                    );
                }
                self.charge(base.token);
                Ok(Expr {
                    site: self.file.written(e.span)?,
                    ungrouped: self.file.ungrouped(e)?,
                    ty: raw,
                    form: Form::Read {
                        source: base,
                        field: None,
                    },
                })
            }
            E::AddrOf(hir::BorrowKind::Ref, m, target) => {
                let kind = if m.is_mut() {
                    BorrowKind::Mutable
                } else {
                    BorrowKind::Shared
                };
                let (base, field, through) = match target.kind {
                    E::Field(..) => {
                        let (base, field) = self.selection(target, FieldRole::Address(kind))?;
                        (
                            base,
                            Some(field),
                            self.bindings[base.slot].ty.is_reference(),
                        )
                    }
                    E::Unary(hir::UnOp::Deref, _) => {
                        self.plain(target)?;
                        (self.dereference(target, m.is_mut())?, None, true)
                    }
                    _ => {
                        let base = self.place(target)?;
                        if self.bindings[base.slot].ty.is_reference() {
                            return Err((Type, e.span));
                        }
                        (base, None, false)
                    }
                };
                let forward = adjustment.map(|k| self.forward(e, k)).transpose()?;
                if m.is_mut() && !through && adjustment != Some(BorrowKind::Reserved) {
                    // No silent input from x can survive the grant
                    // of write access to a new local reference to x.
                    self.exposed.insert(base.slot);
                    self.changes[base.slot].write(
                        &self.bindings[base.slot].members,
                        field.as_ref().map(|f| f.index),
                    );
                }
                self.lent(e, base, field, Access { kind, through }, forward)
            }
            _ => Err((Expression, e.span)),
        }
    }

    fn receiver(&mut self, e: &hir::Expr<'tcx>, self_ty: Ty<'tcx>) -> Check<Expr> {
        // Take a closed Self by value exactly as a first argument.
        // In particular no implicit dereference can supply a copy.
        if self.types.expr_adjustments(e).is_empty() {
            if self_ty.is_ref() || self.types.expr_ty(e) != self_ty {
                return Err((Adjustment, e.span));
            }
            return self.expr(e, Use::Argument);
        }

        source(self.cx, e.hir_id, e.span)?;
        let (base, mode) = self.autoref(e)?;
        if self_ty != base || mode == BorrowKind::Mutable {
            return Err((Adjustment, e.span));
        }
        // A written address gets the same inner borrow and outer
        // adjustment as it would in an ordinary argument list.
        if matches!(e.kind, E::AddrOf(hir::BorrowKind::Ref, ..)) {
            return self.expr(e, Use::Argument);
        }
        let (source, field) = match e.kind {
            E::Field(..) => {
                let (p, field) = self.selection(e, FieldRole::Receiver(mode))?;
                (p, Some(field))
            }
            E::Unary(hir::UnOp::Deref, _) => {
                (self.dereference(e, mode != BorrowKind::Shared)?, None)
            }
            _ => (self.local(e)?, None),
        };
        let access = Access {
            kind: mode,
            through: self.bindings[source.slot].ty.is_reference(),
        };
        self.lent(e, source, field, access, None)
    }

    pub(super) fn method(&mut self, e: &hir::Expr<'tcx>, result: &Kind) -> Check<Form> {
        let E::MethodCall(segment, receiver, rest, _) = e.kind else {
            return Err((Call, e.span));
        };
        let id = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Call, e.span))?;
        let tcx = self.cx;
        let params = self.types.node_args(e.hir_id);
        if result.is_reference()
            || segment.args.is_some()
            || tcx.def_kind(id) != DefKind::AssocFn
            || !tcx.associated_item(id).is_method()
            || !tcx.generics_of(id).own_params.is_empty()
            || params.iter().any(|a| a.as_type().is_none())
        {
            return Err((Call, e.span));
        }
        // A method taking `self` for Self = &T can get the very
        // same autoref as a method taking `&self` for Self = T.
        let self_ty = if let Some(imp) = tcx.inherent_impl_of_assoc(id) {
            tcx.type_of(imp).instantiate(tcx, params).skip_norm_wip()
        } else if tcx.trait_of_assoc(id).is_some() && params.len() == 1 {
            params[0].expect_ty()
        } else {
            return Err((Call, e.span));
        };
        let bound = tcx.fn_sig(id).instantiate(tcx, params).skip_norm_wip();
        if !bound.is_fn_trait_compatible() || !independent_inputs(bound) {
            return Err((Call, e.span));
        }
        // The adjusted operands are checked below by the ordinary
        // expression rules. Only their outer lifetimes may differ.
        let sig = tcx.instantiate_bound_regions_with_erased(bound);
        let supplied = std::iter::once(receiver)
            .chain(rest)
            .map(|arg| tcx.erase_and_anonymize_regions(self.types.expr_ty_adjusted(arg)));
        if sig.output() != self.types.expr_ty(e) || !sig.inputs().iter().copied().eq(supplied) {
            return Err((Call, e.span));
        }

        let mut args = vec![self.receiver(receiver, self_ty)?];
        for a in rest {
            args.push(self.expr(a, Use::Argument)?);
        }
        let path = self.file.written(segment.ident.span)?;
        self.charge(path);
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            text: None,
            args,
        })
    }
}
