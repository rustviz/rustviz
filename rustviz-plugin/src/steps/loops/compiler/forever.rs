//! An adjustment from never requests a destination of type !.
//! Only the discarding or tail expression can open that storage.
//! Its declaration never authorizes an assignment, read or close.
use super::*;
use rustc_hir::{self as hir, ExprKind as E, StmtKind};
use rustc_middle::ty::adjustment::{Adjust, Adjustment};
use rustc_span::Span;

pub(super) fn read<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    id: LocalDefId,
    outer: &hir::Block<'_>,
    e: &hir::Expr<'t>,
    statement: Span,
) -> Result<(Syntax, rustc_span::SyntaxContext)> {
    let E::Loop(b, _, hir::LoopSource::Loop, _) = e.kind else {
        bail!("not a plain loop")
    };
    let root = tcx.hir_body_owned_by(id).value;
    let types = tcx.typeck(id);
    let destination = tcx
        .fn_sig(id)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder()
        .output();
    let adjusted = |x: &hir::Expr<'_>| {
        types.expr_ty(x).is_never()
            && match types.expr_adjustments(x) {
                [] => destination.is_never(),
                [Adjustment {
                    kind: Adjust::NeverToAny,
                    target,
                }] => *target == destination,
                _ => false,
            }
    };
    let (breaks, continues) = outline::departures(tcx, file, id, e, b)?;
    let tail = outer.expr.is_some_and(|x| x.hir_id == e.hir_id);
    if !breaks.is_empty() {
        ensure!(
            types.expr_ty(e).is_unit() && types.expr_adjustments(e).is_empty(),
            "break destination"
        );
    } else if tail {
        ensure!(
            adjusted(e)
                && types.expr_ty(root) == destination
                && (types.expr_adjustments(root).is_empty()
                    || destination.is_never() && adjusted(root)),
            "tail conversion"
        );
    } else {
        ensure!(
            outer.expr.is_none()
                && outer
                    .stmts
                    .last()
                    .is_some_and(|s| matches!(s.kind,StmtKind::Semi(x) if x.hir_id == e.hir_id))
                && types.expr_adjustments(e).is_empty()
                && adjusted(root),
            "discard conversion"
        );
    }
    for block in [outer, b] {
        ensure!(
            !block.targeted_by_break && matches!(block.rules, hir::BlockCheckMode::DefaultBlock),
            "control block"
        );
    }
    let site = |span| file.original_site(span).context("loop span");
    let body = site(b.span)?;
    let expression = site(e.span)?;
    let keyword = file
        .keyword(expression.start, body.start, "loop")
        .context("loop keyword")?;
    Ok((
        Syntax {
            outer: site(outer.span)?,
            statement: site(statement)?,
            expression,
            keyword,
            items: None,
            test: None,
            body,
            breaks,
            continues,
        },
        e.span.ctxt(),
    ))
}

pub(super) fn storage(
    file: &File,
    b: &Body<'_>,
    s: &Syntax,
    before: BasicBlock,
) -> Result<Option<(mir::Location, mir::Local)>> {
    let discard = s.statement.end > s.expression.end;
    let mut expected = vec![];
    if !b.return_ty().is_never() {
        expected.push((if discard { s.outer } else { s.expression }, true, !discard));
    }
    if discard {
        expected.push((s.expression, false, true));
    }
    let mut live = None;
    for (l, d) in b
        .local_decls
        .iter_enumerated()
        .skip(1)
        .filter(|(_, d)| d.ty.is_never())
    {
        // A NeverToAny inside the body has its own destination.
        // The conversion census checks its exact source and storage.
        if !s.continues.is_empty()
            && file
                .site(d.source_info.span)
                .is_some_and(|at| s.in_body(at.start))
        {
            continue;
        }
        let (at, mutable, opens) = expected
            .first()
            .copied()
            .context("extra never destination")?;
        expected.remove(0);
        ensure!(
            !d.is_user_variable()
                && l.index() > b.arg_count
                && d.mutability.is_mut() == mutable
                && file.site(d.source_info.span) == Some(at),
            "never declaration"
        );
        if opens {
            live = Some(l);
        }
    }
    ensure!(expected.is_empty(), "missing never declaration");
    let mut marker = None;
    for (block, row) in b.basic_blocks.iter_enumerated() {
        ensure!(
            !matches!(row.terminator().kind, T::Return),
            "return from a loop without an exit"
        );
        for (statement_index, stmt) in row.statements.iter().enumerate() {
            if let S::StorageLive(l) = stmt.kind {
                if !b.local_decls[l].ty.is_never() {
                    continue;
                }
                ensure!(
                    Some(l) == live
                        && marker.is_none()
                        && block == before
                        && file.site(stmt.source_info.span) == Some(s.expression),
                    "opening never storage"
                );
                marker = Some((
                    mir::Location {
                        block,
                        statement_index,
                    },
                    l,
                ));
            }
        }
    }
    ensure!(live.is_some() == marker.is_some(), "missing never marker");
    Ok(marker)
}
