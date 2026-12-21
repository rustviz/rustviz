//! A whole enum can need drop even though one of its variants has no
//! fields needing drop. The Drop terminator still applies to the value.
//! Look backwards from the terminator, stopping at the nearest test of
//! this very local on each path, before considering its constructor.
use super::*;
use rustc_abi::VariantIdx;
use rustc_middle::ty::TypeVisitableExt;

#[derive(Debug, PartialEq, Eq)]
pub(in super::super::super) enum Contents {
    Unit(String),
    Plain(String),
    Custom,
    Unknown,
}

// Even a mutable borrow before a write can leave an alias live afterwards.
// The escape analysis alone need not track containers of owned data.
fn aliased(c: &Compiler<'_, '_>, local: Local) -> bool {
    c.exposed.contains(&local)
        || c.uses.touches.get(&local).is_some_and(|sites| {
            sites.iter().any(|&at| {
                matches!(c.assignment(at),
                    Some((_, Rvalue::RawPtr(_, p) | Rvalue::Ref(_, BorrowKind::Mut { .. }, p)))
                        if p.local == local)
            })
        })
}

// Distinct returns can share one drop. Walk back from the proved return
// instead only when the complete suffix cannot change this owner.
fn anchor(c: &Compiler<'_, '_>, p: &Proven, l: Local, at: Location) -> Option<Location> {
    let Fact::Drop { exit, leg, .. } = p.fact() else {
        return None;
    };
    let point = |(bb, i)| Location {
        block: BasicBlock::from_u32(bb),
        statement_index: i as usize,
    };
    let route = c.destruction_route(exit.map(point), leg.map(point), at)?;
    if route.iter().any(|&site| {
        site != at
            && c.uses
                .touches
                .get(&l)
                .is_some_and(|uses| uses.contains(&site))
    }) {
        return None;
    }
    route.first().copied()
}

// A shared borrow of the whole owner can be the operand of a second
// tag test. Do not look through a borrowed test to an older constructor.
fn tested(c: &Compiler<'_, '_>, dst: Local) -> bool {
    c.uses.touches.get(&dst).is_some_and(|uses| {
        uses.iter().any(|&site| {
            matches!(c.assignment(site), Some((_, Rvalue::Discriminant(p))) if p.local == dst)
                || matches!(c.term(site), Some(TerminatorKind::Call { destination, args, .. })
                if destination.ty(c.mir,c.tcx).ty.is_bool() && args.iter().any(|a|
                    a.node.place().is_some_and(|p|p.local == dst)))
        })
    })
}

// A match on &o can read the discriminant through a fresh reference.
// Only follow a single, direct shared borrow in this block. A reference
// obtained by a call or chosen between owners cannot identify the tag.
fn shared_tag<'tcx>(
    c: &Compiler<'_, 'tcx>,
    owner: Local,
    place: Place<'tcx>,
    read: Location,
) -> Option<Location> {
    if !matches!(place.projection[..], [ProjectionElem::Deref])
        || c.mir.local_decls[place.local].is_user_variable()
    {
        return None;
    }
    let &[borrow] = c.definitions.get(&place.local)?.as_slice() else {
        return None;
    };
    if borrow.block != read.block || borrow.statement_index >= read.statement_index {
        return None;
    }
    let (dst, Rvalue::Ref(_, BorrowKind::Shared, root)) = c.assignment(borrow)? else {
        return None;
    };
    if dst.as_local() != Some(place.local) || root.as_local() != Some(owner) {
        return None;
    }
    let between = &c.mir[read.block].statements[borrow.statement_index + 1..read.statement_index];
    between
        .iter()
        .all(|s| match &s.kind {
            StatementKind::PlaceMention(q) => q.as_local() == Some(place.local),
            StatementKind::FakeRead(_) | StatementKind::Nop => true,
            _ => false,
        })
        .then_some(borrow)
}

