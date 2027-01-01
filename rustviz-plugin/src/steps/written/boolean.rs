//! The left child is a test even in a value context. On the
//! other side the only new scope is one the programmer wrote.
use super::*;
use crate::steps::history::{Label, Logical};

impl Expr {
    pub(in crate::steps) fn logical(&self) -> Option<Logical> {
        let Form::Choose { arms, .. } = &self.form else {
            return None;
        };
        match arms.first()?.label {
            Label::Right(op) => Some(op),
            _ => None,
        }
    }

    /// Only ordinary arms can send a value of their own to an
    /// enclosing destination. A logical calculation supplies one
    /// common Boolean when evaluation finishes.
    pub(in crate::steps) fn arm_result(&self) -> bool {
        matches!(self.form, Form::Choose { .. }) && self.logical().is_none()
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn bang(&mut self, e: &hir::Expr<'tcx>, arg: &hir::Expr<'tcx>) -> Check<()> {
        let whole = self.plain(e)?;
        let inner = self.file.ungrouped(e)?;
        let at = e.span.lo() + BytePos((inner.start - whole.start) as u32);
        if self.types.type_dependent_def_id(e.hir_id).is_some()
            || !self.types.expr_ty(arg).is_bool()
            || !self.types.expr_ty(e).is_bool()
            || !self.file.snippet(inner).starts_with('!')
            || !self.bangs.remove(&at)
        {
            return Err((Expression, e.span));
        }
        Ok(())
    }

    pub(super) fn not(&mut self, e: &hir::Expr<'tcx>, arg: &hir::Expr<'tcx>) -> Check<Form> {
        self.bang(e, arg)?;
        Ok(Form::Calculate {
            op: Operator::Not,
            args: vec![self.expr(arg, Use::Arithmetic)?],
        })
    }

    pub(super) fn logical(
        &mut self,
        e: &hir::Expr<'tcx>,
        ungrouped: Site,
        op: hir::BinOp,
        left: &hir::Expr<'tcx>,
        right: &hir::Expr<'tcx>,
    ) -> Check<Form> {
        let at = self.file.written(op.span)?;
        let operator = match (op.node, self.file.snippet(at)) {
            (hir::BinOpKind::And, "&&") => Logical::And,
            (hir::BinOpKind::Or, "||") => Logical::Or,
            _ => return Err((Expression, op.span)),
        };
        if self.types.type_dependent_def_id(e.hir_id).is_some()
            || [e, left, right]
                .iter()
                .any(|a| !self.types.expr_ty(a).is_bool())
        {
            return Err((Expression, op.span));
        }
        let outer = std::mem::replace(&mut self.logical_input, true);
        let test = Box::new(self.expr(left, Use::Finish)?);
        let body = self.expr(right, Use::Finish)?;
        self.logical_input = outer;
        if test.site.end > at.start || body.site.start < at.end {
            return Err((Expression, op.span));
        }
        self.choice(
            ungrouped,
            at,
            false,
            test,
            vec![
                Alternative {
                    label: Label::Right(operator),
                    body: Some(body),
                },
                Alternative {
                    label: Label::Skip,
                    body: None,
                },
            ],
        )
    }
}
