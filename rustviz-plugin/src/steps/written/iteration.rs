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
        if !self.types.expr_ty(e).is_never() || self.iteration.is_some() {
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
        if self.iteration.is_some() {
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
            test: None,
            body: b.block,
        });
        self.branching = true;
        Ok(Expr {
            site,
            ungrouped,
            ty: Kind::NEVER,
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
            test: Some(test),
            body,
        });
        Ok(form)
    }
}

pub(super) fn locate(scope: &Scope, s: &mut Syntax, at: Span) -> Check<()> {
    if s.test.is_none() {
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