// An earlier &mut can invalidate any inference from the constructor.
// A new discriminant read after it is independent evidence. Require a
// fresh shared borrow, one incoming tag test and no intervening call,
// write through a reference, storage change of the owner or join.
fn exit_test<'tcx>(
    c: &Compiler<'_, 'tcx>,
    adt: ty::AdtDef<'tcx>,
    owner: Local,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    let mut block = at.block;
    let mut end = at.statement_index;
    let mut seen = BTreeSet::new();
    while seen.insert(block) {
        for s in c.mir[block].statements.get(..end)? {
            match &s.kind {
                StatementKind::StorageDead(l) if *l != owner => {}
                StatementKind::Nop | StatementKind::FakeRead(_) => {}
                StatementKind::Assign(a)
                    if a.0.as_local() == Some(rustc_middle::mir::RETURN_PLACE)
                        && matches!(a.1, Rvalue::Use(Operand::Constant(_))) => {}
                _ => return None,
            }
        }
        let point = block.start_location();
        let mut preds = c
            .prev
            .get(&point)?
            .iter()
            .copied()
            .filter(|&p| c.real_edge(p, point));
        let prev = preds.next()?;
        if preds.next().is_some() || c.mir[prev.block].is_cleanup {
            return None;
        }
        match c.term(prev)? {
            TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } => {
                block = prev.block;
                end = prev.statement_index;
            }
            TerminatorKind::SwitchInt { discr, targets } => {
                let read = Location {
                    block: prev.block,
                    statement_index: prev.statement_index.checked_sub(1)?,
                };
                let (dst, Rvalue::Discriminant(place)) = c.assignment(read)? else {
                    return None;
                };
                if discr.place() != Some(*dst) {
                    return None;
                }
                let shared = shared_tag(c, owner, *place, read)?;
                let mut choices = adt
                    .discriminants(c.tcx)
                    .filter(|(_, d)| targets.target_for_value(d.val) == block);
                let (idx, _) = choices.next()?;
                if choices.next().is_some() || !adt.variant(idx).fields.is_empty() {
                    return None;
                }
                return Some((idx, BTreeSet::from([shared, prev])));
            }
            _ => return None,
        }
    }
    None
}

fn active<'tcx>(
    c: &Compiler<'_, 'tcx>,
    adt: ty::AdtDef<'tcx>,
    local: Local,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    let mut pending = vec![(local, at)];
    let mut seen = BTreeSet::new();
    let mut checked_aliases = BTreeSet::new();
    let mut variant = None;
    let mut borrowed = BTreeSet::new();
    let mut evidence = BTreeSet::new();
    let mut record = |idx, at| {
        if variant.replace(idx).is_some_and(|old| old != idx) {
            return None;
        }
        evidence.insert(at);
        Some(())
    };
    while let Some((l, point)) = pending.pop() {
        if !seen.insert((l, point)) {
            continue;
        }
        if checked_aliases.insert(l) && aliased(c, l) {
            return None;
        }
        let mut incoming = c
            .prev
            .get(&point)?
            .iter()
            .copied()
            .filter(|&p| c.real_edge(p, point))
            .peekable();
        incoming.peek()?;
        for prev in incoming {
            // A discriminant comparison selects a variant only if that
            // successor has exactly one value among all the enum tags.
            // A wildcard covering multiple tags cannot identify one.
            if let Some(TerminatorKind::SwitchInt { discr, targets }) = c.term(prev) {
                if let Some(i) = prev.statement_index.checked_sub(1) {
                    let read = Location {
                        block: prev.block,
                        statement_index: i,
                    };
                    if let Some((dst, Rvalue::Discriminant(p))) = c.assignment(read) {
                        let reference = shared_tag(c, l, *p, read);
                        if (p.as_local() == Some(l) || reference.is_some())
                            && discr.place() == Some(*dst)
                        {
                            let mut choices = adt
                                .discriminants(c.tcx)
                                .filter(|(_, d)| targets.target_for_value(d.val) == point.block);
                            let (idx, _) = choices.next()?;
                            if choices.next().is_some() {
                                return None;
                            }
                            record(idx, prev)?;
                            borrowed.extend(reference);
                            continue;
                        }
                    }
                }
            }
            let stmt = c.mir[prev.block]
                .statements
                .get(prev.statement_index)
                .map(|s| &s.kind);
            if matches!(stmt, Some(StatementKind::StorageLive(x)) if *x == l) {
                return None;
            }
            if c.uses.touches.get(&l).is_some_and(|s| s.contains(&prev)) {
                match c.assignment(prev) {
                    Some((dst, rhs)) if dst.as_local() == Some(l) => {
                        match rhs {
                            Rvalue::Aggregate(kind, _) => {
                                let AggregateKind::Adt(did, idx, ..) = **kind else {
                                    return None;
                                };
                                if did != adt.did() {
                                    return None;
                                }
                                record(idx, prev)?;
                            }
                            Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => {
                                let src = p.as_local()?;
                                if c.mir.local_decls[src].ty != c.mir.local_decls[l].ty {
                                    return None;
                                }
                                pending.push((src, prev));
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    Some((dst, Rvalue::Ref(_, BorrowKind::Shared, p)))
                        if p.as_local() == Some(l) && tested(c, dst.local) =>
                    {
                        return None;
                    }
                    Some((
                        dst,
                        Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Fake(_), _)
                        | Rvalue::Use(Operand::Copy(_)),
                    )) if dst.local != l => {}
                    _ if matches!(
                        stmt,
                        Some(
                            StatementKind::FakeRead(_)
                                | StatementKind::PlaceMention(_)
                                | StatementKind::AscribeUserType(..)
                        )
                    ) => {}
                    // In particular, no moves, writes to a component,
                    // lifetime boundaries or calls writing this local.
                    _ => return None,
                }
            }
            pending.push((l, prev));
        }
    }
    evidence.extend(borrowed);
    Some((variant?, evidence))
}

// A nested enum such as Some(None::<String>) need not have an
// active field to drop. Bound the walk that justifies additional
// field detail. Exhaustion leaves that detail unknown. The scope
// noun always follows the drop requirement of the whole type.
const FIELD_DEPTH: u8 = 8;

fn guaranteed<'tcx>(c: &Compiler<'_, 'tcx>, t: Ty<'tcx>, fuel: u8) -> bool {
    if fuel == 0 || t.has_param() || !t.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
        return false;
    }
    match *t.kind() {
        ty::Adt(adt, args) if !adt.has_dtor(c.tcx) && !adt.is_box() => {
            adt.variants().iter().all(|v| {
                v.fields
                    .iter()
                    .any(|f| guaranteed(c, f.ty(c.tcx, args), fuel - 1))
            })
        }
        ty::Tuple(fields) => fields.iter().any(|f| guaranteed(c, f, fuel - 1)),
        ty::Array(f, _) => guaranteed(c, f, fuel - 1),
        _ => true,
    }
}

