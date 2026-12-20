//! A retained field or array interval may have no column of its own.
//! A single Box proof can include those operations only on one complete
//! unconditional chain, and only in the absence of a second receipt.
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
    use EndProjection::*;
    if id.local != owner.id.local {
        return None;
    }
    let (ty, suffix) = match (id.projection.as_slice(), inner.kind()) {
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
    Some(format!("{}{suffix}", owner.name))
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
    let (a, b) = templates::box_payload_order(place, &parts);
    (a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25).then_some(parts)
}
