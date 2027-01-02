//! Recover the language-provided arms in typed HIR. No statements
//! inside the loop get their own reader. Outline and Machine read
//! the condition, body and surrounding statements on each visit.
use super::*;
use rustc_hir::{self as hir, ExprKind as E, StmtKind as S};
use rustc_span::{DesugaringKind, ExpnKind};

fn loops<'t>(
    tcx: TyCtxt<'t>,
    id: LocalDefId,
) -> impl Iterator<Item = (&'t hir::Block<'t>, &'t hir::Expr<'t>, rustc_span::Span)> {
    let root = tcx.hir_body_owned_by(id).value;
    let E::Block(block, _) = root.kind else {
        unreachable!("function body")
    };
    block
        .stmts
        .iter()
        .filter_map(|s| match s.kind {
            S::Semi(e) | S::Expr(e) => Some((e, s.span)),
            _ => None,
        })
        .chain(block.expr.map(|e| (e, e.span)))
        .filter_map(move |(expr, span)| {
            let e = match expr.kind {
                E::Ret(Some(arg)) => arg,
                _ => expr,
            };
            matches!(
                e.kind,
                E::Loop(_, _, hir::LoopSource::While | hir::LoopSource::Loop, _)
            )
            .then_some((block, e, span))
        })
}

pub(in crate::steps) fn candidate(tcx: TyCtxt<'_>, id: LocalDefId) -> bool {
    matches!(tcx.hir_body_owned_by(id).value.kind, E::Block(..)) && loops(tcx, id).next().is_some()
}

