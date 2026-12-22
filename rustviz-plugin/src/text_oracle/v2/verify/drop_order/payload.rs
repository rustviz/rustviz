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
            ..
        }
    ) && unqualified(p)
}

fn unqualified(p: &Proven) -> bool {
    matches!(
        p.fact(),
        Fact::Drop {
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
            let field = rustc_span::Ident::new(f.name, c.mir.span);
            (crate::facts::type_parts::field_ty(c.tcx, c.mir, f, args), format!(".{field}"))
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

fn named_owner<'a, 'tcx>(
    c: &'a Compiler<'_, 'tcx>,
    at: Location,
) -> Option<(Place<'tcx>, &'a str, bool)> {
    let TerminatorKind::Drop {
        place: root,
        replace,
        target,
        ..
    } = *c.term(at)?
    else {
        return None;
    };
    let name = c.names.get(&root.as_local()?)?.as_str();
    // The debug name must identify this binding, even if the other
    // binding has no owner column. A replacement also needs the exact
    // normal store. No conclusion follows from its cleanup copy.
    let mut names = c
        .mir
        .var_debug_info
        .iter()
        .filter(|d| d.name.as_str() == name);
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
    Some((root, name, replace))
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
    let (root, name, replace) = named_owner(c, at)?;
    if root.as_local()? != owner.id.local
        || !owner.id.projection.is_empty()
        || name != owner.name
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

// Walk the retained normal edges backwards, starting at their sole
// exit. Reject joins, skips, branches and cycles. No MIR block number
// or nesting depth determines which destructor executes first.
fn backwards(graph: &BTreeMap<u32, Part>) -> Option<Vec<(u32, &PlaceId, bool)>> {
    let mut previous = BTreeMap::new();
    for (&bb, part) in graph {
        let next = match part.next.as_slice() {
            [] if part.action.is_some() => None,
            [next] => Some(*next),
            _ => return None,
        };
        if previous.insert(next, bb).is_some() {
            return None;
        }
    }
    let mut actions = Vec::new();
    let mut next = None;
    while let Some(bb) = previous.remove(&next) {
        if let Some((id, allocation)) = &graph[&bb].action {
            actions.push((bb, id, *allocation));
        }
        next = Some(bb);
    }
    previous.is_empty().then_some(actions)
}

// Keep the existing destruction order, including any visible fields.
// Only add an unrepresented sequence immediately before the innermost
// allocation. This also covers fields of an old value on reassignment.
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
        ..
    } = p.fact()
    else {
        return None;
    };
    let (root, name, replace) = named_owner(c, at)?;
    let path = &place.id.projection;
    if path.is_empty()
        || root.local != place.id.local
        || !path.iter().all(|e| matches!(e, EndProjection::Deref))
        || place.name != format!("{}{name}", "*".repeat(path.len()))
    {
        return None;
    }

    // Before layout the inner and outer Box may still be on different
    // nodes. Identify each operation by body, drop occurrence, retained
    // place and block. The final ordering check compares placed nodes.
    let mut covered = BTreeSet::new();
    for q in proofs {
        if q.domain.body != p.domain.body || q.domain.witness != p.domain.witness {
            continue;
        }
        let (child, bb) = match q.fact() {
            Fact::Drop {
                place,
                block,
                decision:
                    DropDecision::BoxDestructor
                    | DropDecision::Runtime {
                        how: Lowering::Whole | Lowering::Allocation,
                        cleanup: None,
                        ..
                    },
                ..
            } if unqualified(q) => (place, *block),
            Fact::Drop { .. } | Fact::NoPayload { .. } => return None,
            _ => continue,
        };
        let (id, allocation) = graph.get(&bb)?.action.as_ref()?;
        if id != &child.id || operation(q) != Some((at, *allocation)) {
            return None;
        }
        covered.insert(bb);
    }

    let mut inner = root.ty(c.mir, c.tcx).ty;
    let mut layers = 0;
    let mut visible = false;
    let mut parts = Vec::new();
    for (bb, id, allocation) in backwards(graph)? {
        if id.local != root.local {
            return None;
        }
        if allocation {
            if !covered.remove(&bb)
                || id.projection.as_slice() != path.get(..layers)?
                || (bb == *block) != (layers == path.len())
                || !rt.check_strength(at, bb, &Lowering::Allocation, &[], false)?
            {
                return None;
            }
            inner = inner.boxed_ty()?;
            layers += 1;
            continue;
        }
        if layers != path.len() + 1 || !rt.check_strength(at, bb, &Lowering::Whole, &[], false)? {
            return None;
        }
        if covered.remove(&bb) {
            visible = true;
            continue;
        }
        // An earlier gap cannot be inserted here without putting it
        // after a field that the same dot may already describe.
        if visible {
            return None;
        }
        let member_path = id.projection.strip_prefix(path.as_slice())?;
        parts.push(RetainedPart {
            name: member(c, name, member_path, inner)?,
            place: id.clone(),
            block: bb,
            guard: None,
            action: PartAction::Drop,
        });
    }
    if !covered.is_empty() || parts.is_empty() {
        return None;
    }
    parts.reverse();
    fits(place, parts, replace)
}
