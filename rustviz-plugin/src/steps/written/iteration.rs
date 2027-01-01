//! Classify the written body before following the generated if.
//! Desugaring is checked separately on the instruction side.
use super::*;
use crate::steps::loops::{Action as Item, Operation, Syntax};

fn significant(text: &str) -> impl Iterator<Item = K> + '_ {
    tokenize(text, FrontmatterAllowed::No).filter_map(|t| match t.kind {
        K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => None,
        kind => Some(kind),
    })
}

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn iteration(
        &mut self,
        outer: &'tcx hir::Block<'tcx>,
        result: &Kind,
    ) -> Check<Option<(Syntax, Scope)>> {
        let mut boundaries = self.file.statements(outer.span)?;
        let (expr, semi) = match (outer.stmts, outer.expr) {
            ([], Some(e)) => (e, None),
            ([s], None) => match s.kind {
                S::Semi(e) => (e, Some(s)),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let E::Loop(generated, None, hir::LoopSource::While, _) = expr.kind else {
            return Ok(None);
        };
        use crate::steps::roles::{Entry, Input};
        self.positions.require(
            expr,
            Entry::Value(if semi.is_some() {
                Input::Finish
            } else {
                Input::Tail
            }),
        )?;
        let bad = (Branch, expr.span);
        self.positions
            .require(generated.expr.ok_or(bad)?, Entry::Value(Input::Tail))?;
        let [condition, owner] = &self.bindings[..] else {
            return Err(bad);
        };
        if condition.ty != Kind::Value(Ground::Bool)
            || condition.mutable
            || owner.ty != Kind::STRING
            || !owner.mutable
            || condition.name == owner.name
            || *result != Kind::UNIT
            || outer.targeted_by_break
            || !matches!(outer.rules, hir::BlockCheckMode::DefaultBlock)
        {
            return Err(bad);
        }
        source(self.cx, outer.hir_id, outer.span)?;
        let outside = boundaries.block;
        let statement = match semi {
            Some(s) => {
                source(self.cx, s.hir_id, s.span)?;
                boundaries.next(s)?
            }
            None => boundaries.tail()?,
        };
        let expression = self.plain(expr)?;
        let E::If(test, yes, _) = generated.expr.ok_or(bad)?.kind else {
            return Err(bad);
        };
        self.positions.require(test, Entry::Value(Input::Finish))?;
        self.positions.require(yes, Entry::Value(Input::Finish))?;
        let E::Block(block, None) = yes.kind else {
            return Err(bad);
        };
        let Place { slot: 0, token } = self.place(test)? else {
            return Err(bad);
        };
        let body = self.plain(yes)?;
        let keyword = self
            .file
            .keyword(expression.start, token.start, "while")
            .ok_or(bad)?;
        if expression.start != keyword.start
            || expression.end != body.end
            || statement.start != keyword.start
            || self.file.written(test.span)? != token
            || !significant(&self.file.text[keyword.end..token.start]).eq([])
            || !significant(&self.file.text[token.end..body.start]).eq([])
            || !significant(&self.file.text[expression.end..statement.end])
                .eq(semi.map(|_| K::Semi))
            || block.stmts.len() > 2
            || block.expr.is_some()
        {
            return Err(bad);
        }

        // The real condition and body are the two written parts of
        // an ordinary choice. Only the continuation differs.
        let form = self.conditional(expr.span, expression, test, yes, None)?;
        let Form::Choose { arms, .. } = &form else {
            return Err(bad);
        };
        let Some(Expr {
            form: Form::Block(parsed),
            ..
        }) = &arms[0].body
        else {
            return Err(bad);
        };
        let mut actions = vec![];
        for (stmt, hir_stmt) in parsed.statements.iter().zip(block.stmts) {
            let S::Semi(written) = hir_stmt.kind else {
                return Err(bad);
            };
            let Action::Evaluate(e) = &stmt.action else {
                return Err(bad);
            };
            let (op, var, rhs, call) = match (&e.form, written.kind) {
                (Form::Assign { target, value }, E::Assign(_, rhs, _)) if !target.through => {
                    (Operation::Replace, target.place, rhs, &**value)
                }
                (Form::Call { args, .. }, E::Call(..)) => {
                    let [Expr {
                        form: Form::Read(input),
                        ..
                    }] = &args[..]
                    else {
                        return Err(bad);
                    };
                    (Operation::Take, *input, written, e)
                }
                _ => return Err(bad),
            };
            let Form::Call {
                path,
                definition,
                args,
                text: None,
            } = &call.form
            else {
                return Err(bad);
            };
            let E::Call(f, _) = rhs.kind else {
                return Err(bad);
            };
            let E::Path(hir::QPath::Resolved(None, p)) = f.kind else {
                return Err(bad);
            };
            if !matches!(p.res, Res::Def(DefKind::Fn, id) if id.is_local())
                || args.len() != usize::from(op == Operation::Take)
                || var.slot != 1
                || self.file.written(f.span)? != *path
                || call.site.start != path.start
                || e.site.start != stmt.site.start
                || e.site.end != call.site.end
                || !significant(&self.file.text[call.site.end..stmt.site.end]).eq([K::Semi])
            {
                return Err(bad);
            }
            let tok = |a, b| significant(&self.file.text[a..b]);
            match op {
                Operation::Replace => {
                    if e.site.start != var.token.start
                        || !tok(var.token.end, path.start).eq([K::Eq])
                        || !tok(path.end, call.site.end).eq([K::OpenParen, K::CloseParen])
                    {
                        return Err(bad);
                    }
                }
                Operation::Take => {
                    let mut suffix = tok(var.token.end, call.site.end).peekable();
                    suffix.next_if_eq(&K::Comma);
                    if !tok(path.end, var.token.start).eq([K::OpenParen])
                        || !suffix.eq([K::CloseParen])
                    {
                        return Err(bad);
                    }
                }
            }
            actions.push(Item {
                kind: op,
                variable: var.token,
                helper: *path,
                definition: definition.clone(),
                call: call.site,
                statement: stmt.site,
            });
        }
        let value = Expr {
            site: expression,
            ungrouped: expression,
            ty: Kind::UNIT,
            form,
        };
        let mut scope = Scope {
            block: outside,
            statements: vec![],
            tail: None,
            outgoing: None,
            enclosure: None,
        };
        if semi.is_some() {
            scope.statements.push(Statement {
                site: statement,
                complete: expression,
                action: Action::Evaluate(value),
            });
        } else {
            scope.tail = Some(value);
            scope.enclosure = Some(Enclosure::TailStatement(expression));
        }
        Ok(Some((
            Syntax {
                outer: outside,
                statement,
                expression,
                keyword,
                test: token,
                body,
                actions,
            },
            scope,
        )))
    }
}
