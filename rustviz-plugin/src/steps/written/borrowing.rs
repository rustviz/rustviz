//! Borrowing an owner and reborrowing through a pointer save
//! different arguments. Recover both from the ordered adjustments.
use super::*;
use rustc_middle::ty::adjustment::{
    Adjust, Adjustment as Step, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};

impl<'tcx> Reader<'_, 'tcx> {
    // A mutable reference used to prepare this argument must keep
    // its value until the call. Arguments are read left to right.
    // At call completion a later assignment exists iff the last
    // assignment to that slot falls after this *whole* argument.
    // Only results flow out of blocks and arms. A read of a pointer
    // by value or an earlier, completed call makes no such loan.
    pub(super) fn replacement(&self, arg: &Expr, later: std::ops::Range<usize>) -> Option<Span> {
        if !arg.ty.is_reference() || self.reassigned.is_empty() {
            return None;
        }
        match &arg.form {
            Form::Borrow { source, access, .. } if access.through => {
                let (site, span) = self.reassigned.get(&source.slot)?;
                (later.start <= site.start && site.end <= later.end).then_some(*span)
            }
            Form::Block(b) => self.replacement(b.tail.as_ref()?, later),
            Form::Choose { arms, .. } => arms
                .iter()
                .find_map(|arm| self.replacement(arm.body.as_ref()?, later.clone())),
            _ => None,
        }
    }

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
            if access.kind != BorrowKind::Shared || &ty != base || forward.is_some() {
                return Err((Adjustment, e.span));
            }
            Form::Share(source)
        } else {
            Form::Borrow {
                source,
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
            let end = self
                .cx
                .sess
                .source_map()
                .end_point(scope.span(self.cx, tree));
            Some(self.file.written(end)?)
        };
        Ok(Forwarding { kind, storage })
    }

    pub(super) fn outgoing(&self, e: &hir::Expr<'tcx>, raw: &Kind) -> Check<Outgoing> {
        source(self.cx, e.hir_id, e.span)?;
        let kind = self.autoref(e)?.1;
        match (raw.is_mutable_reference(), kind) {
            (true, BorrowKind::Mutable | BorrowKind::Reserved) => {
                self.forward(e, kind).map(Outgoing::Reborrow)
            }
            (false, BorrowKind::Shared) => Ok(Outgoing::Shared),
            _ => Err((Adjustment, e.span)),
        }
    }

    // Read the original value first, then apply the ordered adjustment.
    // Only a remaining place used by value can move the pointer.
    pub(super) fn reference(&mut self, e: &hir::Expr<'tcx>, raw: Kind) -> Check<Expr> {
        source(self.cx, e.hir_id, e.span)?;
        let adjustment = if raw.is_mutable_reference() && !self.types.expr_adjustments(e).is_empty()
        {
            Some(self.autoref(e)?.1)
        } else {
            self.plain(e)?;
            None
        };
        match e.kind {
            E::Path(..) if raw.is_mutable_reference() => {
                let base = self.local(e)?;
                if let Some(kind) = adjustment {
                    return self.lent(
                        e,
                        base,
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
                    form: Form::Read(base),
                })
            }
            E::AddrOf(hir::BorrowKind::Ref, m, target) => {
                let (base, through) = if matches!(target.kind, E::Unary(hir::UnOp::Deref, _)) {
                    self.plain(target)?;
                    (self.dereference(target, m.is_mut())?, true)
                } else {
                    let base = self.place(target)?;
                    if self.bindings[base.slot].ty.is_reference() {
                        return Err((Type, e.span));
                    }
                    (base, false)
                };
                let kind = if m.is_mut() {
                    BorrowKind::Mutable
                } else {
                    BorrowKind::Shared
                };
                let forward = adjustment.map(|k| self.forward(e, k)).transpose()?;
                if m.is_mut() && !through && adjustment != Some(BorrowKind::Reserved) {
                    // No silent input from x can survive the grant
                    // of write access to a new local reference to x.
                    self.exposed.insert(base.slot);
                    self.changes[base.slot] += 1;
                }
                self.lent(e, base, Access { kind, through }, forward)
            }
            _ => Err((Expression, e.span)),
        }
    }

    pub(super) fn method(&mut self, e: &hir::Expr<'tcx>, result: Kind) -> Check<Form> {
        let E::MethodCall(segment, receiver, rest, _) = e.kind else {
            return Err((Call, e.span));
        };
        source(self.cx, receiver.hir_id, receiver.span)?;
        let (base, mode) = self.autoref(receiver)?;
        let id = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Call, e.span))?;
        let ty::Adt(adt, _) = *base.kind() else {
            return Err((Type, receiver.span));
        };
        let string = self.cx.is_lang_item(adt.did(), hir::LangItem::String);
        let vector = self.cx.is_diagnostic_item(rustc_span::sym::Vec, adt.did());
        let length = Kind::Value(Ground::Usize);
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
                "len" => {
                    (string || vector)
                        && rest.is_empty()
                        && result == length
                        && mode == BorrowKind::Shared
                }
                operation @ ("push" | "push_str") => {
                    (string || vector && operation == "push")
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
        // The receiver is the first argument. A written address
        // gets the same inner borrow and outer adjustment as it
        // would in the argument list of an ordinary function.
        let first = if matches!(receiver.kind, E::AddrOf(hir::BorrowKind::Ref, ..)) {
            self.expr(receiver, Use::Argument)?
        } else {
            let source = if matches!(receiver.kind, E::Unary(hir::UnOp::Deref, _)) {
                self.dereference(receiver, mode != BorrowKind::Shared)?
            } else {
                self.local(receiver)?
            };
            let access = Access {
                kind: mode,
                through: self.bindings[source.slot].ty.is_reference(),
            };
            self.lent(receiver, source, access, None)?
        };
        let mut args = vec![first];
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
