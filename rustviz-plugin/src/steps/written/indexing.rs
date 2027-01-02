//! Resolve a subscript before treating the brackets as a call.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    /// The extra layer belongs to the library result only.
    // Indexing a slice with a usize is built in. There is no Index
    // invocation or private reference from which to copy a number.
    pub(super) fn read_slice(&mut self, e: &hir::Expr<'tcx>, result: &Kind) -> Check<Form> {
        use ty::adjustment::{Adjust, Adjustment, DerefAdjustKind};
        let E::Index(base, key, brackets) = e.kind else {
            return Err((Projection, e.span));
        };
        let ty::Ref(_, slice, _) = *self.types.expr_ty(base).kind() else {
            return Err((Projection, base.span));
        };
        if !matches!(*slice.kind(),ty::Slice(item) if item==self.types.expr_ty(e))
            || !matches!(self.types.expr_adjustments(base),[Adjustment{kind:Adjust::Deref(DerefAdjustKind::Builtin),target}] if *target==slice)
            || self.types.expr_ty(key) != self.cx.types.usize
            || result.moves()
            || result.is_reference()
            || result.marked_result()
        {
            return Err((Projection, e.span));
        }
        self.positions.require(base, Entry::Path)?;
        let source = self.local(base)?;
        let key = self.expr(key)?;
        let brackets = self.file.written(brackets)?;
        *self.transfers.entry(brackets.last).or_default() += 1;
        Ok(Form::Load(
            source,
            Some(crate::steps::history::Subscript {
                brackets,
                key: Box::new(key),
            }),
        ))
    }

    pub(super) fn element_address(&self, e: &hir::Expr<'tcx>, element: &Kind) -> Check<Kind> {
        let ground = match element {
            Kind::Value(t) if !element.marked_result() && *element != Kind::UNIT => t.clone(),
            Kind::Shared(_) => {
                let env = ty::TypingEnv::non_body_analysis(self.cx, self.types.hir_owner.def_id);
                let Kind::Value(t) = crate::steps::whole::classify(
                    self.cx,
                    self.file,
                    env,
                    self.types.expr_ty(e),
                    e.span,
                )?
                else {
                    return Err((Projection, e.span));
                };
                t
            }
            _ => return Err((Projection, e.span)),
        };
        Ok(Kind::Shared(ground))
    }

    /// A verified shared autoref or the & of a formatting field
    /// takes the address of the element in place.
    pub(super) fn indexed_place(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        let base = self.pending.len();
        let raw = self.types.expr_ty(e);
        let ty = if raw.is_slice() || raw.is_str() {
            let (place, mode) = self.autoref(e)?;
            if place != raw || mode != BorrowKind::Shared {
                return Err((Adjustment, e.span));
            }
            kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.expr_ty_adjusted(e),
                e.span,
            )?
        } else {
            let item = kind(self.cx, self.file, self.types.hir_owner.def_id, raw, e.span)?;
            match item {
                Kind::Value(t) => Kind::Shared(t),
                _ => self.element_address(e, &item)?,
            }
        };
        let form = self.index_call(e)?;
        self.finish(base)?;
        Ok(Expr {
            site: self.file.written(e.span)?,
            ungrouped: self.file.ungrouped(e)?,
            ty,
            form,
        })
    }

    pub(super) fn subscript(&mut self, e: &hir::Expr<'tcx>) -> Check<Form> {
        if self.positions.entry(e)? == Entry::Receiver && self.types.expr_ty(e).is_str() {
            // For s[..n].len() the place is str. Its sole adjustment
            // supplies the same shared address as the & in &s[..n].
            let (place, access) = self.autoref(e)?;
            if !place.is_str() || access != BorrowKind::Shared {
                return Err((Adjustment, e.span));
            }
        } else if !self.string_slice(e) {
            self.plain(e)?;
        }
        self.index_call(e)
    }

    fn index_call(&mut self, e: &hir::Expr<'tcx>) -> Check<Form> {
        let Some(Application::Index {
            object: base,
            key,
            brackets,
            bounds,
        }) = Application::read(self.types, e)
        else {
            return Err((Projection, e.span));
        };
        let tcx = self.cx;
        let method = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Projection, e.span))?;
        let (owner, access) = self.autoref(base)?;
        let item = match *owner.kind() {
            ty::Adt(adt, params) if tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) => {
                Some(params.type_at(0))
            }
            ty::Slice(t) => Some(t),
            _ => None,
        };
        let output = self.types.expr_ty(e);
        let vector = !owner.is_slice() && item == Some(output);
        let part = matches!(*output.kind(), ty::Slice(t) if item == Some(t));
        let text = owner.is_str()
            || matches!(*owner.kind(), ty::Adt(adt, _)
                if tcx.is_lang_item(adt.did(), hir::LangItem::String));
        if method.is_local()
            || tcx.def_kind(method) != DefKind::AssocFn
            || tcx.trait_of_assoc(method) != tcx.lang_items().index_trait()
            || tcx.item_name(method).as_str() != "index"
            || access != BorrowKind::Shared
        {
            return Err((Projection, e.span));
        }
        let receiver = self.local(base)?;
        self.positions.require(base, Entry::Path)?;
        let through = self.types.expr_ty(base).is_ref();
        let borrow = self.lent(
            base,
            receiver,
            Access {
                kind: access,
                through,
            },
            None,
        )?;
        let mut args = vec![borrow];
        let range = if vector && self.types.expr_ty(key) == tcx.types.usize {
            args.push(self.expr(key)?);
            None
        } else if part || text && output.is_str() {
            let bad = (Projection, key.span);
            let fields = bounds.ok_or(bad)?;
            self.positions.require(key, Entry::Range)?;
            let ty::Adt(d, _) = *self.types.expr_ty(key).kind() else {
                return Err(bad);
            };
            let shape = match fields {
                [] if tcx.is_lang_item(d.did(), hir::LangItem::RangeFull) => SliceRange::Full,
                [a] if a.ident.name.as_str() == "start"
                    && tcx.is_lang_item(d.did(), hir::LangItem::RangeFrom) =>
                {
                    SliceRange::From
                }
                [b] if b.ident.name.as_str() == "end"
                    && tcx.is_lang_item(d.did(), hir::LangItem::RangeTo) =>
                {
                    SliceRange::To
                }
                [a, b]
                    if a.ident.name.as_str() == "start"
                        && b.ident.name.as_str() == "end"
                        && tcx.is_lang_item(d.did(), hir::LangItem::Range) =>
                {
                    SliceRange::Between
                }
                _ => return Err(bad),
            };
            for field in fields {
                if self.types.expr_ty(field.expr) != tcx.types.usize {
                    return Err(bad);
                }
                args.push(self.expr(field.expr)?);
            }
            Some(shape)
        } else {
            return Err((Projection, e.span));
        };

        let path = self.file.written(brackets)?;
        self.charge(path);
        Ok(Form::Call {
            forward: None,
            parameters: if !args[0].ty.inner_lifetimes().is_empty() {
                // The result is &Self::Output. Every lifetime below
                // the receiver lifetime also occurs below this address.
                let positions: Vec<_> = (0..=args[0].ty.inner_lifetimes().len()).collect();
                let mut rows = vec![positions.clone()];
                rows.resize_with(args.len(), Vec::new);
                rows.push(positions);
                rows
            } else {
                vec![]
            },
            views: Views::new(),
            path,
            definition: tcx.def_path_str(method),
            args,
            selected: vec![0],
            slice_of: None,
            range,
            text: None,
        })
    }
}
