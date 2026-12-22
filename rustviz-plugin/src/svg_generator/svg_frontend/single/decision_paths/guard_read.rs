//! In a guard, replacing a reference can affect the next arm. A
//! pattern mismatch skips the store. A failed guard keeps it.
use super::*;

// The fallback reads the same reference and ends the loan of the
// original owner. That loan has a second end on entry to the guard.
// Trace both by loan identity, including the exact successor edge.
fn crossing<'a>(
    b: &SingleBody,
    dots: &'a [SingleDot],
    read: &SingleDot,
) -> Option<(&'a SingleDot, &'a SingleDot, &'a SingleDot)> {
    let (&next, outer) = leg(read)?.split_last()?;
    let key = (next.0, next.1.checked_sub(1)?);
    if !b.guard_bypassed_arms.get(&key)?.contains(&next.1) {
        return None;
    }
    let cfg = &b.model.exec_order;
    let live = |p: &SingleDot| p.body == read.body && !p.dead && !p.exit_spur;
    let earlier =
        |p: &SingleDot| live(p) && leg(p).and_then(|k| k.split_last()) == Some((&key, outer));
    let store = one(dots.iter().filter(|p| {
        earlier(p)
            && p.hash == read.hash
            && p.locals == read.locals
            && p.events.contains(&"acquire")
            && p.events.contains(&"conditional_release")
    }))?;
    let outcome = decision(b, key, next, store)?;
    let fx = &store.identity.effects;
    let init = one(fx.iter().filter(|e| e.role == Fx::Init))?;
    let at = init.occurrence.at;
    let EffectSlot::Place(place) = &init.slot else {
        return None;
    };
    if !place.projection.is_empty()
        || !store.locals.contains(&place.local)
        || b.guard_arm.get(&at) != Some(&key)
        || !guard_store::required(b, at, outcome.test)
        || !fx
            .iter()
            .any(|e| e.role == Fx::Repoint && e.slot == init.slot && e.occurrence.at == at)
    {
        return None;
    }

    let target = &read.identity.effects;
    let later = one(target.iter().filter(|e| e.role == Fx::Borrow))?;
    let use_at = later.occurrence.at;
    if !(use_at.block == outcome.fail || cfg.block_dag_reaches(outcome.fail, use_at.block))
        || cfg.block_reaches(outcome.pass, use_at.block)
        || guard_store::required(b, at, use_at)
    {
        return None;
    }

    let (end, old) = one(dots.iter().filter_map(|d| {
        if !earlier(d) || d.hash == read.hash || d.events.as_slice() != ["static_reacquire"] {
            return None;
        }
        let e = one(d.identity.effects.iter())?;
        let EffectSlot::Loan(id) = &e.slot else {
            return None;
        };
        (e.role == Fx::BorrowEnd
            && fx.contains(e)
            && id.origin == "borrowck"
            && matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
            && guard_store::required(b, e.occurrence.at, at))
        .then_some((d, e))
    }))?;
    let stop = one(target
        .iter()
        .filter(|e| e.role == Fx::BorrowEnd && e.slot == old.slot))?;
    if !cfg.strictly_acyclic_reaches(use_at, stop.occurrence.at)
        || cfg.block_reaches(outcome.pass, stop.occurrence.at.block)
        || !target.iter().any(|e| {
            e.role == Fx::BorrowEnd && e.slot == later.slot && e.occurrence == stop.occurrence
        })
    {
        return None;
    }
    let owner = one(dots.iter().filter(|p| {
        live(p)
            && p.hash == end.hash
            && p.locals == end.locals
            && leg(p) == leg(read)
            && p.events.contains(&"static_reacquire")
            && p.events.contains(&"branch_join")
            && p.identity.effects.contains(stop)
    }))?;
    Some((store, end, owner))
}

// Keep both current arms. Only the failure goes across. For a
// continuing left rail, branch above its lower bend. For a final
// direct use on success, the guard marker itself is the fork.
fn span(
    d: &SingleDot,
    t: &SingleDot,
    reference: bool,
    strokes: &[PendingStroke],
    lines: &[(Point, Point)],
) -> Option<(ResourceAccessPoint, PendingArmSeg)> {
    let arm = |p: &SingleDot| {
        let k = leg(p)?.last()?;
        one(strokes.iter().filter_map(|s| {
            let PendingStroke::Arm(a) = s else {
                return None;
            };
            (!a.decorative
                && a.hash == p.hash
                && a.rap.is_ref() == reference
                && (BranchId(a.branch as u32), a.arm) == *k)
                .then_some(a)
        }))
    };
    let left = arm(d)?;
    let right = arm(t)?;
    let start = point(d);
    let end = point(t);
    if t.x - d.x < 36 || t.y - d.y < 40 {
        return None;
    }
    let entrance = |a: &PendingArm, q: Point| {
        a.segments.iter().any(|s| {
            !s.is_jump
                && !s.seg.paint_only
                && s.seg.p2 == q
                && s.seg.p1.0 == q.0
                && matches!(s.seg.state, State::PartialPrivilege { s: LineState::Full })
        })
    };
    if !entrance(left, start)
        || !entrance(right, end)
        || lines
            .iter()
            .any(|(a, b)| a.0 == start.0 && b.0 == end.0 && a.1 >= start.1 && a.1 < end.1)
    {
        return None;
    }
    let (from, state) = if reference {
        if left.segments.iter().any(|s| s.seg.p1 == start) {
            return None;
        }
        (start, loan())
    } else {
        let next = one(left.segments.iter().filter(|s| {
            !s.is_jump
                && !s.seg.paint_only
                && s.seg.p1 == start
                && s.seg.p2 == (start.0, end.1)
                && matches!(s.seg.state, State::FullPrivilege { s: LineState::Full })
        }))?;
        ((start.0, end.1 - 16.), next.seg.state.clone())
    };
    Some((left.rap.clone(), ink(from, end, state, (d.row, t.row))))
}

pub(super) fn route(
    b: &SingleBody,
    dots: &[SingleDot],
    read: &SingleDot,
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<()> {
    let (store, end, owner) = crossing(b, dots, read)?;
    let (r, direct) = span(store, read, true, strokes, lines)?;
    let (t, other) = span(end, owner, false, strokes, lines)?;
    append(store, r, vec![direct], strokes, lines);
    append(end, t, vec![other], strokes, lines);
    Some(())
}
