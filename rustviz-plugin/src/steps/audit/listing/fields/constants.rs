//! A written Boolean calculation under & can be absent from the
//! outer function only if a constant body does that calculation.
use super::*;
use crate::steps::{arithmetic::promoted::Calculation, lowered};
use std::collections::HashSet;

pub(super) fn account<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    syntax: &Expressions<'tcx>,
    proof: &crate::steps::replay::Proof,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<HashSet<hir::HirId>> {
    let mut checked = HashSet::new();
    if proof.addresses.is_empty() {
        return Ok(checked);
    }
    let mut written = BTreeMap::new();
    for &e in &syntax.0 {
        if let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, t) = e.kind {
            if !e.span.from_expansion() {
                let token = locate(e.span).context("address without a site")?;
                ensure!(
                    written.insert(token, t).is_none(),
                    "two written addresses at one position"
                );
            }
        }
    }
    for (site, steps) in &proof.addresses {
        let target = written.remove(site).context("no borrow of a constant")?;
        let mut stack = vec![(target, steps.len().checked_sub(1))];
        while let Some((e, number)) = stack.pop() {
            let ty =
                lowered::scalar(tcx, types.expr_ty(e)).context("non-scalar under a constant")?;
            ensure!(
                ty != Kind::UNIT
                    && types.expr_adjustments(e).is_empty()
                    && types.type_dependent_def_id(e.hir_id).is_none()
                    && checked.insert(e.hir_id),
                "non-constant ingredient"
            );
            let atom = matches!(e.kind, E::Lit(_))
                || matches!(e.kind,E::Unary(hir::UnOp::Neg,x) if matches!(x.kind,E::Lit(_)));
            let Some(n) = number else {
                ensure!(atom, "constant without a literal");
                continue;
            };
            let Calculation {
                site,
                operator,
                kind,
                result,
                args,
            } = steps.get(n).context("missing operation on constants")?;
            ensure!(
                locate(e.span) == Some(*site) && *result == ty,
                "wrong constant or result type"
            );
            let child = |part: &hir::Expr<'tcx>| {
                lowered::scalar(tcx, types.expr_ty(part)).as_ref() == Some(kind)
            };
            use hir::BinOpKind as B;
            use Operator as O;
            let op = match (e.kind, args.as_slice()) {
                (_, [None]) if atom && *kind == ty && *operator == O::Literal => O::Literal,
                (E::Unary(op, arg), [source]) if child(arg) => {
                    stack.push((arg, *source));
                    match op {
                        hir::UnOp::Neg => O::Neg,
                        hir::UnOp::Not => O::Not,
                        _ => bail!("non-scalar operation"),
                    }
                }
                (E::Binary(op, l, r), [a, b]) if child(l) && child(r) => {
                    stack.extend([(r, *b), (l, *a)]);
                    match op.node {
                        B::Add => O::Add,
                        B::Sub => O::Sub,
                        B::Mul => O::Mul,
                        B::Div => O::Div,
                        B::Rem => O::Rem,
                        B::Eq => O::Eq,
                        B::Ne => O::Ne,
                        B::Lt => O::Lt,
                        B::Le => O::Le,
                        B::Gt => O::Gt,
                        B::Ge => O::Ge,
                        _ => bail!("non-scalar operation"),
                    }
                }
                _ => bail!("different operands in constant"),
            };
            ensure!(op == *operator, "different operator in constant");
        }
    }
    Ok(checked)
}
