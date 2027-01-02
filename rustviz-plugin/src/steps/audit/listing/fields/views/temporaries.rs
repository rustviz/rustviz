//! The producer under a written address must itself be the
//! owner lent here. Read every access in evaluation order,
//! including the access needed for a conversion.
use super::*;
use history::BorrowKind::{self, Mutable, Reserved, Shared};

fn borrow(m: AutoBorrowMutability) -> BorrowKind {
    match m {
        AutoBorrowMutability::Not => Shared,
        AutoBorrowMutability::Mut {
            allow_two_phase_borrow: AllowTwoPhase::No,
        } => Mutable,
        AutoBorrowMutability::Mut {
            allow_two_phase_borrow: AllowTwoPhase::Yes,
        } => Reserved,
    }
}

pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    expr: &hir::Expr<'tcx>,
    input: &history::Input,
    h: &history::History,
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let history::Input::From(k) = *input else {
        return Ok(());
    };
    let Action::Lend {
        value,
        site,
        access,
        ..
    } = h.events.get(k).context("temporary input")?.action
    else {
        return Ok(());
    };
    let mut owner = expr;
    let mut initial = None;
    let mut prefix = Vec::new();
    while let E::AddrOf(hir::BorrowKind::Ref, m, x) = owner.kind {
        prefix.push(owner);
        owner = x;
        initial = Some(if m.is_mut() { Mutable } else { Shared });
    }
    let ty = types.expr_ty(owner);
    let place = locate(owner.span.source_callsite()).context("temporary source range")?;
    let actual = crate::steps::lowered::classify(tcx, file, ty, owner.span)
        .map_err(|_| anyhow::anyhow!("unknown temporary type"))?;
    ensure!(
        place == site
            && !access.through
            && matches!(&h.events.get(value).context("temporary value")?.action,
            Action::Call{result,..}|Action::Build{result,..}|Action::Compute{result,..} if *result==actual),
        "wrong address of a temporary"
    );
    // HIR groups the implicit adjustment after the explicit
    // operator. DerefMut itself takes immediate mutable access.
    let mut requests = Vec::new();
    if let Some(mode) = initial {
        requests.push(mode)
    }
    for e in std::iter::once(owner).chain(prefix.into_iter().rev()) {
        for step in types.expr_adjustments(e) {
            let mode = match step.kind {
                Adjust::Deref(DerefAdjustKind::Builtin) => continue,
                Adjust::Deref(DerefAdjustKind::Overloaded(method)) => {
                    if method.mutbl.is_mut() {
                        Mutable
                    } else {
                        Shared
                    }
                }
                Adjust::Borrow(AutoBorrow::Ref(m)) => {
                    // An outer address borrows the pointer slot.
                    if matches!(*step.target.kind(),ty::Ref(_,inner,_) if inner.is_ref()) {
                        continue;
                    }
                    borrow(m)
                }
                _ => bail!("unexpected adjustment on a temporary"),
            };
            requests.push(mode);
        }
    }
    ensure!(
        requests.first() == Some(&access.kind),
        "wrong initial access for temporary loan"
    );
    let mut steps = h.shared.forwarded.get(&k).into_iter().flatten();
    for pair in requests.windows(2) {
        if pair[0] == Shared {
            ensure!(pair[1] == Shared, "write through a shared pointer");
            continue;
        }
        let step = steps.next().context("missing private loan")?;
        let close = if pair[1] == Reserved {
            None
        } else {
            let at = h
                .events
                .iter()
                .skip(k + 1)
                .find_map(|e| match e.action {
                    Action::EndTemporary { value: v, end, .. } if v == value => Some(end),
                    _ => None,
                })
                .context("missing close for private pointer")?;
            Some(
                file.range(at.saturating_sub(1), at)
                    .context("temporary end position")?,
            )
        };
        ensure!(
            pair[0] == Mutable
                && step.kind == pair[1]
                && step.cut == k + 1
                && step.storage == close,
            "wrong forwarded temporary loan"
        );
    }
    ensure!(steps.next().is_none(), "extra loan of a temporary");
    Ok(())
}
