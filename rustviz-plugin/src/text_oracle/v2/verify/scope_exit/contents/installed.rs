//! A replace or take can leave a known fieldless variant in the slot.
//! Require that very destination, a normal return, and the same value
//! on every incoming path to the overwrite.
use super::*;

// An unelaborated Drop of a moved operand has no destructor to run.
// Follow only a single normal predecessor up to the whole-value move.
fn already_moved(c: &Compiler<'_, '_>, at: Location, local: Local) -> Option<()> {
    let mut seen = BTreeSet::new();
    let mut cursor = at;
    loop {
        if !seen.insert(cursor) {
            return None;
        }
        let q = only(
            c.prev
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&p| c.real_edge(p, cursor)),
        )?;
        if c.mir[q.block].is_cleanup {
            return None;
        }
        if c.uses.touches.get(&local).is_some_and(|u| u.contains(&q)) {
            let (dst, value) = c.assignment(q)?;
            if dst.local == local {
                return None;
            }
            let moves = |x: &Operand<'_>| matches!(x,Operand::Move(p) if p.as_local()==Some(local));
            return match value {
                Rvalue::Use(op) => moves(op),
                Rvalue::Aggregate(_, args) => args.iter().any(moves),
                _ => false,
            }
            .then_some(());
        }
        cursor = q;
    }
}

fn installed<'tcx>(
    c: &Compiler<'_, 'tcx>,
    slot: Place<'tcx>,
    adt: ty::AdtDef<'tcx>,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    let TerminatorKind::Call {
        func,
        args,
        destination,
        ..
    } = c.term(at)?
    else {
        return None;
    };
    if destination.local == slot.local || destination.is_indirect() {
        return None;
    }
    let (id, _) = func.const_fn_def()?;
    let receiver = args.first()?.node.place()?.as_local()?;
    let &[borrow] = c.definitions.get(&receiver)?.as_slice() else {
        return None;
    };
    let (dst, Rvalue::Ref(_, BorrowKind::Mut { .. }, place)) = c.assignment(borrow)? else {
        return None;
    };
    if *place != slot
        || dst.as_local() != Some(receiver)
        || c.exposed.contains(&receiver)
        || borrow.block != at.block
        || borrow.statement_index >= at.statement_index
        || c.mir.local_kind(receiver) != rustc_middle::mir::LocalKind::Temp
    {
        return None;
    }
    let replace = c
        .tcx
        .get_diagnostic_item(rustc_span::Symbol::intern("mem_replace"))?;
    let (variant, mut sites) = if id == replace {
        let [_, new] = &args[..] else {
            return None;
        };
        let new = new.node.place()?.as_local()?;
        active(c, adt, new, at)?
    } else {
        // Only core's inherent method on the Option lang item, or the
        // sibling of core::mem::replace instantiated for Option itself.
        if args.len() != 1
            || Some(adt.did()) != c.tcx.lang_items().option_type()
            || c.tcx.item_name(id).as_str() != "take"
        {
            return None;
        }
        if c.tcx.parent(id) != c.tcx.parent(replace) {
            let imp = c.tcx.inherent_impl_of_assoc(id)?;
            if c.tcx.type_of(imp).skip_binder().ty_adt_def()? != adt {
                return None;
            }
        }
        let tag = only(
            adt.variants()
                .iter_enumerated()
                .filter_map(|(i, v)| v.fields.is_empty().then_some(i)),
        )?;
        (tag, BTreeSet::new())
    };
    if !adt.variant(variant).fields.is_empty() {
        return None;
    }
    sites.extend([borrow, at]);
    Some((variant, sites))
}

pub(super) fn before_write<'tcx>(
    c: &Compiler<'_, 'tcx>,
    slot: Place<'tcx>,
    adt: ty::AdtDef<'tcx>,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    if !slot.iter_projections().all(|(p, part)| match part {
        ProjectionElem::Field(..) => true,
        ProjectionElem::Deref => {
            matches!(p.ty(c.mir, c.tcx).ty.kind(), ty::Ref(_, _, Mutability::Mut))
        }
        _ => false,
    }) {
        return None;
    }
    let mut pending = vec![at];
    let mut seen = BTreeSet::new();
    let mut previous = None;
    let dom = c.mir.basic_blocks.dominators();
    while let Some(cursor) = pending.pop() {
        if !seen.insert(cursor) {
            continue;
        }
        let mut incoming = c
            .prev
            .get(&cursor)?
            .iter()
            .copied()
            .filter(|&x| c.real_edge(x, cursor))
            .peekable();
        incoming.peek()?;
        for q in incoming {
            if c.mir[q.block].is_cleanup || cursor.dominates(q, dom) {
                return None;
            }
            match c.term(q) {
                Some(TerminatorKind::Call {
                    target: Some(to), ..
                }) if to.start_location() == cursor => {
                    if !q.dominates(at, dom) || previous.replace(q).is_some_and(|p| p != q) {
                        return None;
                    }
                    continue;
                }
                Some(
                    TerminatorKind::Goto { .. }
                    | TerminatorKind::FalseEdge { .. }
                    | TerminatorKind::SwitchInt { .. },
                ) => {}
                Some(TerminatorKind::Drop { place, target, .. })
                    if target.start_location() == cursor =>
                {
                    already_moved(c, q, place.as_local()?)?;
                }
                Some(_) => return None,
                None => match &c.mir[q.block].statements[q.statement_index].kind {
                    StatementKind::Assign(a) if !a.0.is_indirect() => {}
                    StatementKind::PlaceMention(..)
                    | StatementKind::StorageLive(..)
                    | StatementKind::StorageDead(..)
                    | StatementKind::FakeRead(..)
                    | StatementKind::Nop => {}
                    _ => return None,
                },
            }
            if c.uses
                .touches
                .get(&slot.local)
                .is_some_and(|s| s.contains(&q))
            {
                return None;
            }
            pending.push(q);
        }
    }
    installed(c, slot, adt, previous?)
}
