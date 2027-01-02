//! Borrowing an owner and reborrowing through a pointer save
//! different arguments. Recover both from the ordered adjustments.
use super::*;
use rustc_middle::ty::adjustment::{
    Adjust, Adjustment as Step, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};

impl<'tcx> Reader<'_, 'tcx> {
    // Only the final returned address can have a field path. The
    // base must be a shared parameter. The receiver of a method
    // is the parameter at position zero.
    pub(super) fn field_address(&mut self, field: &hir::Expr<'tcx>) -> Check<Form> {
        let E::Field(base, ident) = field.kind else {
            return Err((Projection, field.span));
        };
        self.plain(field)?;
        source(self.cx, base.hir_id, base.span)?;
        let place = self.local(base)?;
        self.positions.require(base, Entry::Path)?;
        let bad = (Projection, field.span);
        let ty::Ref(_, owner, hir::Mutability::Not) = *self.types.expr_ty(base).kind() else {
            return Err(bad);
        };
        let ty::Adt(adt, args) = *owner.kind() else {
            return Err(bad);
        };
        if place.slot >= self.parameters
            || !adt.is_struct()
            || !adt.did().is_local()
            || !args.is_empty()
            || !matches!(self.types.expr_adjustments(base),
                [Step {kind: Adjust::Deref(DerefAdjustKind::Builtin),target}] if *target==owner)
        {
            return Err(bad);
        }
        let index = self.types.field_index(field.hir_id);
        let def = adt.non_enum_variant().fields.get(index).ok_or(bad)?;
        if def.name != ident.name || def.ty(self.cx, args) != self.types.expr_ty(field) {
            return Err(bad);
        }
        let token = self.file.written(ident.span)?;
        self.charge(place.token);
        Ok(Form::FieldAddress {
            source: place,
            field: crate::steps::history::ProjectedField {
                index: index.index(),
                token,
                name: self.file.snippet(token).to_owned(),
            },
        })
    }

    pub(super) fn stable_inputs(&self, args: &[Expr], end: usize) -> Check<()> {
        for arg in args {
            if let Some(write) = self.replacement(arg, arg.site.end..end) {
                return Err((ReassignedReference, write));
            }
        }
        Ok(())
    }

    // A mutable reference used to prepare this argument must keep
    // its value until the call. Arguments are read left to right.
    // At call completion a later assignment exists iff the last
    // assignment to that slot falls after this *whole* argument.
    // Only results flow out of blocks and arms. A read of a pointer
    // by value or an earlier, completed call makes no such loan.
    fn replacement(&self, arg: &Expr, later: std::ops::Range<usize>) -> Option<Span> {
        if !arg.ty.is_reference() || self.reassigned.is_empty() {
            return None;
        }
        match &arg.form {
            Form::Borrow { source, access, .. } if access.through => {
                let (site, span) = self.reassigned.get(&source.slot)?;
                (later.start <= site.start && site.end <= later.end).then_some(*span)
            }
            Form::Block(b) => self.replacement(b.tail.as_ref()?, later),
            Form::Slice(input) => self.replacement(input, later),
            Form::Choose { arms, .. } => arms
                .iter()
                .find_map(|arm| self.replacement(arm.body.as_ref()?, later.clone())),
            _ => None,
        }
    }

    // All accepted implicit borrows have one of two shapes:
    // borrow this named value, or dereference once and then borrow.
    pub(super) fn autoref(&self, e: &hir::Expr<'tcx>) -> Check<(Ty<'tcx>, BorrowKind)> {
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

    pub(super) fn lent(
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
                    self.positions.require(target, Entry::Address)?;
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

    // For a dot call the receiver is operand zero. Path calls,
    // including Type::method(&x), already have all their operands.
    pub(super) fn program_call(
        &mut self,
        local: LocalDefId,
        path: Site,
        at: Span,
        result: Kind,
        receiver: Option<&hir::Expr<'tcx>>,
        rest: &[hir::Expr<'tcx>],
    ) -> Check<Form> {
        let (output, interface) =
            signature(self.cx, self.file, local, None).map_err(|(reason, _)| match reason {
                TypeLimit(..) => (reason, at),
                _ => (Call, at),
            })?;
        if output != result
            || interface.inputs.len() != rest.len() + usize::from(receiver.is_some())
        {
            return Err((Type, at));
        }
        // This caller would need the lifetime of the callee's mutable
        // argument. A fresh shared receiver loan does not suffice.
        if matches!(result, Kind::Shared(_))
            && rest.iter().any(|arg| {
                matches!(
                    self.types.expr_ty(arg).kind(),
                    ty::Ref(_, _, hir::Mutability::Mut)
                )
            })
        {
            return Err((Call, at));
        }
        let selected = interface.selected.clone();
        self.interfaces
            .insert(local.local_def_index.as_u32(), interface);
        let mut args = vec![];
        if let Some(r) = receiver {
            let id = local.to_def_id();
            let imp = self.cx.inherent_impl_of_assoc(id).ok_or((Call, at))?;
            let owner = self.cx.type_of(imp).instantiate_identity().skip_norm_wip();
            if !self.cx.associated_item(id).is_method()
                || !matches!(*self.types.expr_ty_adjusted(r).kind(),ty::Ref(_,base,hir::Mutability::Not) if base==owner)
            {
                return Err((Call, at));
            }
            // A shared pointer is an argument like any other. For
            // an owner require one implicit loan of the named place.
            args.push(if self.types.expr_ty(r).is_ref() {
                self.expr(r)?
            } else {
                let place = self.local(r)?;
                if self.autoref(r)? != (owner, BorrowKind::Shared) {
                    return Err((Adjustment, r.span));
                }
                self.lent(r, place, Access::SHARED, None)?
            });
        }
        for arg in rest {
            args.push(self.expr(arg)?);
        }
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(local),
            args,
            selected,
            range: None,
            slice_of: None,
            text: None,
        })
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
        let arg = self.expr(receiver)?;
        if arg.ty != Kind::Shared(Ground::String) {
            return Err((Type, receiver.span));
        }
        let slot = match arg.form {
            Form::Read(p) if self.bindings[p.slot].ty == arg.ty => p.slot,
            Form::Borrow {
                source,
                access,
                forward: None,
            } if access.kind == BorrowKind::Shared
                && self.bindings[source.slot].ty
                    == if access.through {
                        Kind::Mutable(Ground::String)
                    } else {
                        Kind::STRING
                    } =>
            {
                source.slot
            }
            _ => return Err((Expression, receiver.span)),
        };
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            args: vec![arg],
            selected: vec![0],
            range: None,
            slice_of: Some(slot),
            text: None,
        })
    }

    // A shared address of a clone can be the slice argument
    // of push_str. Its String is dropped at this statement.
    fn pushed_slice(&mut self, e: &hir::Expr<'tcx>, statement: Site) -> Check<Expr> {
        let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, place) = e.kind else {
            return self.expr(e);
        };
        if !matches!(place.kind, E::MethodCall(..)) || !self.string_slice(e) {
            return self.expr(e);
        }
        source(self.cx, e.hir_id, e.span)?;
        let site = self.file.written(e.span)?;
        let id = self
            .types
            .type_dependent_def_id(place.hir_id)
            .ok_or((Call, place.span))?;
        if Some(id) != self.cx.lang_items().clone_fn()
            || !self.file.snippet(statement).ends_with(';')
        {
            return Err((Expression, e.span));
        }
        let value = self.expr(place)?;
        self.positions.require(place, Entry::Address)?;
        if value.ty != Kind::STRING || !matches!(value.form, Form::Call { .. }) {
            return Err((Type, place.span));
        }
        self.charge(site);
        self.discards.push((statement, Kind::STRING));
        let ungrouped = self.file.ungrouped(e)?;
        let address = Expr {
            site,
            ungrouped,
            ty: Kind::Shared(Ground::String),
            form: Form::BorrowTemporary(Box::new(value)),
        };
        Ok(Expr {
            site,
            ungrouped,
            ty: Kind::STR,
            form: Form::Slice(Box::new(address)),
        })
    }

    // Check the owner of len as well as the name. Vec, String
    // and a local type can each have a method with this name.
    pub(super) fn on_str(&self, id: DefId) -> bool {
        !id.is_local()
            && (self
                .cx
                .is_diagnostic_item(rustc_span::Symbol::intern("str_trim"), id)
                || (self.cx.item_name(id) == rustc_span::sym::len
                    && self.cx.inherent_impl_of_assoc(id).is_some_and(|imp| {
                        self.cx
                            .type_of(imp)
                            .instantiate_identity()
                            .skip_norm_wip()
                            .is_str()
                    })))
    }

    // A String in method notation needs the same conversion as
    // an explicit &s argument. The shared address has no written &.
    fn string_receiver(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        let source = self.local(e)?;
        let ty = &self.bindings[source.slot].ty;
        let (through, adjustments) = match (ty, self.types.expr_adjustments(e)) {
            (Kind::Value(Ground::String), steps) => (false, steps),
            (
                Kind::Mutable(Ground::String),
                [Step {
                    kind: Adjust::Deref(DerefAdjustKind::Builtin),
                    target,
                }, rest @ ..],
            ) if matches!(self.types.expr_ty(e).kind(), ty::Ref(_, t, hir::Mutability::Mut) if t == target) => {
                (true, rest)
            }
            _ => return Err((Adjustment, e.span)),
        };
        let [Step {
            kind: Adjust::Deref(DerefAdjustKind::Overloaded(op)),
            target: view,
        }, Step {
            kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
            target,
        }] = adjustments
        else {
            return Err((Adjustment, e.span));
        };
        if op.mutbl.is_mut()
            || !view.is_str()
            || !matches!(target.kind(), ty::Ref(_, inner, hir::Mutability::Not) if inner == view)
        {
            return Err((Adjustment, e.span));
        }
        self.charge(source.token);
        let site = self.file.written(e.span)?;
        let ungrouped = self.file.ungrouped(e)?;
        let loan = Expr {
            site,
            ungrouped,
            ty: Kind::Shared(Ground::String),
            form: Form::Borrow {
                source,
                access: Access {
                    through,
                    kind: BorrowKind::Shared,
                },
                forward: None,
            },
        };
        Ok(Expr {
            site,
            ungrouped,
            ty: Kind::STR,
            form: Form::Slice(Box::new(loan)),
        })
    }

    pub(super) fn str_call(
        &mut self,
        path: Site,
        id: DefId,
        result: Kind,
        receiver: &hir::Expr<'tcx>,
    ) -> Check<Form> {
        let trim = self
            .cx
            .is_diagnostic_item(rustc_span::Symbol::intern("str_trim"), id);
        let arg = match self.types.expr_ty(receiver).kind() {
            ty::Ref(_, _, hir::Mutability::Not) => self.expr(receiver)?,
            ty::Str if matches!(receiver.kind, E::Index(..)) => {
                self.positions.require(receiver, Entry::Receiver)?;
                Expr {
                    site: self.file.written(receiver.span)?,
                    ungrouped: self.file.ungrouped(receiver)?,
                    ty: Kind::STR,
                    form: self.subscript(receiver)?,
                }
            }
            _ => self.string_receiver(receiver)?,
        };
        let expected = if trim {
            Kind::STR
        } else {
            Kind::Value(Ground::Usize)
        };
        if result != expected || arg.ty != Kind::STR {
            return Err((Type, receiver.span));
        }
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            args: vec![arg],
            selected: if trim { vec![0] } else { vec![] },
            range: None,
            slice_of: None,
            text: None,
        })
    }

    pub(super) fn method(&mut self, e: &hir::Expr<'tcx>, result: Kind, usage: Use) -> Check<Form> {
        let E::MethodCall(segment, receiver, rest, _) = e.kind else {
            return Err((Call, e.span));
        };
        source(self.cx, receiver.hir_id, receiver.span)?;
        self.positions.require(receiver, Entry::Receiver)?;
        let id = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Call, e.span))?;
        if let Some(local) = id.as_local() {
            if (segment.args().span_ext().is_some() && !segment.args().args.is_empty())
                || self
                    .types
                    .node_args(e.hir_id)
                    .iter()
                    .any(|a| a.as_region().is_none())
            {
                return Err((Call, e.span));
            }
            let path = self.file.written(segment.ident.span)?;
            self.charge(path);
            return self.program_call(local, path, e.span, result, Some(receiver), rest);
        }
        if self.on_str(id) {
            if !rest.is_empty() || !self.types.node_args(e.hir_id).is_empty() {
                return Err((Call, e.span));
            }
            let path = self.file.written(segment.ident.span)?;
            self.charge(path);
            return self.str_call(path, id, result, receiver);
        }
        if self.cx.inherent_impl_of_assoc(id).is_some()
            && self
                .cx
                .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id)
            && self.types.expr_ty(receiver).is_ref()
        {
            if !rest.is_empty() || !self.types.node_args(e.hir_id).is_empty() {
                return Err((Call, e.span));
            }
            let path = self.file.written(segment.ident.span)?;
            self.charge(path);
            return self.string_view(path, id, result, receiver);
        }
        let (base, mode) = self.autoref(receiver)?;
        let ty::Adt(adt, _) = *base.kind() else {
            return Err((Type, receiver.span));
        };
        let string = self.cx.is_lang_item(adt.did(), hir::LangItem::String);
        let vector = self.cx.is_diagnostic_item(rustc_span::sym::Vec, adt.did());
        let length = Kind::Value(Ground::Usize);
        let slice = string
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
            self.expr(receiver)?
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
            args.push(match usage {
                Use::MethodStatement(stmt) if string && mode == BorrowKind::Reserved => {
                    self.pushed_slice(a, stmt)?
                }
                _ => self.expr(a)?,
            });
        }
        let path = self.file.written(segment.ident.span)?;
        self.charge(path);
        Ok(Form::Call {
            path,
            definition: self.cx.def_path_str(id),
            text: None,
            range: None,
            slice_of: if slice {
                Some(self.local(receiver)?.slot)
            } else {
                None
            },
            selected: if slice { vec![0] } else { vec![] },
            args,
        })
    }
}
