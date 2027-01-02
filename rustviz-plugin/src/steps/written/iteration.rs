//! While contributes one extra successor to an ordinary conditional.
//! Read the real test and body through the same roles and readers
//! as an if. The generated exit is checked on the compiler side.
use super::*;
use crate::steps::{
    loops::Syntax,
    roles::{Entry, Input},
};

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn plain_loop(
        &mut self,
        e: &hir::Expr<'tcx>,
        inner: &'tcx hir::Block<'tcx>,
    ) -> Check<Expr> {
        use ty::adjustment::{Adjust, Adjustment};
        let bad = (Branch, e.span);
        source(self.cx, e.hir_id, e.span)?;
        let ty = self.types.expr_ty(e);
        if !(ty.is_never() || ty.is_unit()) || self.iteration.is_some() {
            return Err(bad);
        }
        match (self.positions.entry(e)?, self.types.expr_adjustments(e)) {
            (
                Entry::Value(Input::Tail),
                [Adjustment {
                    kind: Adjust::NeverToAny,
                    ..
                }]
                | [],
            )
            | (Entry::Value(Input::Finish), []) => (),
            _ => return Err((crate::steps::Reason::Adjustment, e.span)),
        }
        let site = self.file.written(e.span)?;
        let ungrouped = self.file.ungrouped(e)?;
        let b = self.block(inner, false, Use::Finish)?;
        if self.iteration.is_some()
            || ty.is_never() != self.breaks.is_empty()
            || ty.is_unit() && !self.types.expr_adjustments(e).is_empty()
        {
            return Err(bad);
        }
        let keyword = self
            .file
            .keyword(ungrouped.start, b.block.start, "loop")
            .ok_or(bad)?;
        self.iteration = Some(Syntax {
            outer: site,
            statement: site,
            expression: site,
            keyword,
            items: None,
            test: None,
            body: b.block,
            breaks: std::mem::take(&mut self.breaks),
            continues: std::mem::take(&mut self.continues),
        });
        self.branching = true;
        Ok(Expr {
            site,
            ungrouped,
            ty: if ty.is_unit() {
                Kind::UNIT
            } else {
                Kind::NEVER
            },
            form: Form::Block(Box::new(b)),
        })
    }

    pub(super) fn iteration(
        &mut self,
        e: &hir::Expr<'tcx>,
        site: Site,
        ungrouped: Site,
        generated: &'tcx hir::Block<'tcx>,
    ) -> Check<Form> {
        let bad = (Branch, e.span);
        let branch = generated.expr.ok_or(bad)?;
        let E::If(test, yes, Some(no)) = branch.kind else {
            return Err(bad);
        };
        if !matches!(
            self.positions.entry(e)?,
            Entry::Value(Input::Finish | Input::Tail)
        ) {
            return Err(bad);
        }
        self.positions.require(branch, Entry::Value(Input::Tail))?;
        if !matches!(
            self.positions.entry(test)?,
            Entry::Value(Input::Finish) | Entry::Condition
        ) {
            return Err(bad);
        }
        self.positions.require(yes, Entry::Value(Input::Finish))?;
        self.positions.require(no, Entry::Value(Input::Finish))?;
        let form = self.conditional(e.span, ungrouped, test, yes, None)?;
        let Form::Choose {
            test,
            negated,
            arms,
            ..
        } = &form
        else {
            return Err(bad);
        };
        let body = arms[0].body.as_ref().ok_or(bad)?.site;
        let test = negated.unwrap_or(test.site);
        let keyword = self
            .file
            .keyword(ungrouped.start, test.start, "while")
            .ok_or(bad)?;
        if self.iteration.is_some() {
            return Err(bad);
        }
        // The enclosing statement supplies its full spelling below.
        self.iteration = Some(Syntax {
            outer: site,
            statement: site,
            expression: site,
            keyword,
            items: None,
            test: Some(test),
            body,
            breaks: std::mem::take(&mut self.breaks),
            continues: std::mem::take(&mut self.continues),
        });
        Ok(form)
    }
}

pub(super) fn locate(scope: &Scope, s: &mut Syntax, at: Span) -> Check<()> {
    if s.diverges() {
        let last = scope.tail.as_ref().map(|e| e.site).or_else(|| {
            scope.statements.last().and_then(|stmt| match &stmt.action {
                Action::Evaluate(e) => Some(e.site),
                _ => None,
            })
        });
        if last != Some(s.expression) || scope.return_end().is_some() {
            return Err((Branch, at));
        }
    }
    s.outer = scope.block;
    s.statement = scope
        .statements
        .iter()
        .find_map(|stmt| {
            matches!(&stmt.action, Action::Evaluate(e) if e.site == s.expression)
                .then_some(stmt.site)
        })
        .or_else(|| {
            scope
                .tail
                .as_ref()
                .filter(|e| e.site == s.expression)
                .and_then(|_| scope.tail_extent())
        })
        .ok_or((Branch, at))?;
    Ok(())
}
impl<'tcx> Reader<'_, 'tcx> {
    // A jumping expression never produces an operand. The enclosing
    // statement or unit arm is still typed, even with no falling path.
    pub(super) fn exiting(&self, e: &hir::Expr<'tcx>) -> Check<()> {
        use ty::adjustment::{Adjust, Adjustment};
        source(self.cx, e.hir_id, e.span)?;
        let valid = match self.types.expr_adjustments(e) {
            [] => true,
            [Adjustment {
                kind: Adjust::NeverToAny,
                target,
            }] => target.is_unit() || target.is_never(),
            _ => false,
        };
        if !valid
            || !self.types.expr_ty(e).is_never()
            || !matches!(
                self.positions.entry(e)?,
                Entry::Value(Input::Tail | Input::Finish)
            )
        {
            return Err((Adjustment, e.span));
        }
        Ok(())
    }

    pub(super) fn leaving(&mut self, e: &hir::Expr<'tcx>, d: hir::Destination) -> Check<Expr> {
        self.exiting(e)?;
        let target = self
            .cx
            .hir_parent_iter(e.hir_id)
            .find_map(|(_, p)| match p {
                hir::Node::Expr(loop_expr) if matches!(loop_expr.kind, E::Loop(..)) => {
                    Some(loop_expr.hir_id)
                }
                _ => None,
            });
        if target.is_none() || d.target_id.ok() != target {
            return Err((Branch, e.span));
        }
        let site = self.file.written(e.span)?;
        let ungrouped = self.file.ungrouped(e)?;
        self.charge(ungrouped);
        let form = if matches!(e.kind, E::Continue(_)) {
            self.continues.push(site);
            Form::Continue
        } else {
            self.breaks.push(site);
            Form::Break
        };
        Ok(Expr {
            site,
            ungrouped,
            ty: Kind::UNIT,
            form,
        })
    }
}
