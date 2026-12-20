//! A retained field or array interval may have no column of its own.
//! On a single receipt the whole chain must be unconditional. With
//! separate field marks, add only unavoidable, unrepresented fields.
use super::*;
use crate::facts::EndProjection;
use rustc_middle::ty::TypeVisitableExt;

pub(super) fn eligible(p: &Proven) -> bool {
    matches!(
        p.fact(),
        Fact::Drop {
            decision: DropDecision::BoxDestructor,
            exit: None,
            leg: None,
            temporary: false,
            flag: false,
            ..
        }
    ) && p.arm.is_none()
        && p.capture.is_none()
        && p.cue.is_none()
        && !p.execution.empty_drop
        && !p.execution.cleanup_only
        && p.execution.phrase.is_none()
        && templates::prefix(p).is_none()
}

// Several requests can compete for one receipt (notably for a
// subslice). Only one proof per key survives. A distinct key on
// any mark at this drop prevents adding another payload sentence.
// Display identity is used only for duplicate suppression. The
// retained places and their order are checked separately below.
pub(super) fn single_receipt(p: &Proven, proofs: &[Proven]) -> bool {
    let key = p.key();
    !proofs.iter().any(|q| {
        q.domain.witness == p.domain.witness
            && matches!(q.fact(), Fact::Drop { .. } | Fact::NoPayload { .. })
            && q.key() != key
    })
}

fn label<'tcx>(
    c: &Compiler<'_, 'tcx>,
    owner: &Named,
    id: &PlaceId,
    inner: Ty<'tcx>,
) -> Option<String> {
    if id.local != owner.id.local {
        return None;
    }
    member(c, &owner.name, &id.projection, inner)
}

fn member<'tcx>(
    c: &Compiler<'_, 'tcx>,
    name: &str,
    path: &[EndProjection],
    inner: Ty<'tcx>,
) -> Option<String> {
    use EndProjection::*;
    let (ty, suffix) = match (path, inner.kind()) {
        ([Deref, Field(i)], ty::Adt(adt, args)) if adt.is_struct() => {
            let f = adt.non_enum_variant().fields.iter().nth(*i)?;
            (f.ty(c.tcx, args), format!(".{}", f.name))
        }
        ([Deref, Field(i)], ty::Tuple(fields)) => (*fields.get(*i)?, format!(".{i}")),
        (
            [
                Deref,
                Subslice {
                    from,
                    to,
                    from_end: false,
                },
            ],
            ty::Array(item, len),
        ) => {
            let len = len.try_to_target_usize(c.tcx)?;
            if from >= to || *to > len || to - from == len {
                return None;
            }
            let index = if to - from == 1 {
                format!("[{from}]")
            } else {
                format!("[{from}..{to}]")
            };
            (*item, index)
        }
        _ => return None,
    };
    if ty.has_param() || ty.has_aliases() || !ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
        return None;
    }
    Some(format!("{name}{suffix}"))
}

pub(super) fn retained<'tcx>(
    c: &Compiler<'_, 'tcx>,
    rt: &runtime::Replay<'tcx>,
    p: &Proven,
    at: Location,
    graph: &BTreeMap<u32, Part>,
) -> Option<Vec<RetainedPart>> {
    let Fact::Drop { place, block, .. } = p.fact() else {
        return None;
    };
    let TerminatorKind::Drop {
        place: root,
        replace: false,
        ..
    } = *c.term(at)?
    else {
        return None;
    };
    if graph.len() < 2
        || root.as_local() != Some(place.id.local)
        || !place.id.projection.is_empty()
        || c.names.get(&root.local) != Some(&place.name)
        || !graph.get(block)?.next.is_empty()
    {
        return None;
    }
    let inner = root.ty(c.mir, c.tcx).ty.boxed_ty()?;
    let mut next = *block;
    let mut parts = Vec::new();
    // Follow the sole actual predecessor at each step, checking that
    // every block of the lowering is included and none can be bypassed.
    for _ in 1..graph.len() {
        let mut preds = graph.iter().filter(|(_, q)| q.next == [next]);
        let (&bb, q) = preds.next()?;
        let (id, false) = q.action.as_ref()? else {
            return None;
        };
        if preds.next().is_some() || !rt.check_strength(at, bb, &Lowering::Whole, &[], false)? {
            return None;
        }
        parts.push(RetainedPart {
            name: label(c, place, id, inner)?,
            place: id.clone(),
            block: bb,
            guard: None,
            action: PartAction::Drop,
        });
        next = bb;
    }
    parts.reverse();
    fits(place, parts, false)
}

