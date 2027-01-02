//! Reconstruct the *two* conflicting accesses of a scalar subscript
//! from the body, the reserve and the reported conflict points. This
//! reader has no table of compiler bounds checks from replay.
use super::*;

pub(super) fn check<'tcx>(
    b: &mir::Body<'tcx>,
    borrowed: mir::Place<'tcx>,
    length: Location,
    last: Location,
) -> Result<()> {
    use mir::{PlaceElem as P, RawPtrKind, UnOp};
    let block = &b[last.block];
    let place = if let Some(s) = block.statements.get(last.statement_index) {
        let StatementKind::Assign(a) = &s.kind else {
            bail!("missing copy")
        };
        let Rvalue::Use(Operand::Copy(p)) = a.1 else {
            bail!("wrong source of copy")
        };
        p
    } else {
        let TerminatorKind::SwitchInt {
            discr: Operand::Copy(p),
            ..
        } = block.terminator().kind
        else {
            bail!("missing scalar test")
        };
        p
    };
    let [P::Deref, P::Index(index)] = place.projection.as_ref() else {
        bail!("missing projection")
    };
    ensure!(
        matches!(borrowed.projection.as_ref(), [P::Deref]) && place.local == borrowed.local,
        "different borrowed slice"
    );

    let earlier = &b[length.block];
    let TerminatorKind::Assert {
        expected: true,
        ref msg,
        target,
        ..
    } = earlier.terminator().kind
    else {
        bail!("no bounds test")
    };
    let mir::AssertKind::BoundsCheck {
        len: Operand::Move(len),
        index: Operand::Copy(key),
    } = **msg
    else {
        bail!("not a slice test")
    };
    ensure!(
        target == last.block && key.as_local() == Some(*index),
        "different subscript"
    );
    let s = earlier
        .statements
        .get(length.statement_index)
        .context("missing observation")?;
    let StatementKind::Assign(raw) = &s.kind else {
        bail!("missing raw address")
    };
    ensure!(
        matches!(raw.1, Rvalue::RawPtr(RawPtrKind::FakeForPtrMetadata, p) if p==borrowed)
            && raw.0.as_local().is_some()
            && len.as_local().is_some(),
        "wrong pointer observed"
    );
    let mut from = earlier.statements[length.statement_index + 1..]
        .iter()
        .filter_map(|s| {
            let StatementKind::Assign(a) = &s.kind else {
                return None;
            };
            (a.0 == len).then_some(&a.1)
        });
    ensure!(
        matches!(from.next(),Some(Rvalue::UnaryOp(UnOp::PtrMetadata,Operand::Move(p))) if *p==raw.0)
            && from.next().is_none(),
        "wrong observed length"
    );
    Ok(())
}