pub(super) fn read(
    tcx: TyCtxt<'_>,
    file: &File,
    id: LocalDefId,
) -> Result<(Syntax, rustc_span::SyntaxContext)> {
    let mut candidates = loops(tcx, id);
    let (outer, e, statement) = candidates.next().context("missing while")?;
    ensure!(candidates.next().is_none(), "additional header");
    if matches!(e.kind, E::Loop(_, _, hir::LoopSource::Loop, _)) {
        return forever::read(tcx, file, id, outer, e, statement);
    }
    let E::Loop(wrap, _, hir::LoopSource::While, header) = e.kind else {
        bail!("loop")
    };
    let context = header.ctxt();
    let mark = context.outer_expn_data();
    let real = |span: rustc_span::Span| file.original_site(span).context("source position");
    let expression = real(e.span)?;
    let origin = real(mark.call_site)?;
    ensure!(
        matches!(mark.kind, ExpnKind::Desugaring(DesugaringKind::WhileLoop))
            && expression.start <= origin.start
            && origin.end <= expression.end,
        "while origin"
    );
    let branch = wrap.expr.context("while dispatch")?;
    let E::If(test, yes, Some(no)) = branch.kind else {
        bail!("while switch")
    };
    let E::Block(inner, None) = yes.kind else {
        bail!("body block")
    };
    let E::Block(exit, None) = no.kind else {
        bail!("exit block")
    };
    let [stmt] = exit.stmts else {
        bail!("synthetic exit")
    };
    let S::Expr(jump) = stmt.kind else {
        bail!("jump statement")
    };
    let E::Break(destination, None) = jump.kind else {
        bail!("jump")
    };
    ensure!(
        destination.label.is_none()
            && destination.target_id == Ok(e.hir_id)
            && exit.expr.is_none()
            && wrap.stmts.is_empty(),
        "synthetic target"
    );
    for b in [outer, wrap, inner, exit] {
        ensure!(
            !b.targeted_by_break && matches!(b.rules, hir::BlockCheckMode::DefaultBlock),
            "unexpected block"
        );
    }
    for span in [
        wrap.span,
        branch.span,
        no.span,
        exit.span,
        stmt.span,
        jump.span,
    ] {
        ensure!(
            span.ctxt() == context && file.site(span) == Some(origin),
            "generated span"
        );
    }
    let types = tcx.typeck(id);
    ensure!(
        types.expr_ty(test).is_bool()
            && types.expr_ty(e).is_unit()
            && types.expr_ty(branch).is_unit()
            && (types.expr_ty(yes).is_unit()
                || (types.expr_ty(yes).is_never()
                    && matches!(types.expr_adjustments(yes), [rustc_middle::ty::adjustment::Adjustment{kind:rustc_middle::ty::adjustment::Adjust::NeverToAny,target}] if target.is_unit())))
            && types.expr_ty(jump).is_never(),
        "while type"
    );
    let body = real(inner.span)?;
    let test = real(match test.kind {
        E::Let(l) => l.init.span,
        _ => test.span,
    })?;
    let keyword = file
        .keyword(origin.start, test.start, "while")
        .context("keyword")?;
    ensure!(
        test.end <= body.start && body.end == origin.end,
        "body or test"
    );
    let (breaks, continues) = departures(tcx, file, id, e, inner)?;
    Ok((
        Syntax {
            outer: real(outer.span)?,
            statement: real(statement)?,
            expression,
            keyword,
            test: Some(test),
            body,
            breaks,
            continues,
        },
        context,
    ))
}
pub(super) fn departures<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    def: LocalDefId,
    e: &hir::Expr<'t>,
    block: &'t hir::Block<'t>,
) -> Result<(Vec<Site>, Vec<Site>)> {
    use hir::intravisit::{self, Visitor};
    use rustc_middle::ty::adjustment::{Adjust, Adjustment};
    #[derive(Default)]
    struct Jumps<'t>(Vec<&'t hir::Expr<'t>>);
    impl<'t> Visitor<'t> for Jumps<'t> {
        fn visit_expr(&mut self, e: &'t hir::Expr<'t>) {
            if matches!(e.kind, E::Break(..) | E::Continue(_)) && !e.span.from_expansion() {
                self.0.push(e);
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut all = Jumps::default();
    all.visit_block(block);
    let types = tcx.typeck(def);
    let mut breaks = Vec::new();
    let mut continues = Vec::new();
    for x in all.0 {
        let (to, sites) = match x.kind {
            E::Break(to, None) => (to, &mut breaks),
            E::Continue(to) => (to, &mut continues),
            _ => bail!("value at a break"),
        };
        ensure!(
            to.target_id == Ok(e.hir_id) && types.expr_ty(x).is_never(),
            "jump target"
        );
        match types.expr_adjustments(x) {
            [] => (),
            [Adjustment {
                kind: Adjust::NeverToAny,
                target,
            }] if target.is_unit() || target.is_never() => (),
            _ => bail!("jump conversion"),
        }
        sites.push(file.original_site(x.span).context("no jump origin")?);
    }
    Ok((breaks, continues))
}

// MIR can discard whole statements following an unconditional jump.
// The function's interface check still covers their declarations.
pub(in crate::steps) fn local_calls(
    tcx: TyCtxt<'_>,
    id: LocalDefId,
) -> Vec<(LocalDefId, rustc_span::Span)> {
    use hir::intravisit::{self, Visitor};
    use rustc_middle::ty;
    #[derive(Default)]
    struct Calls<'t>(Vec<&'t hir::Expr<'t>>);
    impl<'t> Visitor<'t> for Calls<'t> {
        fn visit_expr(&mut self, e: &'t hir::Expr<'t>) {
            if matches!(e.kind, E::Call(..) | E::MethodCall(..)) && !e.span.from_expansion() {
                self.0.push(e);
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut calls = Calls::default();
    calls.visit_expr(tcx.hir_body_owned_by(id).value);
    let types = tcx.typeck(id);
    calls
        .0
        .into_iter()
        .filter_map(|e| {
            let def = match e.kind {
                E::Call(head, _) => {
                    let ty::FnDef(def, _) = *types.expr_ty(head).kind() else {
                        return None;
                    };
                    def
                }
                E::MethodCall(..) => types.type_dependent_def_id(e.hir_id)?,
                _ => return None,
            };
            use rustc_hir::def::DefKind;
            if !matches!(tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn) {
                return None;
            }
            Some((def.as_local()?, e.span))
        })
        .collect()
}
