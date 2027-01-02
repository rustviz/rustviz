//! Read the selected calls from source, before looking for an
//! address in the operation record. The compiler's destruction
//! scopes give a third source of dates, independent of the source
//! interpreter and of the positions on the instruction walk.
use super::*;
use history::{Action::*, Input};
use std::cmp::Reverse;
// Recover the expectation of a loan even before looking for a
// corresponding operation. views checks the individual adjustments.
fn lent<'tcx>(
    types: &ty::TypeckResults<'tcx>,
    arg: &'tcx hir::Expr<'tcx>,
) -> Option<(&'tcx hir::Expr<'tcx>, &'tcx hir::Expr<'tcx>)> {
    if !types.expr_ty_adjusted(arg).is_ref() {
        return None;
    }
    let mut owner = arg;
    let mut addressed = arg;
    while let E::AddrOf(hir::BorrowKind::Ref, _, x) = owner.kind {
        addressed = owner;
        owner = x;
    }
    let ty = types.expr_ty(owner);
    let arithmetic = matches!(
        ty.kind(),
        ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_)
    ) && matches!(
        owner.kind,
        E::Call(..)
            | E::MethodCall(..)
            | E::Binary(..)
            | E::Unary(hir::UnOp::Neg | hir::UnOp::Not, _)
    );
    if !(arithmetic || matches!(ty.kind(), ty::Adt(..) | ty::Tuple(_) | ty::Array(..)))
        || ty.is_unit()
        || matches!(owner.kind,E::Path(ref q) if matches!(types.qpath_res(q,owner.hir_id),hir::def::Res::Local(_)))
        || matches!(owner.kind, E::Unary(hir::UnOp::Deref, _) | E::Index(..))
    {
        return None;
    }
    Some((owner, addressed))
}

/// Follow the loan back to this product. Scope actions between
/// the two have their own instruction positions.
fn producer<'a>(
    function: &'a crate::steps::written::Function,
    h: &'a history::History,
    positions: &[usize],
    value: usize,
    loan: usize,
    site: Site,
) -> Result<&'a Kind> {
    ensure!(
        value < loan
            && positions
                .get(value)
                .is_some_and(|&p| site.start < p && p <= site.end),
        "wrong temporary producer"
    );
    let (head, result) = match &h.events[value].action {
        Call { path, result, .. }
        | Compute {
            site: path, result, ..
        } => (*path, result),
        Build { shape, result, .. } => (shape.head, result),
        Save { choice, result, .. } => (*choice, result),
        Read { source, .. } => (source.token, &function.bindings[source.slot].ty),
        _ => bail!("temporary without a product"),
    };
    ensure!(
        site.start <= head.start && head.end <= site.end,
        "wrong temporary producer"
    );
    Ok(result)
}

pub(super) fn inspect<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    function: &crate::steps::written::Function,
    calls: &[(Site, &'tcx hir::Expr<'tcx>)],
    proof: &crate::steps::replay::Proof,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let h = &proof.observed;
    let positions = &proof.positions;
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
                    consumers.insert(path.bounds(), (id, *path, args)).is_none(),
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
        let mut found = consumers
            .range((head.start, 0)..(head.end, 0))
            .filter(|(_, (_, path, _))| path.end <= head.end);
        let Some((_, &(by, path, inputs))) = found.next() else {
            continue;
        };
        ensure!(found.next().is_none(), "two consumers at the same site");
        if call.span.from_expansion() {
            ensure!(path == head, "wrong macro consumer");
            let invocation = locate(call.span.source_callsite()).context("unwritten consumer")?;
            if !matches!(
                &h.events[by].action,
                Call {
                    format: Some(_),
                    ..
                }
            ) {
                continue;
            }
            // The package's generated arguments and order have independent
            // HIR witnesses in printed. They are taken at Complete, before
            // the outer macro result is produced.
            for arg in inputs {
                let Input::From(k) = *arg else { continue };
                let Lend {
                    value,
                    site,
                    address,
                    access,
                } = h.events[k].action
                else {
                    continue;
                };
                ensure!(
                    site == address
                        && loans.remove(&k)
                        && access == history::Access::SHARED
                        && k < by,
                    "wrong printed temporary"
                );
                let ty = producer(function, h, positions, value, k, site)?;
                let consume = h.events[..by]
                    .iter()
                    .rposition(|e| matches!(e.action,Complete{call} if call==by))
                    .context("missing print consumer")?;
                let glue = drops(ty);
                let scheduled = storage::scheduled(site, glue);
                debts.push((
                    invocation.end,
                    Reverse(invocation.start),
                    Reverse(scheduled),
                    value,
                    glue,
                    invocation.last,
                    consume,
                ));
            }
            continue;
        }
        let args: Vec<_> = match call.kind {
            E::MethodCall(_, x, rest, _) => std::iter::once(x).chain(rest).collect(),
            E::Call(_, rest) => rest.iter().collect(),
            E::Binary(_, x, y) | E::AssignOp(_, x, y) => vec![x, y],
            _ => continue,
        };
        for (n, arg) in args.into_iter().enumerate() {
            let Some((owner, addressed)) = lent(types, arg) else {
                continue;
            };
            let input = inputs.get(n).context("missing reference argument")?;
            if proof.addresses.iter().any(|(site, steps)| {
                Some(*site) == locate(addressed.span)
                    && steps
                        .last()
                        .is_some_and(|s| Some(s.site) == locate(owner.span))
            }) {
                ensure!(*input == Input::Constant, "stack loan on static input");
                continue;
            }
            let Input::From(k) = *input else {
                bail!("no loan at the written input")
            };
            ensure!(
                path.end <= head.end && loans.remove(&k) && k < by,
                "wrong temporary consumer"
            );
            let Lend {
                value,
                site,
                address,
                access,
            } = h.events[k].action
            else {
                bail!("missing temporary")
            };
            let ty = crate::steps::lowered::classify(tcx, file, types.expr_ty(owner), owner.span)
                .map_err(|_| anyhow::anyhow!("unknown temporary type"))?;
            ensure!(
                locate(addressed.span.source_callsite()) == Some(address),
                "wrong temporary address"
            );
            ensure!(
                !access.through
                    && locate(owner.span.source_callsite()) == Some(site)
                    && h.events[k].row == site.last
                    && *producer(function, h, positions, value, k, site)? == ty,
                "wrong temporary producer"
            );

            let scopes = tcx.region_scope_tree(owner.hir_id.owner.def_id);
            let lifetime = scopes.temporary_scope(owner.hir_id.local_id);
            let scope = lifetime
                .temp_lifetime
                .context("no temporary storage")?
                .span(tcx, scopes);
            let at = locate(scope.source_callsite()).context("unwritten destruction scope")?;
            let glue = drops(&ty);
            // Scope containment, then reverse scheduling. Rust
            // schedules storage on entry and a destructor only
            // after making a complete value.
            let scheduled = storage::scheduled(site, glue);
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
            "wrong temporary disposal. Expected temporary from event {value} at byte {end} on line {row}, found {producer} at {at} on line {line}"
        );
    }
    Ok(())
}
