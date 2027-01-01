//! Some binary operations borrow both operands. Use the compiler's
//! adjusted input types, including any reborrow through a pointer.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn operator(&mut self, e: &hir::Expr<'tcx>, id: DefId) -> Check<Form> {
        use hir::BinOpKind::*;
        let (op, span, left, right, assign) = match e.kind {
            E::Binary(op, l, r) => (op.node, op.span, l, r, false),
            E::AssignOp(op, l, r) => (op.node.into(), op.span, l, r, true),
            _ => return Err((Expression, e.span)),
        };
        let tcx = self.cx;
        let params = self.types.node_args(e.hir_id);
        let err = (Expression, e.span);
        if params.len() != 2 || !params.iter().all(|t| t.as_type().is_some()) {
            return Err(err);
        }
        let trait_id = tcx.trait_of_assoc(id).ok_or(err)?;
        let (expected, comparison) = match op {
            Eq | Ne => (tcx.lang_items().eq_trait(), true),
            Lt | Le | Gt | Ge => (tcx.lang_items().partial_ord_trait(), true),
            Add if assign => (tcx.lang_items().add_assign_trait(), false),
            Add => (tcx.lang_items().add_trait(), false),
            _ => return Err(err),
        };
        if expected != Some(trait_id)
            || comparison && self.types.expr_ty(e) != tcx.types.bool
            || assign && !self.types.expr_ty(e).is_unit()
        {
            return Err(err);
        }
        let bound = crate::steps::call_types::signature(tcx, id, params).ok_or(err)?;
        let sig = tcx.instantiate_bound_regions_with_erased(bound);
        if !bound.is_fn_trait_compatible()
            || !independent_inputs(bound)
            || sig.output() != self.types.expr_ty(e)
            || !sig.inputs().iter().copied().eq([left, right]
                .map(|arg| tcx.erase_and_anonymize_regions(self.types.expr_ty_adjusted(arg))))
        {
            return Err(err);
        }
        let mut views = Views::new();
        let first = if comparison {
            self.compared(left, params[0].expect_ty(), 0, &mut views)?
        } else {
            self.receiver(left, params[0].expect_ty())?
        };
        let second = if comparison {
            self.compared(right, params[1].expect_ty(), 1, &mut views)?
        } else {
            self.argument(right, 1, &mut views)?
        };
        let args = vec![first, second];
        let path = self.file.written(span)?;
        self.charge(path);
        Ok(Form::Call {
            selected: vec![],
            slice_of: None,
            range: None,
            path,
            definition: tcx.def_path_str(id),
            parameters: self.parameters(id, params, e.span)?,
            args,
            views,
            text: None,
        })
    }
}
