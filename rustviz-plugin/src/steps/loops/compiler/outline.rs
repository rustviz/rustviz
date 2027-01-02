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
            && types.expr_ty(yes).is_unit()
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
    Ok((
        Syntax {
            outer: real(outer.span)?,
            statement: real(statement)?,
            expression,
            keyword,
            test: Some(test),
            body,
        },
        context,
    ))
}
