//! Read the selected calls from source, before looking for an
//! address in the operation record. The compiler's destruction
//! scopes give a third source of dates, independent of the source
//! interpreter and of the positions on the instruction walk.
use super::*;
use history::{Action::*, Input};
use std::cmp::Reverse;
use ty::adjustment::{Adjust, AutoBorrow, AutoBorrowMutability};

fn lent<'tcx>(
    types: &ty::TypeckResults<'tcx>,
    arg: &'tcx hir::Expr<'tcx>,
) -> Result<Option<&'tcx hir::Expr<'tcx>>> {
    let ty::Ref(_, target, mutability) = *types.expr_ty_adjusted(arg).kind() else {
        return Ok(None);
    };
    let (owner, explicit) = match arg.kind {
        E::AddrOf(hir::BorrowKind::Ref, m, x) => (x, Some(m)),
        _ => (arg, None),
    };
    let ty = types.expr_ty(owner);
    // References to places have their own named loans. The
    // remaining immediate reference to a whole rvalue is owed
    // here even if there was no event for it.
    if !matches!(ty.kind(), ty::Adt(..) | ty::Tuple(_))
        || ty.is_unit()
        || matches!(owner.kind, E::Path(ref q) if matches!(types.qpath_res(q,owner.hir_id),hir::def::Res::Local(_)))
        || matches!(owner.kind, E::Unary(hir::UnOp::Deref, _))
    {
        return Ok(None);
    }
    // A written address followed by a conversion to &str has
    // a separate slice and discard. The reference check requires
    // the original clone, issue and converted operand together.
    if explicit.is_some() && target.is_str() && !ty.is_str() {
        return Ok(None);
    }
    ensure!(target == ty && !mutability.is_mut(), "wrong temporary type");
    let mode = match explicit {
        Some(m) => !m.is_mut() && types.expr_adjustments(owner).is_empty(),
        None => matches!(types.expr_adjustments(owner),
            [step] if matches!(step.kind, Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)))),
    };
    ensure!(mode, "no shared borrow of the temporary");
    Ok(Some(owner))
}

pub(super) fn inspect<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    calls: &[(Site, &'tcx hir::Expr<'tcx>)],
    h: &history::History,
    positions: &[usize],
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let mut consumers = BTreeMap::new();
    let mut debts = Vec::new();
    let mut actual = Vec::new();
    let mut loans = BTreeSet::new();
    ensure!(
        positions.len() == h.events.len(),
        "missing instruction positions"
    );
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            Call { path, args, .. } => {
                ensure!(
                    consumers.insert(path.start, (id, *path, args)).is_none(),
                    "repeated call"
                );
            }
            Lend { .. } => {
                loans.insert(id);
            }
            EndTemporary {
                value,
                end,
                dropped,
            } => {
                ensure!(
                    positions[id] == *end,
                    "temporary end at a different instruction"
                );
                actual.push((*end, *value, *dropped, e.row, id));
            }
            _ => {}
        }
    }
    for &(head, call) in calls {
        let (receiver, rest) = match call.kind {
            E::MethodCall(_, x, args, _) => (Some(x), args),
            E::Call(_, args) => (None, args),
            _ => continue,
        };
        for (n, arg) in receiver.into_iter().chain(rest).enumerate() {
            let Some(owner) = lent(types, arg)? else {
                continue;
            };
            let (_, &(by, path, inputs)) = consumers
                .range(head.start..head.end)
                .next()
                .context("missing call of temporary")?;
            let Input::From(k) = *inputs.get(n).context("missing reference argument")? else {
                bail!("no loan at the written input")
            };
            ensure!(
                path.end <= head.end && loans.remove(&k) && k < by,
                "wrong temporary consumer"
            );
            let Lend {
                value,
                site,
                access,
            } = h.events[k].action
            else {
                bail!("missing temporary")
            };
            let ty = crate::steps::lowered::classify(tcx, file, types.expr_ty(owner), owner.span)
                .map_err(|_| anyhow::anyhow!("unknown temporary type"))?;
            ensure!(
                access == history::Access::SHARED
                    && locate(owner.span.source_callsite()) == Some(site)
                    && h.events[k].row == site.last
                    && value.checked_add(1) == Some(k)
                    && matches!(&h.events[value].action, Call {result,..}|Build{result,..} if *result == ty),
                "wrong temporary producer"
            );

            let scopes = tcx.region_scope_tree(owner.hir_id.owner.def_id);
            let lifetime = scopes.temporary_scope(owner.hir_id.local_id);
            let scope = lifetime
                .temp_lifetime
                .context("no temporary storage")?
                .span(tcx, scopes);
            let at = locate(scope).context("unwritten destruction scope")?;
            let glue = drops(&ty);
            // Scope containment, then reverse scheduling. Rust
            // schedules storage on entry and a destructor only
            // after making a complete value.
            let scheduled = if glue { site.end } else { site.start };
            debts.push((
                at.end,
                Reverse(at.start),
                Reverse(scheduled),
                value,
                glue,
                at.last,
                by,
            ));
        }
    }
    ensure!(loans.is_empty(), "unwritten loan of a temporary");
    debts.sort_unstable();
    ensure!(
        debts.len() == actual.len(),
        "wrong number of temporary ends"
    );
    for ((end, _, _, value, glue, row, call), (at, producer, dropped, line, id)) in
        debts.into_iter().zip(actual)
    {
        ensure!(
            call < id && (end, value, glue, row) == (at, producer, dropped, line),
            "temporary from event {value} due at byte {end}, found {producer} at {at}"
        );
    }
    Ok(())
}
