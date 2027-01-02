//! Promotions outside a format package. The compiler leaves a
//! constant load and a shared reborrow in the enclosing function.
//! The address can subsequently be used just like a literal slice.
use super::*;
use crate::steps::arithmetic::promoted::{Address, Promotion};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;

pub(super) fn read<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    facts: &BodyWithBorrowckFacts<'tcx>,
    normal: &[usize],
    counts: &[usize],
    formatted: &Formats,
    inputs: &mut pointers::Program,
) -> Check<()> {
    let body = &facts.body;
    for &n in normal {
        let block = mir::BasicBlock::from_usize(n);
        let statements = &body[block].statements;
        for (i, s) in statements.iter().enumerate() {
            let S::Assign(a) = &s.kind else { continue };
            let Rvalue::Use(Operand::Constant(c)) = &a.1 else {
                continue;
            };
            let mir::Const::Unevaluated(u, ty) = c.const_ else {
                continue;
            };
            let ty::Ref(_, item, mir::Mutability::Not) = *ty.kind() else {
                continue;
            };
            if u.promoted.is_none() || scalar(tcx, item).is_none_or(|t| t == Kind::UNIT) {
                continue;
            }
            let bad = (UnsupportedOperand, s.source_info.span);
            let src = a.0.as_local().ok_or(bad)?;
            if formatted.promotions.contains_key(&src) {
                continue;
            }
            let load = mir::Location {
                block,
                statement_index: i,
            };
            let address = mir::Location {
                block,
                statement_index: i + 1,
            };
            let Some(S::Assign(next)) = statements.get(i + 1).map(|s| &s.kind) else {
                return Err(bad);
            };
            if counts[src.index()] != 2
                || !matches!(&next.1,
                Rvalue::Ref(_,mir::BorrowKind::Shared,p)
                if p.local==src && matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]))
                || !same(tcx, body.local_decls[next.0.as_local().ok_or(bad)?].ty, ty)
            {
                return Err(bad);
            }
            let value = Promotion::read(tcx, file, facts, load, address, src, Address::Written)
                .ok_or(bad)?;
            if !inputs.promotions.insert(load) || inputs.constants.insert(load, value).is_some() {
                return Err(bad);
            }
        }
    }
    Ok(())
}
