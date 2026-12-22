//! A guarded pattern can take several fields. Each failure must end
//! all its pattern loans before any of those fields can move.
use super::*;

/// Find the exact move licensed by this loan's successful end. Matching
/// just the local would mix up fields, or two alternatives of an enum.
fn binding<'a>(
    b: &SingleBody,
    key: Key,
    d: &'a SingleDot,
    exit: &EffectId,
) -> Option<&'a EffectId> {
    let EffectSlot::Loan(id) = &exit.slot else {
        return None;
    };
    if id.origin != "borrowck" || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared)) {
        return None;
    }
    let failure = exit.occurrence.at;
    let no = exit.occurrence.successor?;
    let passed = one(d
        .identity
        .effects
        .iter()
        .filter(|e| e.role == Fx::BorrowEnd && e.slot == exit.slot))?;
    let yes = passed.occurrence.successor?;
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
    let cfg = &b.model.exec_order;
    if b.guard_arm.get(&issue) != Some(&key)
        || b.guard_arm.get(&failure) != Some(&key)
        || !b.switch_terminators.contains(&failure)
        || !b.guard_false_blocks.get(&key)?.0.contains(&no.block)
        || !cfg.dominates(issue, failure)
        || !cfg.dominates(failure, passed.occurrence.at)
        || cfg.acyclic_reaches(no, yes)
    {
        return None;
    }
    // An unread binding can have both ends here without an issue
    // on the dot itself. Recover it only by its borrowck identity.
    let ends = |e: &EffectId| {
        one(b
            .model
            .ends
            .iter()
            .filter(|x| x.loan == id.loan && !x.hold_end && x.occurrence == e.occurrence))?
        .borrowed
        .as_ref()
    };
    let source = ends(exit)?;
    if ends(passed)? != source {
        return None;
    }
    one(d.identity.effects.iter().filter(|e| {
        let op = e.occurrence.at;
        e.role == Fx::Move
            && matches!(&e.slot,EffectSlot::Place(p)if p==source)
            && b.arm_entries.contains(&(key.0, key.1, op.block))
            && cfg.dominates(yes, op)
            && cfg.acyclic_reaches(yes, op)
    }))
}

pub(super) fn bindings(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    arrows: &ModelArrows,
) -> Option<(Key, BTreeSet<usize>)> {
    if d.events.as_slice() != ["static_lend", "static_reacquire", "move"]
        || !matches!(
            t.events.as_slice(),
            ["conditional_release"] | ["static_reacquire"]
        )
    {
        return None;
    }
    let key = guard_split::arm(d)?;
    if !b.match_branches.contains(&key.0) || guard_split::arm(t)? != (key.0, key.1 + 1) {
        return None;
    }
    let all = &d.identity.effects;
    // (A move out of an array is listed on the other arms' dots too.)
    let exits: BTreeSet<_> = t
        .identity
        .effects
        .iter()
        .filter(|e| e.role != Fx::Move || !all.contains(e))
        .collect();
    if exits.len() < 2
        || !exits.iter().all(|e| e.role == Fx::BorrowEnd)
        || !all.iter().all(|e| match e.role {
            Fx::Move => true,
            Fx::Borrow | Fx::BorrowEnd => exits.iter().any(|z| z.slot == e.slot),
            _ => false,
        })
        || !all.iter().any(|e| e.role == Fx::Borrow)
    {
        return None;
    }
    let mut moved = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for &end in &exits {
        let effect = binding(b, key, d, end)?;
        if !moved.insert(effect)
            || exits.iter().any(|exit| {
                exit.occurrence
                    .successor
                    .is_some_and(|p| b.model.exec_order.acyclic_reaches(p, effect.occurrence.at))
            })
        {
            return None;
        }
        // One arrow can carry the corresponding moves of both
        // alternatives. Change its source only once.
        let id = transfer(b, d, arrows, effect)?;
        if !arrows
            .instances
            .get(&id)?
            .records
            .iter()
            .any(|&r| b.model.arrow_records[r].effect.as_ref() == Some(effect))
        {
            return None;
        }
        ids.insert(id);
    }
    (moved.len() == all.iter().filter(|e| e.role == Fx::Move).count()).then_some((key, ids))
}

// If a pattern variable is unused, its issue can be supplied by
// the arm occurrence pass. Keep the existing release on the common
// axis so this pass still groups the field with its siblings.
pub(super) fn implicit(d: &SingleDot, t: &SingleDot) -> bool {
    t.identity.effects.iter().any(|end| {
        end.role == Fx::BorrowEnd
            && !d
                .identity
                .effects
                .iter()
                .any(|e| e.role == Fx::Borrow && e.slot == end.slot)
    })
}

// The straight fallback owns the value only after the failed
// guard. Start its two solid pieces at the release, before the
// dashed wait for the fallback body.
pub(super) fn restore(
    arm: &mut PendingArm,
    t: &SingleDot,
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let [a, b, c, ..] = arm.segments.as_mut_slice() else {
        return None;
    };
    let (x, y) = point(t);
    if ![&*a, &*b, &*c].iter().all(|s| {
        !s.is_jump
            && !s.seg.paint_only
            && s.seg.p1.0 == x
            && s.seg.p2.0 == x
            && s.seg.p1.1 < s.seg.p2.1
    }) || ![&*a, &*b]
        .iter()
        .all(|s| matches!(s.seg.state, State::FullPrivilege { s: LineState::Full }))
        || !matches!(c.seg.state, State::FullPrivilege { s: LineState::Gray })
        || a.seg.p2 != b.seg.p1
        || b.seg.p2 != (x, y)
        || c.seg.p1 != (x, y)
        || c.seg.p2.1 < y + 48.
    {
        return None;
    }
    let locate = |s: &PendingArmSeg| {
        one(lines
            .iter()
            .enumerate()
            .filter_map(|(i, w)| (*w == (s.seg.p1, s.seg.p2)).then_some(i)))
    };
    let sites = [locate(a)?, locate(b)?, locate(c)?];
    let to = c.seg.p2;
    let points = [(x, y), (x, y + 16.), (x, y + 24.), to];
    for (k, s) in [a, b, c].into_iter().enumerate() {
        (s.seg.p1, s.seg.p2) = (points[k], points[k + 1]);
        lines[sites[k]] = (s.seg.p1, s.seg.p2);
    }
    Some(())
}
