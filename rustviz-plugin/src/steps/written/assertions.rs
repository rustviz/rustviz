//! Read the ordinary arguments of a comparison. The standard macro
//! supplies the two borrows and the match, including its bindings.
use super::*;
use crate::steps::{
    expansion::{Comparison, Tokens},
    formatting::Consumer,
};

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn comparison(&mut self, e: &hir::Expr<'tcx>, inv: Comparison) -> Check<Expr> {
        let bad = (Expansion, inv.span);
        let site = self.file.written(inv.span)?;
        let tokens = Tokens::read(self.file, inv.span)?;
        let E::Match(t, [arm], hir::MatchSource::Normal) = e.kind else {
            return Err(bad);
        };
        let E::Tup(xs) = t.kind else { return Err(bad) };
        let ctx = e.span.ctxt();
        if xs.len() != 2
            || t.span.ctxt() != ctx
            || arm.guard.is_some()
            || !matches!(arm.pat.kind, P::Tuple([_, _], _))
            || !self.types.expr_ty(e).is_unit()
            || !self.bangs.remove(&tokens.bang)
        {
            return Err(bad);
        }
        let E::Block(block, None) = arm.body.kind else {
            return Err(bad);
        };
        let E::If(test, panic, None) = block.expr.ok_or(bad)?.kind else {
            return Err(bad);
        };
        let test = match (inv.equal, test.kind) {
            (true, E::Unary(hir::UnOp::Not, inside)) => inside,
            (false, _) => test,
            _ => return Err(bad),
        };
        if !block.stmts.is_empty()
            || !matches!(test.kind,E::Binary(op,_,_) if op.node==hir::BinOpKind::Eq)
            || [arm.body.span, panic.span, test.span]
                .iter()
                .any(|s| s.ctxt() != ctx)
        {
            return Err(bad);
        }
        let E::Block(fail, None) = panic.kind else {
            return Err(bad);
        };
        let [_, hir::Stmt {
            kind: S::Semi(call),
            ..
        }] = fail.stmts
        else {
            return Err(bad);
        };
        let (_, _, args) = self.generated_call(call)?;
        let [_, _, _, message] = args else {
            return Err(bad);
        };
        if !matches!(message.kind, E::Path(_))
            || message.span.ctxt() != ctx
            || !self.types.expr_ty(call).is_never()
        {
            return Err(bad);
        }
        let args = self.shared_inputs(xs, ctx, inv.span)?;
        self.charge(tokens.path);
        for (_, row) in FormatInput::scheduled(&args, site.last) {
            *self.transfers.entry(row).or_default() += 1;
        }
        Ok(Expr {
            site,
            ungrouped: site,
            ty: Kind::UNIT,
            form: Form::Format {
                path: tokens.path,
                definition: self.cx.def_path_str(inv.def),
                args,
                format: Consumer::Compare { equal: inv.equal },
            },
        })
    }
}
