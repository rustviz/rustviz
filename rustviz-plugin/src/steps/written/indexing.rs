//! Resolve a subscript before treating the brackets as a call.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn subscript(&mut self, e: &hir::Expr<'tcx>) -> Check<Form> {
        let E::Index(base, key, brackets) = e.kind else {
            return Err((Projection, e.span));
        };
        self.plain(e)?;
        let tcx = self.cx;
        let method = self
            .types
            .type_dependent_def_id(e.hir_id)
            .ok_or((Projection, e.span))?;
        let (owner, access) = self.autoref(base)?;
        let vector = matches!(*owner.kind(), ty::Adt(adt, params)
            if tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())
                && params.type_at(0) == self.types.expr_ty(e));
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
            args.push(self.expr(key, Use::Argument)?);
            None
        } else if text && self.types.expr_ty(e).is_str() {
            // Account for just the bounds that occur on the page.
            // Only the compiler may have introduced this record.
            let bad = (Projection, key.span);
            let E::Struct(_, fields, hir::StructTailExpr::None) = key.kind else {
                return Err(bad);
            };
            let ty::Adt(d, _) = *self.types.expr_ty(key).kind() else {
                return Err(bad);
            };
            if !matches!(
                key.span.ctxt().outer_expn_data().kind,
                rustc_span::ExpnKind::Desugaring(rustc_span::DesugaringKind::RangeExpr)
            ) {
                return Err(bad);
            }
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
                args.push(self.expr(field.expr, Use::Argument)?);
            }
            Some(shape)
        } else {
            return Err((Projection, e.span));
        };
        let path = self.file.written(brackets)?;
        self.charge(path);
        Ok(Form::Call {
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
