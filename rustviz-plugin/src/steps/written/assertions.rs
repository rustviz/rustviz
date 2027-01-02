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

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn assertion(&mut self, e: &hir::Expr<'tcx>, span: Span) -> Check<Expr> {
        let bad = (Expansion, span);
        let site = self.file.written(span)?;
        let tokens = Tokens::read(self.file, span)?;
        let input = crate::steps::expansion::assertion_input(e).ok_or(bad)?;
        let E::If(_, failure, None) = e.kind else {
            return Err(bad);
        };
        let E::Block(body, None) = failure.kind else {
            return Err(bad);
        };
        let call = body.expr.ok_or(bad)?;
        let (panic, _, args) = self.generated_call(call)?;
        let ctx = e.span.ctxt();
        if !body.stmts.is_empty()
            || [failure.span, call.span].iter().any(|s| s.ctxt() != ctx)
            || !self.types.expr_ty(call).is_never()
            || !self.types.expr_ty(e).is_unit()
            || !self.types.expr_ty(input).is_bool()
            || !self.types.expr_adjustments(input).is_empty()
            || panic.is_local()
            || self.cx.crate_name(panic.krate).as_str() != "core"
            || self.cx.def_path(panic).to_string_no_crate_verbose() != "::panicking::panic"
            || !matches!(args,[hir::Expr {kind:E::Lit(l),..}] if matches!(l.node, rustc_ast::LitKind::Str(..)))
            || !self.bangs.remove(&tokens.bang)
        {
            return Err(bad);
        }
        let mut words = tokens.body.as_slice();
        if let [rest @ .., (K::Comma, _)] = words {
            words = rest;
        }
        if words.first().map(|(_, s)| s.lo()) != Some(input.span.lo())
            || words.last().map(|(_, s)| s.hi()) != Some(input.span.hi())
        {
            return Err(bad);
        }
        let test = require(self.expr_in(input, Some(Use::Finish))?, true).ok_or(bad)?;
        Ok(Expr {
            site,
            ungrouped: site,
            ty: Kind::UNIT,
            form: Form::Calculate {
                op: Operator::Assert,
                args: vec![test],
            },
        })
    }
}

// Project the already checked expression onto its requested exit.
// A forced conjunction (or disjunction under !) is a sequence.
// Any ordinary alternative is still the original Choose.
fn require(mut e: Expr, yes: bool) -> Option<Expr> {
    use crate::steps::history::Label;
    e.form = match e.form {
        Form::Calculate {
            op: Operator::Not,
            mut args,
        } => {
            let inner = require(args.pop()?, !yes)?;
            Form::Calculate {
                op: Operator::Not,
                args: vec![inner],
            }
        }
        Form::Choose {
            test,
            mut arms,
            dispatch,
            reversed,
            outgoing,
        } => {
            if let Label::Right(op) = arms.first()?.label {
                let right = require(arms[0].body.take()?, yes)?;
                if yes == op.continues() {
                    let left = require(*test, yes)?;
                    return Some(Expr {
                        form: Form::Calculate {
                            op: Operator::Both(op, dispatch),
                            args: vec![left, right],
                        },
                        ..e
                    });
                }
                arms[0].body = Some(right);
            }
            Form::Choose {
                test,
                arms,
                dispatch,
                reversed,
                outgoing,
            }
        }
        other => other,
    };
    Some(e)
}
