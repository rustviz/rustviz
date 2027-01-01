//! While contributes one extra successor to an ordinary conditional.
//! Read the real test and body through the same roles and readers
//! as an if. The generated exit is checked on the compiler side.
use super::*;
use crate::steps::{
    loops::Syntax,
    roles::{Entry, Input},
};

impl<'tcx> Reader<'_, 'tcx> {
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
            test,
            body,
        });
        Ok(form)
    }
}

pub(super) fn locate(scope: &Scope, s: &mut Syntax, at: Span) -> Check<()> {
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
