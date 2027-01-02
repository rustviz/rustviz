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
    if facts.promoted.is_empty() {
        return Ok(());
    }
    // Find the use of the loaded pointer. Its only other
    // occurrence must be its definition, including cleanup.
    let mut addresses = BTreeMap::new();
    for &n in normal {
        let block = mir::BasicBlock::from_usize(n);
        for (statement_index, s) in body[block].statements.iter().enumerate() {
            let S::Assign(pair) = &s.kind else { continue };
            let Rvalue::Ref(_, mir::BorrowKind::Shared, p) = &pair.1 else {
                continue;
            };
            if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) {
                addresses.insert(
                    p.local,
                    mir::Location {
                        block,
                        statement_index,
                    },
                );
            }
        }
    }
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
            if u.promoted.is_none()
                || !(matches!(item.kind(), ty::Adt(..) | ty::Tuple(_))
                    || scalar(tcx, item).is_some())
            {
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
            if counts[src.index()] != 2 {
                return Err(bad);
            }
            let &address = addresses.get(&src).ok_or(bad)?;
            let value = Promotion::read(tcx, file, facts, load, address, src, Address::Written)
                .ok_or(bad)?;
            if !inputs.promotions.insert(load) || inputs.constants.insert(load, value).is_some() {
                return Err(bad);
            }
        }
    }
    Ok(())
}
