//! Operations of one open drop may be requested separately and meet
//! only after layout. Attach a partial order to the individual proofs.
//! This neither decides which guards hold nor changes their wording.
use super::*;

mod indirect;
mod payload;
mod through;
pub(in super::super) use through::Replacement;

pub(super) struct Part {
    pub(super) action: Option<(PlaceId, bool)>, // place and whether this is Box::drop
    pub(super) next: Vec<u32>,
}

pub(in super::super) struct Step {
    pub(in super::super) payload: Vec<RetainedPart>,
    allocation: bool,
    blocks: BTreeSet<u32>,
    later: BTreeSet<u32>,
}

fn operation(p: &Proven) -> Option<(Location, bool)> {
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    let Fact::Drop { decision, .. } = &p.fact else {
        return None;
    };
    let allocation = match decision {
        DropDecision::BoxDestructor => true,
        DropDecision::Pointee { .. } => false,
        DropDecision::Runtime {
            how, cleanup: None, ..
        } => {
            matches!(how, Lowering::Allocation | Lowering::ConditionalAllocation)
        }
        _ => return None,
    };
    Some((at, allocation))
}

// Never use block indices, request order, place depth or the presence
// of a flag to infer the order. Two arms that merely join are unordered.
fn successors(graph: &BTreeMap<u32, Part>, start: u32) -> Option<BTreeSet<u32>> {
    let mut later = BTreeSet::new();
    let mut stack = graph.get(&start)?.next.clone();
    while let Some(bb) = stack.pop() {
        if bb == start {
            return None;
        }
        if later.insert(bb) {
            stack.extend(&graph.get(&bb)?.next);
        }
    }
    Some(later)
}

fn step(p: &Proven, graph: &BTreeMap<u32, Part>) -> Option<Step> {
    let (_, allocation) = operation(p)?;
    let Fact::Drop {
        place,
        decision,
        block,
        ..
    } = &p.fact
    else {
        return None;
    };
    let (id, is_box) = graph.get(block)?.action.as_ref()?;
    if allocation != *is_box {
        return None;
    }
    let mut blocks = BTreeSet::from([*block]);
    let mut later = successors(graph, *block)?;
    if let DropDecision::Runtime { retained, .. } = decision {
        if id != retained {
            return None;
        }
    }
    if id != &place.id {
        // A parts summary can have a representative field in its proof.
        // Compare the entire summary, never just that one block.
        if !matches!(
            decision,
            DropDecision::Runtime {
                how: Lowering::Parts | Lowering::ConditionalParts,
                ..
            }
        ) || !place.id.contains(id)
        {
            return None;
        }
        for (&bb, part) in graph {
            let Some((other, _)) = &part.action else {
                continue;
            };
            if place.id.contains(other) && blocks.insert(bb) {
                let following = successors(graph, bb)?;
                later.retain(|b| following.contains(b));
            }
        }
    }
    Some(Step {
        payload: vec![],
        allocation,
        blocks,
        later,
    })
}

pub(super) fn certify<'tcx>(
    c: &Compiler<'_, 'tcx>,
    replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    proofs: &mut [Proven],
    mut save: impl FnMut(&mut Execution, Step),
) {
    let mut groups = BTreeMap::<_, (bool, Vec<usize>)>::new();
    for (i, p) in proofs.iter_mut().enumerate() {
        c.describe_returned_write(p, replay);
        if let Some((at, allocation)) = operation(p) {
            let (has_box, indices) = groups.entry(at).or_default();
            *has_box |= allocation;
            indices.push(i);
        }
    }
    for (at, (has_box, indices)) in groups {
        if !has_box {
            continue;
        }
        let count = indices.len();
        let single = indices
            .iter()
            .map(|&i| &proofs[i])
            .find(|p| payload::eligible(p))
            .is_some_and(|p| payload::single_receipt(p, proofs));
        if !single && count < 2 {
            continue;
        }
        let Some(rt) = replay.get_or_insert_with(|| runtime::Replay::new(c)) else {
            return;
        };
        let Some(graph) = rt.normal_parts(c, at) else {
            continue;
        };
        for i in indices {
            let p = &proofs[i];
            let Some(mut s) = step(p, &graph) else {
                continue;
            };
            if single && payload::eligible(p) {
                let Some(parts) = payload::retained(c, rt, p, at, &graph) else {
                    continue;
                };
                proofs[i].evidence.push_str(&format!(
                    " | normal {parts:?} before Box {:?}, {count} requests for one drop key",
                    s.blocks
                ));
                s.payload = parts;
            } else if !single && payload::eligible(p) {
                if let Some(parts) = payload::alongside(c, rt, p, at, &graph, proofs) {
                    proofs[i].evidence.push_str(&format!(
                        " | {at:?} unavoidable fields {parts:?} before Box {:?}, sibling drops on other marks",
                        s.blocks
                    ));
                    s.payload = parts;
                }
            } else if let Some(parts) = payload::nested(c, rt, p, at, &graph, proofs) {
                proofs[i].evidence.push_str(&format!(
                    " | {at:?} retained {parts:?} before inner Box {:?}",
                    s.blocks
                ));
                s.payload = parts;
            }
            let p = &mut proofs[i];
            p.evidence.push_str(&format!(
                " | {at:?} normal blocks {:?} precede {:?}",
                s.blocks, s.later
            ));
            save(&mut p.execution, s);
        }
    }
}

pub(in super::super) fn precedes(a: &Proven, first: &Step, b: &Proven, second: &Step) -> bool {
    let (
        Fact::Drop { exit, leg, .. },
        Fact::Drop {
            exit: other,
            leg: via,
            ..
        },
    ) = (&a.fact, &b.fact)
    else {
        return false;
    };
    (first.allocation || second.allocation)
        && second.blocks.is_subset(&first.later)
        && first.blocks.is_disjoint(&second.later)
        && a.node == b.node
        && a.domain.body == b.domain.body
        && a.domain.witness == b.domain.witness
        && exit == other
        && leg == via
        && a.arm == b.arm
        && a.cue == b.cue
        && templates::prefix(a) == templates::prefix(b)
        && [a, b].iter().all(|p| {
            !p.execution.cleanup_only
                && !p.execution.empty_drop
                && p.execution.parts.is_empty()
                && p.execution.dispatch.is_none()
                && p.execution.retained_slice.is_none()
                && p.execution.phrase.is_none()
                && p.capture.is_none()
        })
}
