//! A for loop introduces a private iterator and a public item.
//! Check the resolved HIR, then give the body to the usual reader.
use super::*;
use crate::steps::{
    history::Label,
    loops::{Items, Iterable, Syntax},
    roles::{Entry, Input},
};
use hir::{LangItem as L, MatchSource::ForLoopDesugar as Generated};
use rustc_span::{DesugaringKind, ExpnKind};

pub(super) fn candidate(e: &hir::Expr<'_>) -> bool {
    matches!(
        e.kind,
        E::DropTemps(hir::Expr {
            kind: E::Match(_, _, Generated),
            ..
        })
    )
}

fn resolves(tcx: TyCtxt<'_>, path: &hir::QPath<'_>, item: L) -> bool {
    matches!(path, hir::QPath::Resolved(None, p)
        if matches!(p.res, Res::Def(_, id) if tcx.is_lang_item(id, item)))
}

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn for_loop(&mut self, outer: &hir::Expr<'tcx>) -> Check<Expr> {
        let bad = (Branch, outer.span);
        let E::DropTemps(setup) = outer.kind else {
            return Err(bad);
        };
        let E::Match(call, [arm], Generated) = setup.kind else {
            return Err(bad);
        };
        let E::Call(callee, [head]) = call.kind else {
            return Err(bad);
        };
        let E::Path(ref into) = callee.kind else {
            return Err(bad);
        };
        let P::Binding(hir::BindingMode::MUT, it, _, None) = arm.pat.kind else {
            return Err(bad);
        };
        let E::Loop(wrap, _, hir::LoopSource::ForLoop, _) = arm.body.kind else {
            return Err(bad);
        };
        let [statement] = wrap.stmts else {
            return Err(bad);
        };
        let S::Expr(dispatch) = statement.kind else {
            return Err(bad);
        };
        let E::Match(next, [empty, full], Generated) = dispatch.kind else {
            return Err(bad);
        };
        let E::Call(callee, [receiver]) = next.kind else {
            return Err(bad);
        };
        let E::Path(ref advance) = callee.kind else {
            return Err(bad);
        };
        let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Mut, iter) = receiver.kind else {
            return Err(bad);
        };
        let E::Path(ref variable) = iter.kind else {
            return Err(bad);
        };
        let P::Struct(ref none, [], None) = empty.pat.kind else {
            return Err(bad);
        };
        let E::Break(target, None) = empty.body.kind else {
            return Err(bad);
        };
        let P::Struct(ref some, [field], None) = full.pat.kind else {
            return Err(bad);
        };
        let E::Block(block, None) = full.body.kind else {
            return Err(bad);
        };
        let origin = outer.span.ctxt().outer_expn_data();
        if self.iteration.is_some()
            || !matches!(origin.kind, ExpnKind::Desugaring(DesugaringKind::ForLoop))
            || !matches!(
                self.positions.entry(outer)?,
                Entry::Value(Input::Tail | Input::Finish)
            )
            || !self.types.expr_ty(outer).is_unit()
            || !self.types.expr_adjustments(outer).is_empty()
            || [arm, empty, full].iter().any(|a| a.guard.is_some())
            || wrap.expr.is_some()
            || wrap.targeted_by_break
            || !resolves(self.cx, into, L::IntoIterIntoIter)
            || !resolves(self.cx, advance, L::IteratorNext)
            || !resolves(self.cx, none, L::OptionNone)
            || !resolves(self.cx, some, L::OptionSome)
            || self.types.qpath_res(variable, iter.hir_id) != Res::Local(it)
            || target.target_id != Ok(arm.body.hir_id)
            || target.label.is_some()
        {
            return Err(bad);
        }
        source(self.cx, outer.hir_id, origin.call_site)?;
        let site = self.file.written(origin.call_site)?;
        let body = self.file.written(block.span)?;
        let input = self.file.site(head.span).ok_or(bad)?;
        let (source, setup) = self.iterable(head)?;
        let slot = self.bind(field.pat, field.pat.span, body)?;
        let binding = self.bindings[slot].token;
        let keyword = self
            .file
            .keyword(site.start, binding.start, "for")
            .ok_or(bad)?;
        if self.types.pat_ty(field.pat) != self.cx.types.i32
            || binding.end > input.start
            || input.end > body.start
            || site.end != body.end
        {
            return Err((Pattern, field.pat.span));
        }
        self.charge(binding);
        self.activate(slot);
        let yes = self.expr(full.body, Use::Finish)?;
        self.visible
            .get_mut(&self.bindings[slot].name)
            .unwrap()
            .pop();
        if self.iteration.is_some() || yes.ty != Kind::UNIT {
            return Err(bad);
        }
        let test = Box::new(Expr {
            site: input,
            ungrouped: input,
            ty: kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.expr_ty(next),
                origin.call_site,
            )?,
            form: Form::Next { setup },
        });
        let form = self.choice(
            site,
            test,
            None,
            vec![
                Alternative {
                    label: Label::Then,
                    body: Some(yes),
                },
                Alternative {
                    label: Label::Skip,
                    body: None,
                },
            ],
        )?;
        self.iteration = Some(Syntax {
            outer: site,
            statement: site,
            expression: site,
            keyword,
            items: Some(Items {
                head: input,
                binding,
                source,
            }),
            test: Some(input),
            body,
            breaks: std::mem::take(&mut self.breaks),
            continues: std::mem::take(&mut self.continues),
        });
        Ok(Expr {
            site,
            ungrouped: site,
            ty: Kind::UNIT,
            form,
        })
    }

    fn iterable(&mut self, head: &hir::Expr<'tcx>) -> Check<(Iterable, Vec<Expr>)> {
        let bad = (Branch, head.span);
        if !matches!(
            head.span.ctxt().outer_expn_data().kind,
            ExpnKind::Desugaring(DesugaringKind::RangeExpr)
        ) || !self.types.expr_adjustments(head).is_empty()
        {
            return Err(bad);
        }
        let (inclusive, inputs) = match head.kind {
            E::Struct(ref path, [start, end], hir::StructTailExpr::None)
                if resolves(self.cx, path, L::Range)
                    && start.ident.name.as_str() == "start"
                    && end.ident.name.as_str() == "end" =>
            {
                (false, [start.expr, end.expr])
            }
            E::Call(
                hir::Expr {
                    kind: E::Path(path),
                    ..
                },
                [start, end],
            ) if resolves(self.cx, path, L::RangeInclusiveNew) => (true, [start, end]),
            _ => return Err(bad),
        };
        let mut setup = vec![];
        for bound in inputs {
            self.positions.require(
                bound,
                Entry::Value(if inclusive {
                    Input::Call
                } else {
                    Input::Argument
                }),
            )?;
            if self.types.expr_ty(bound) != self.cx.types.i32 {
                return Err((Type, bound.span));
            }
            setup.push(self.expr(bound, Use::Argument)?);
        }
        Ok((Iterable::Range { inclusive }, setup))
    }
}