fn fits(place: &Named, parts: Vec<RetainedPart>, replace: bool) -> Option<Vec<RetainedPart>> {
    let (a, b) = templates::box_payload_order(place, &parts, replace);
    (a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25).then_some(parts)
}

// A sibling's flag can bypass that sibling while both arms still run
// another field's destructor. Keep the flag on its existing mark. Use
// the elaborated graph to decide which fields must run on every normal
// traversal of this drop, before the one terminal Box::drop.
pub(super) fn alongside<'tcx>(
    c: &Compiler<'_, 'tcx>,
    rt: &runtime::Replay<'tcx>,
    p: &Proven,
    at: Location,
    graph: &BTreeMap<u32, Part>,
    proofs: &[Proven],
) -> Option<Vec<RetainedPart>> {
    let Fact::Drop {
        place: owner,
        block,
        ..
    } = p.fact()
    else {
        return None;
    };
    let TerminatorKind::Drop {
        place: root,
        replace,
        target,
        ..
    } = *c.term(at)?
    else {
        return None;
    };
    // The debug name must identify this binding, even if the other
    // binding has no owner column. A replacement also needs the exact
    // normal store. No conclusion follows from its cleanup copy.
    let mut names = c
        .mir
        .var_debug_info
        .iter()
        .filter(|d| d.name.as_str() == owner.name);
    if !matches!(names.next()?.value, VarDebugInfoContents::Place(q) if q == root)
        || names.next().is_some()
    {
        return None;
    }
    if replace {
        let store = target.start_location();
        let (dest, _) = c.assignment(store)?;
        if *dest != root || c.mir[store.block].is_cleanup || c.run(at, store) != Some(1) {
            return None;
        }
    }
    if root.as_local()? != owner.id.local
        || !owner.id.projection.is_empty()
        || c.names.get(&root.local) != Some(&owner.name)
        || !graph.get(block)?.next.is_empty()
        || !rt.check_strength(at, *block, &Lowering::Whole, &[], false)?
    {
        return None;
    }
    let inner = root.ty(c.mir, c.tcx).ty.boxed_ty()?;
    let mut covered = BTreeSet::new();
    let box_key = p.key();
    for q in proofs {
        if q.domain.body != p.domain.body || q.domain.witness != p.domain.witness {
            continue;
        }
        match q.fact() {
            Fact::Drop { .. } if q.key() == box_key => continue,
            Fact::Drop {
                place,
                block: child,
                decision: DropDecision::Pointee { .. },
                exit: None,
                leg: None,
                temporary: false,
                flag,
                ..
            } if q.node != p.node && !q.execution.cleanup_only => {
                let (retained, false) = graph.get(child)?.action.as_ref()? else {
                    return None;
                };
                if retained != &place.id
                    || rt.check_strength(at, *child, &Lowering::Whole, &[], false)? == *flag
                {
                    return None;
                }
                covered.insert(*child);
            }
            Fact::Drop { .. } | Fact::NoPayload { .. } => return None,
            _ => {}
        }
    }
    if covered.is_empty() {
        return None;
    }
    let mut fields = BTreeSet::new();
    let mut missing = Vec::new();
    for (&bb, part) in graph {
        if bb == *block {
            continue;
        }
        let Some((id, allocation)) = &part.action else {
            continue;
        };
        let [EndProjection::Deref, EndProjection::Field(i)] = id.projection.as_slice() else {
            return None;
        };
        let later = successors(graph, bb)?;
        if *allocation || id.local != root.local || !fields.insert(*i) || !later.contains(block) {
            return None;
        }
        if covered.contains(&bb) {
            continue;
        }
        if !rt.check_strength(at, bb, &Lowering::Whole, &[], false)? {
            return None;
        }
        missing.push((
            later,
            RetainedPart {
                name: label(c, owner, id, inner)?,
                place: id.clone(),
                block: bb,
                guard: None,
                action: PartAction::Drop,
            },
        ));
    }
    // Earlier operations have more successors. Require the actual
    // directed edges as well, so incomparable parts cannot be ordered.
    missing.sort_by_key(|(later, _)| std::cmp::Reverse(later.len()));
    if missing.is_empty() || !missing.windows(2).all(|w| w[0].0.contains(&w[1].1.block)) {
        return None;
    }
    fits(
        owner,
        missing.into_iter().map(|(_, part)| part).collect(),
        replace,
    )
}

