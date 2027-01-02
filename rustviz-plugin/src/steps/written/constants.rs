//! A closed scalar has no input from the classroom program. The
//! instruction reader must also find the actual promoted constant.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn closed(&self, e: &hir::Expr<'tcx>) -> bool {
        if e.span.from_expansion()
            || !self.types.expr_adjustments(e).is_empty()
            || self.types.type_dependent_def_id(e.hir_id).is_some()
        {
            return false;
        }
        let ty = self.types.expr_ty(e);
        if !(ty.is_integral() || ty.is_floating_point() || ty.is_bool() || ty.is_char()) {
            return false;
        }
        match e.kind {
            E::Lit(..) => true,
            E::Unary(hir::UnOp::Neg | hir::UnOp::Not, a) => self.closed(a),
            E::Binary(op, a, b) if !matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) => {
                self.closed(a) && self.closed(b)
            }
            _ => false,
        }
    }

    pub(super) fn constant_address(
        &mut self,
        e: &hir::Expr<'tcx>,
        target: &hir::Expr<'tcx>,
        ty: Kind,
    ) -> Check<Expr> {
        let site = self.plain(e)?;
        self.positions.require(target, Entry::Address)?;
        let value = self.expr(target)?;
        if !matches!((&value.ty,&ty), (Kind::Value(x),Kind::Shared(y)) if x==y)
            || !matches!(value.form, Form::Literal(_) | Form::Calculate { .. })
        {
            return Err((Expression, target.span));
        }
        Ok(Expr {
            site,
            ungrouped: self.file.ungrouped(e)?,
            ty,
            form: Form::Literal(site),
        })
    }
}
