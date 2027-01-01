//! Some binary operations borrow both operands. Use the compiler's
//! adjusted input types, including any reborrow through a pointer.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn operator(&mut self, e: &hir::Expr<'tcx>, id: DefId) -> Check<Form> {
        let E::Binary(op, left, right) = e.kind else {
            return Err((Expression, e.span));
        };
        let tcx = self.cx;
        let params = self.types.node_args(e.hir_id);
        let err = (Expression, e.span);
        if params.len() != 2 || !params.iter().all(|t| t.as_type().is_some()) {
            return Err(err);
        }
        let trait_id = tcx.trait_of_assoc(id).ok_or(err)?;
        use hir::BinOpKind::*;
        let expected = match op.node {
            Eq | Ne => tcx.lang_items().eq_trait(),
            Lt | Le | Gt | Ge => tcx.lang_items().partial_ord_trait(),
            _ => return Err(err),
        };
        if expected != Some(trait_id) || self.types.expr_ty(e) != tcx.types.bool {
            return Err(err);
        }
        let bound = tcx.fn_sig(id).instantiate(tcx, params).skip_norm_wip();
        let sig = tcx.instantiate_bound_regions_with_erased(bound);
        if !bound.is_fn_trait_compatible()
            || !independent_inputs(bound)
            || sig.output() != self.types.expr_ty(e)
            || !sig.inputs().iter().copied().eq([left, right]
                .map(|arg| tcx.erase_and_anonymize_regions(self.types.expr_ty_adjusted(arg))))
        {
            return Err(err);
        }
        let mut args = vec![];
        for (place, t) in [left, right].into_iter().zip(params.iter()) {
            let value = self.receiver(place, t.expect_ty())?;
            if !matches!(value.ty, Kind::Shared(_)) {
                return Err(err);
            }
            args.push(value);
        }
        let path = self.file.written(op.span)?;
        self.charge(path);
        Ok(Form::Call {
            path,
            definition: tcx.def_path_str(id),
            parameters: self.parameters(id, params, e.span)?,
            args,
            text: None,
        })
    }
}
