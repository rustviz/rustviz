//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
mod views;
use super::*;
use crate::steps::history::{Action, Constructor, Field};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::ty;

#[derive(Default)]
struct Expressions<'tcx>(Vec<&'tcx hir::Expr<'tcx>>);

impl<'tcx> Visitor<'tcx> for Expressions<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if e.span.from_expansion() {
            // The invocation can end a loan. Its generated calls
            // have separate compiler witnesses.
            self.0.push(e);
            crate::steps::expansion::visit_written_inputs(e, self);
            return;
        }
        if matches!(
            e.kind,
            E::Struct(..)
                | E::Call(..)
                | E::MethodCall(..)
                | E::Tup(..)
                | E::Path(..)
                | E::Binary(..)
                | E::AssignOp(..)
                | E::Unary(hir::UnOp::Neg | hir::UnOp::Deref, _)
        ) {
            self.0.push(e);
        }
        intravisit::walk_expr(self, e);
    }
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Some(Ok(proof)) = &record.proof else {
        return Ok(());
    };
    let proof = proof
        .single()
        .context("input check needs a straight history")?;
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    for event in &proof.observed.events {
        let span = match &event.action {
            Action::Build { shape, site, .. }
                if matches!(
                    shape.constructor,
                    Constructor::Tuple | Constructor::Struct | Constructor::Variant { .. }
                ) =>
            {
                *site
            }
            Action::Compute { site, .. } => *site,
            Action::Load {
                source,
                implicit: false,
                ..
            } => {
                ensure!(
                    loads
                        .insert(source.token.start, (source.token, event.row))
                        .is_none(),
                    "two reads through one star"
                );
                continue;
            }
            Action::Complete { call } => {
                let call = proof.observed.events.get(*call).context("missing call")?;
                let Action::Call { path, .. } = call.action else {
                    bail!("completion without a call")
                };
                ensure!(
                    returns
                        .insert(path.start, (path, event.row, &call.action))
                        .is_none(),
                    "two returns from one call"
                );
                continue;
            }
            _ => continue,
        };
        ensure!(
            wanted
                .insert((span.start, span.end), (span, &event.action))
                .is_none(),
            "two producers at one expression"
        );
    }
    if wanted.is_empty() && returns.is_empty() && loads.is_empty() {
        return Ok(());
    }
    let types = tcx.typeck(record.def);
    let mut syntax = Expressions::default();
    syntax.visit_body(tcx.hir_body_owned_by(record.def));
    for e in syntax.0 {
        let Some(at) = locate(e.span.source_callsite()) else {
            continue;
        };
        if let E::Unary(hir::UnOp::Deref, base) = e.kind {
            if let Some(ptr) = locate(base.span) {
                if let Some((_, &(name, row))) = loads.range(ptr.start..ptr.end).next() {
                    let (head, op) = leading(file, at)?;
                    ensure!(
                        op == "*" && name.end <= ptr.end && end_row(file, at, head)? == row,
                        "wrong date of copy through a pointer"
                    );
                    loads.remove(&name.start);
                }
            }
        }
        // Find the name in the callee, independently of the grouping
        // recorded for this expression and its list of arguments.
        let callee = match e.kind {
            _ if e.span.from_expansion() => returns.contains_key(&at.start).then_some(at),
            E::Call(f, _) => locate(f.span),
            E::MethodCall(s, ..) => locate(s.ident.span),
            E::Binary(..) | E::AssignOp(..) if types.type_dependent_def_id(e.hir_id).is_some() => {
                let span = match e.kind {
                    E::Binary(op, ..) => op.span,
                    E::AssignOp(op, ..) => op.span,
                    _ => unreachable!(),
                };
                let operator = locate(span).context("unlocated operator")?;
                let &(path, _, action) = returns
                    .get(&operator.start)
                    .context("operator without completion")?;
                let def = types
                    .type_dependent_def_id(e.hir_id)
                    .context("missing definition")?;
                ensure!(path == operator, "wrong operator extent");
                let actual = crate::steps::lowered::classify(tcx, file, types.expr_ty(e), e.span)
                    .map_err(|_| anyhow::anyhow!("unknown operator result"))?;
                ensure!(
                    matches!(action,
                    Action::Call{definition,args,result,format:None,..} if definition==&tcx.def_path_str(def)
                    && args.len()==2 && *result==actual),
                    "wrong operator result or definition"
                );
                Some(operator)
            }
            _ => None,
        };
        if let Some(head) = callee {
            if let Some((_, &(path, row, call))) = returns.range(head.start..head.end).next() {
                views::check(tcx, file, types, e, call, &proof.observed, &locate)?;
                ensure!(
                    path.end <= head.end && end_row(file, at, path.start)? == row,
                    "wrong call completion"
                );
                returns.remove(&path.start);
            }
        }
        if e.span.from_expansion() {
            continue;
        }
        let Some((claimed, action)) = wanted.remove(&(at.start, at.end)) else {
            continue;
        };
        ensure!(at == claimed, "expression rows");
        let Action::Build { fields, .. } = action else {
            ensure!(
                matches!(
                    e.kind,
                    E::Binary(..) | E::AssignOp(..) | E::Unary(hir::UnOp::Neg, _)
                ),
                "calculation without an operator"
            );
            continue;
        };
        let input = |arg: &hir::Expr<'_>, field: &Field| -> Result<()> {
            ensure!(
                locate(arg.span.source_callsite()) == Some(field.expression),
                "incomplete field expression"
            );
            Ok(())
        };
        match e.kind {
            E::Struct(q, written, hir::StructTailExpr::None) => {
                let ty::Adt(def, _) = *types.expr_ty(e).kind() else {
                    bail!("not a record")
                };
                let variant = def.variant_of_res(types.qpath_res(q, e.hir_id));
                ensure!(
                    fields.len() == variant.fields.len() && written.len() == fields.len(),
                    "wrong field count"
                );
                for (arg, item) in written.iter().zip(fields) {
                    let given = &item.field;
                    let position = types.field_index(arg.hir_id);
                    let declared = variant.fields.get(position).context("unknown field")?;
                    // The compiler resolves the name in NFC. The mark
                    // retains the spelling at the use, including r#.
                    let label = locate(arg.ident.span).context("field outside source")?;
                    let word = fragment(file, label).context("missing field spelling")?;
                    ensure!(
                        declared.name == arg.ident.name
                            && given.index == position.index()
                            && given.label == Some(label)
                            && given.name.as_deref() == Some(word),
                        "wrong field name or position"
                    );
                    input(arg.expr, given)?;
                }
            }
            E::Tup(args) | E::Call(_, args) => {
                ensure!(args.len() == fields.len(), "wrong positional count");
                for (i, (arg, item)) in args.iter().zip(fields).enumerate() {
                    let field = &item.field;
                    ensure!(
                        field.index == i && field.label.is_none() && field.name.is_none(),
                        "wrong positional field"
                    );
                    input(arg, field)?;
                }
            }
            E::Path(_) if fields.is_empty() => (),
            _ => bail!("missing constructor"),
        }
    }
    ensure!(loads.is_empty(), "missing copy through a pointer");
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok(())
}
