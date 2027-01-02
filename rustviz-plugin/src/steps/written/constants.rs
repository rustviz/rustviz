//! A closed constant has no input from the classroom program. The
//! instruction reader must also find the actual promoted constant.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn closed_field(&self, e: &hir::Expr<'tcx>) -> bool {
        self.closed(e)
            || !e.span.from_expansion()
                && self.types.expr_adjustments(e).is_empty()
                && matches!(e.kind, E::Lit(l) if matches!(l.node,rustc_ast::LitKind::Str(..)))
    }

    pub(super) fn closed_product(&self, e: &hir::Expr<'tcx>) -> bool {
        if e.span.from_expansion() || !self.types.expr_adjustments(e).is_empty() {
            return false;
        }
        let constructor = |head: &hir::Expr<'tcx>| {
            matches!(head.kind, E::Path(ref q) if !head.span.from_expansion()
                && matches!(self.types.qpath_res(q,head.hir_id), Res::Def(DefKind::Ctor(..),_)))
        };
        match e.kind {
            E::Tup(fields) => fields.iter().all(|arg| self.closed_field(arg)),
            E::Struct(_, fields, hir::StructTailExpr::None) => {
                fields.iter().all(|f| self.closed_field(f.expr))
            }
            E::Call(head, fields) => {
                constructor(head) && fields.iter().all(|arg| self.closed_field(arg))
            }
            E::Path(_) => constructor(e),
            _ => false,
        }
    }

    pub(super) fn value_under_address(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        if !self.closed_product(e) {
            return self.expr(e);
        }
        let site = self.plain(e)?;
        Ok(Expr {
            site,
            ungrouped: self.file.ungrouped(e)?,
            ty: kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.expr_ty(e),
                e.span,
            )?,
            form: Form::Literal(site),
        })
    }

    pub(super) fn closed(&self, e: &hir::Expr<'tcx>) -> bool {
        if e.span.from_expansion()
            || !self.types.expr_adjustments(e).is_empty()
            || self.types.type_dependent_def_id(e.hir_id).is_some()
        {
            return false;
        }
        let ty = self.types.expr_ty(e);
        if !(ty.is_integral() || ty.is_floating_point() || ty.is_bool() || ty.is_char()) {
            return self.closed_product(e);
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
        self.plain(e)?;
        self.constant_target(e, target, ty)
    }

    // A comparison has already checked the extra autoref.
    pub(super) fn constant_target(
        &mut self,
        e: &hir::Expr<'tcx>,
        target: &hir::Expr<'tcx>,
        ty: Kind,
    ) -> Check<Expr> {
        let site = self.file.written(e.span)?;
        self.positions.require(target, Entry::Address)?;
        let value = self.value_under_address(target)?;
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
