//! The application at one resolved library call, in either notation.
//! A type parameter on the method is read just like one on the impl.
use super::*;
use crate::steps::call_types;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn library(
        &mut self,
        e: &hir::Expr<'tcx>,
        path: Site,
        id: DefId,
        params: ty::GenericArgsRef<'tcx>,
        result: Kind,
        method: Option<(&hir::Expr<'tcx>, Use)>,
        rest: &[hir::Expr<'tcx>],
    ) -> Check<Form> {
        let tcx = self.cx;
        let bad = (Call, e.span);
        let call_types::Application { shape, selected } =
            call_types::ordinary(tcx, id, params).ok_or(bad)?;
        let supplied = method
            .iter()
            .map(|(r, _)| *r)
            .chain(rest)
            .map(|a| tcx.erase_and_anonymize_regions(self.types.expr_ty_adjusted(a)));
        if shape.output() != tcx.erase_and_anonymize_regions(self.types.expr_ty(e))
            || !shape.inputs().iter().copied().eq(supplied)
        {
            return Err(bad);
        }
        let mut views = Views::new();
        let mut args = Vec::new();
        if let Some((receiver, _)) = method {
            if tcx.def_kind(id) != DefKind::AssocFn || !tcx.associated_item(id).is_method() {
                return Err(bad);
            }
            let owner = if let Some(imp) = tcx.inherent_impl_of_assoc(id) {
                tcx.type_of(imp).instantiate(tcx, params).skip_norm_wip()
            } else if tcx.trait_of_assoc(id).is_some() {
                params.first().and_then(|a| a.as_type()).ok_or(bad)?
            } else {
                return Err(bad);
            };
            let raw = self.types.expr_ty(receiver);
            let value = match self.view(receiver, Some(owner), 0, &mut views)? {
                Some(x) => x,
                // Passing a shared reference through a shared
                // reborrow can be paid by a copy of that address.
                None if (owner.is_str() && tcx.inherent_impl_of_assoc(id).is_some()
                    || result.is_reference())
                    && matches!(raw.kind(),ty::Ref(_,t,hir::Mutability::Not) if *t==owner) =>
                {
                    self.expr(receiver)?
                }
                None => self.receiver(receiver, owner)?,
            };
            args.push(value);
        }

        // The original literal spelling has no student column.
        // Keep its exact text and occurrence for the construction.
        let text = match rest {
            [a] if method.is_none()
                && call_types::immediate(tcx, id, self.types.expr_ty(e))
                && self.types.expr_adjustments(a).is_empty()
                && matches!(a.kind,E::Lit(lit) if matches!(lit.node,rustc_ast::LitKind::Str(..))) =>
            {
                self.plain(a)?;
                Some(self.file.ungrouped(a)?)
            }
            _ => None,
        };
        if text.is_none() {
            for a in rest {
                let n = args.len();
                args.push(match method {
                    Some((_,Use::MethodStatement(stmt))) if tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_push_str"),id)
                        && self.string_slice(a) && matches!(a.kind,E::AddrOf(_,_,inner) if matches!(inner.kind,E::MethodCall(..))
                            && self.types.type_dependent_def_id(inner.hir_id)==tcx.lang_items().clone_fn()) => self.pushed_slice(a,stmt)?,
                    _=>self.argument(a,n,&mut views)?,
                });
            }
        }
        // A Lend without a public origin proves an address up to
        // this call only. It cannot yet pay for a later consumer.
        for &n in &selected {
            let input = match &args[n].form {
                Form::Slice(x) => x.as_ref(),
                _ => &args[n],
            };
            if matches!(input.form, Form::Lend { .. }) {
                return Err(bad);
            }
        }
        let slice_of = if tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id) {
            self.string_owner(&args, e.span)?
        } else {
            None
        };
        Ok(Form::Call {
            forward: None,
            path,
            definition: tcx.def_path_str(id),
            parameters: if text.is_some() {
                vec![]
            } else {
                self.parameters(id, params, e.span)?
            },
            text,
            views,
            range: None,
            slice_of,
            selected,
            args,
        })
    }

    /// Only the verified standard operation says the result points
    /// *into* this String. A lifetime alone does not identify it.
    fn string_owner(&self, args: &[Expr], at: Span) -> Check<Option<Slot>> {
        let [arg] = args else { return Err((Call, at)) };
        if arg.ty != Kind::Shared(Ground::String) {
            return Err((Type, at));
        }
        match arg.form {
            Form::Read(p) | Form::Share(p) if self.bindings[p.slot].ty == arg.ty => {
                Ok(Some(p.slot))
            }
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
                Ok(Some(source.slot))
            }
            Form::Call { .. }
            | Form::Calculate {
                op: Operator::CopyElement,
                ..
            } => Ok(None),
            _ => Err((Expression, at)),
        }
    }
}