/// An inner Box has a Runtime allocation receipt of its own. If the only
/// existing receipts are those destructors, describe omitted payload
/// operations on the first one. Reject a conditional, split or partial
/// account instead of combining it with an unconditional sequence.
pub(super) fn nested<'tcx>(
    c: &Compiler<'_, 'tcx>,
    rt: &runtime::Replay<'tcx>,
    p: &Proven,
    at: Location,
    graph: &BTreeMap<u32, Part>,
    proofs: &[Proven],
) -> Option<Vec<RetainedPart>> {
    let Fact::Drop {
        decision:
            DropDecision::Runtime {
                how: Lowering::Allocation,
                cleanup: None,
                ..
            },
        place,
        block,
        temporary: false,
        flag: false,
        exit: None,
        leg: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    let TerminatorKind::Drop {
        place: root,
        replace: false,
        ..
    } = *c.term(at)?
    else {
        return None;
    };
    let base = root.as_local()?;
    let name = c.names.get(&base)?;
    let depth = place.id.projection.len();
    if depth == 0
        || base != place.id.local
        || place
            .id
            .projection
            .iter()
            .any(|e| *e != EndProjection::Deref)
        || place.name != format!("{}{name}", "*".repeat(depth))
        || c.mir
            .var_debug_info
            .iter()
            .filter(|d| d.name.as_str() == name)
            .count()
            != 1
    {
        return None;
    }
    let mut inner = root.ty(c.mir, c.tcx).ty;
    for _ in 0..=depth {
        inner = inner.boxed_ty()?;
    }
    let mut boxes = BTreeSet::new();
    for q in proofs
        .iter()
        .filter(|q| q.domain.witness == p.domain.witness)
    {
        let bb = match q.fact() {
            Fact::Drop {
                block,
                exit: None,
                leg: None,
                temporary: false,
                flag: false,
                ..
            } if operation(q) == Some((at, true)) => *block,
            Fact::Drop { .. } | Fact::NoPayload { .. } => return None,
            _ => continue,
        };
        if q.node != p.node
            || q.arm.is_some()
            || q.cue.is_some()
            || q.capture.is_some()
            || q.execution.cleanup_only
            || q.execution.empty_drop
            || q.execution.phrase.is_some()
            || templates::prefix(q).is_some()
        {
            return None;
        }
        let (id, true) = graph.get(&bb)?.action.as_ref()? else {
            return None;
        };
        if !id.contains(&place.id) {
            return None;
        }
        boxes.insert(bb);
    }
    if boxes.len() != depth + 1 || !boxes.contains(block) {
        return None;
    }
    let mut missing = Vec::new();
    for (&bb, part) in graph {
        let Some((id, allocation)) = &part.action else {
            if part.next.len() != 1 {
                return None;
            }
            continue;
        };
        if *allocation {
            if !boxes.contains(&bb)
                || !rt.check_strength(at, bb, &Lowering::Allocation, &[], false)?
            {
                return None;
            }
            continue;
        }
        let later = successors(graph, bb)?;
        if id.local != base
            || !boxes.is_subset(&later)
            || !rt.check_strength(at, bb, &Lowering::Whole, &[], false)?
        {
            return None;
        }
        let path = id.projection.strip_prefix(place.id.projection.as_slice())?;
        missing.push((
            later,
            RetainedPart {
                name: member(c, name, path, inner)?,
                place: id.clone(),
                block: bb,
                guard: None,
                action: PartAction::Drop,
            },
        ));
    }
    missing.sort_by_key(|(later, _)| std::cmp::Reverse(later.len()));
    if missing.is_empty() || !missing.windows(2).all(|w| w[0].0.contains(&w[1].1.block)) {
        return None;
    }
    fits(
        place,
        missing.into_iter().map(|(_, part)| part).collect(),
        false,
    )
}
