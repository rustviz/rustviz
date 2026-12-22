//! A guard may inspect a field before the arm copies its bindings.
//! Every copy follows the successful end of the guard's loans, so all
//! of them leave from below the test, and the failure leaves from it.
use super::*;

/// A copied reference can stop carrying a loan at the same instruction
/// (a loop item's last use). Only that copy moves to the lower port.
pub(super) fn held(d: &SingleDot, t: &SingleDot) -> bool {
    if d.events.as_slice() != ["static_lend", "static_reacquire", "duplicate", "hold_end"]
        || t.events.as_slice() != ["static_reacquire"]
        || t.identity.effects.len() != 1
    {
        return false;
    }
    let effect = |role| one(d.identity.effects.iter().filter(|e| e.role == role));
    matches!((effect(Fx::Copy), effect(Fx::HoldEnd)), (Some(copy), Some(end))
        if copy.occurrence.at == end.occurrence.at && end.occurrence.successor.is_some())
}

/// The copies on `d` that only a successful guard runs, as arrows, when
/// `t` is the same guard's failed edge.
pub(super) fn bindings(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    arrows: &ModelArrows,
) -> Option<(Key, BTreeSet<usize>)> {
    if d.events.as_slice() != ["static_lend", "static_reacquire", "duplicate"]
        || t.events.as_slice() != ["static_reacquire"]
    {
        return None;
    }
    let key = guard_split::arm(d)?;
    if guard_split::arm(t)? != (key.0, key.1 + 1) || !b.match_branches.contains(&key.0) {
        return None;
    }
    let all = &d.identity.effects;
    let exits = &t.identity.effects;
    let copies: Vec<_> = all.iter().filter(|e| e.role == Fx::Copy).collect();
    if copies.len() < 2
        || exits.len() < 2
        || !all.iter().any(|e| e.role == Fx::Borrow)
        || !all.iter().all(|e| match e.role {
            Fx::Copy => true,
            Fx::Borrow | Fx::BorrowEnd => exits.iter().any(|f| f.slot == e.slot),
            _ => false,
        })
    {
        return None;
    }
    let cfg = &b.model.exec_order;
    let stop = &exits.iter().next()?.occurrence;
    let failed = stop.successor?;
    if !b.switch_terminators.contains(&stop.at)
        || b.guard_arm.get(&stop.at) != Some(&key)
        // (An arm written wholly by a macro, `=> println!(..)`, has no map
        // of its false blocks. The two edges are told apart below.)
        || b.guard_false_blocks
            .get(&key)
            .is_some_and(|m| !m.0.contains(&failed.block))
    {
        return None;
    }
    let mut taken = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for exit in exits {
        let EffectSlot::Loan(id) = &exit.slot else {
            return None;
        };
        if exit.role != Fx::BorrowEnd
            || exit.occurrence != *stop
            || id.origin != "borrowck"
            || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
        {
            return None;
        }
        let issue = one(b
            .model
            .effect_ids
            .iter()
            .filter_map(|(e, edge)| {
                (*edge == EdgeKind::Runtime && e.role == Fx::Borrow && e.slot == exit.slot)
                    .then_some(e.occurrence.at)
            })
            .collect::<BTreeSet<_>>()
            .into_iter())?;
        if b.guard_arm.get(&issue) != Some(&key) || !cfg.dominates(issue, stop.at) {
            return None;
        }
        let ends =
            |event: &EffectId| {
                one(b.model.ends.iter().filter(|e| {
                    e.loan == id.loan && !e.hold_end && e.occurrence == event.occurrence
                }))?
                .borrowed
                .as_ref()
            };
        let source = ends(exit)?;
        let reads: Vec<_> = copies
            .iter()
            .copied()
            .filter(|c| matches!(&c.slot, EffectSlot::Place(p) if p == source))
            .collect();
        if reads.is_empty() {
            // The release can also cover a field that another column
            // draws. Its guard edge is checked, its arrow left alone.
            if all.iter().any(|e| e.slot == exit.slot) {
                return None;
            }
            continue;
        }
        let passed = one(all
            .iter()
            .filter(|e| e.role == Fx::BorrowEnd && e.slot == exit.slot))?;
        let next = passed.occurrence.successor?;
        if ends(passed)? != source
            || !cfg.dominates(stop.at, passed.occurrence.at)
            || cfg.acyclic_reaches(failed, next)
        {
            return None;
        }
        // The arm can read the field again on the same line. That read
        // follows the copy into the binding.
        let binding = one(reads.iter().copied().filter(|c| {
            let at = c.occurrence.at;
            b.guard_arm.get(&at) == Some(&key)
                && reads
                    .iter()
                    .all(|e| at == e.occurrence.at || cfg.dominates(at, e.occurrence.at))
        }))?;
        for read in reads {
            let at = read.occurrence.at;
            if !taken.insert(read)
                || !cfg.dominates(next, at)
                || !cfg.acyclic_reaches(next, at)
                || cfg.acyclic_reaches(failed, at)
            {
                return None;
            }
            // A read into a temporary can have a record but no arrow.
            let drawn = |id: &usize| {
                arrows.instances.get(id).is_some_and(|a| {
                    a.body == d.body
                        && a.records
                            .iter()
                            .any(|&r| b.model.arrow_records[r].effect.as_ref() == Some(read))
                })
            };
            if read != binding && !arrows.instances.keys().any(drawn) {
                continue;
            }
            let arrow = transfer(b, d, arrows, read)?;
            if !drawn(&arrow) {
                return None;
            }
            ids.insert(arrow);
        }
    }
    (taken.len() == copies.len() && !ids.is_empty()).then_some((key, ids))
}