pub(in super::super) fn explain(c: &Compiler<'_, '_>, proofs: &mut [Proven]) {
    for p in proofs {
        let Fact::Drop {
            place,
            decision: DropDecision::Direct,
            scope_resource,
            temporary: false,
            flag,
            ..
        } = p.fact()
        else {
            continue;
        };
        if !*flag && *scope_resource != Some(true) {
            continue;
        }
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            continue;
        };
        let Some(TerminatorKind::Drop {
            place: root,
            replace: false,
            ..
        }) = c.term(at)
        else {
            continue;
        };
        let Some(local) = root.as_local() else {
            continue;
        };
        if place.id != PlaceId::local(local) || c.mir[at.block].is_cleanup {
            continue;
        }
        let t = c.mir.local_decls[local].ty;
        let (adt, args) = match *t.kind() {
            ty::Adt(adt, args) if adt.is_enum() => (adt, args),
            _ => {
                if !guaranteed(c, t, FIELD_DEPTH) {
                    p.execution.scope_contents = Some(Box::new(Contents::Unknown));
                }
                continue;
            }
        };
        let needs = |v: &ty::VariantDef| {
            v.fields
                .iter()
                .any(|f| f.ty(c.tcx, args).needs_drop(c.tcx, c.mir.typing_env(c.tcx)))
        };
        let what = if adt.has_dtor(c.tcx) {
            p.evidence.push_str(&format!(
                "; {local:?} has enum type {t:?} with its own destructor"
            ));
            Contents::Custom
        } else if guaranteed(c, t, FIELD_DEPTH) {
            continue;
        } else if let Some((idx, sites)) = anchor(c, p, local, at)
            .and_then(|start| active(c, adt, local, start).or_else(|| exit_test(c, adt, local, at)))
        {
            let v = adt.variant(idx);
            if needs(v) {
                if !v
                    .fields
                    .iter()
                    .any(|f| guaranteed(c, f.ty(c.tcx, args), FIELD_DEPTH))
                {
                    p.execution.scope_contents = Some(Box::new(Contents::Unknown));
                } else if sites.iter().any(|&at| {
                    matches!(
                        c.assignment(at),
                        Some((_, Rvalue::Ref(_, BorrowKind::Shared, _)))
                    )
                }) {
                    p.evidence.push_str(&format!(
                        "; {local:?} has variant {} through a shared borrow at {sites:?}, a field needs drop",v.name
                    ));
                }
                continue;
            }
            p.evidence.push_str(&format!(
                "; {local:?} has variant {} from {sites:?}, no fields need drop",
                v.name
            ));
            if v.fields.is_empty() {
                Contents::Unit(v.name.to_string())
            } else {
                Contents::Plain(v.name.to_string())
            }
        } else {
            Contents::Unknown
        };
        p.execution.scope_contents = Some(Box::new(what));
    }
}
