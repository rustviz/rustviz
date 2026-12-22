//! A guard can change a field even when its test fails.
use super::*;

/// The dummy arm edge of a guarded irrefutable pattern can skip an
/// assignment in unfiltered MIR. Only real, forward predecessors can
/// enter this read. Check them all, failing closed at another entry.
pub(super) fn required(b: &SingleBody, at: Location, read: Location) -> bool {
    let cfg = &b.model.exec_order;
    if !cfg.strictly_acyclic_reaches(at, read) {
        return false;
    }
    let mut seen = BTreeSet::new();
    let mut work = vec![read.block];
    while let Some(block) = work.pop() {
        if block == at.block || !seen.insert(block) {
            continue;
        }
        let preds = cfg.preds(block);
        if preds.is_empty() || cfg.block_reaches(block, block) {
            return false;
        }
        work.extend_from_slice(preds);
    }
    true
}

/// A guard can replace an owned field before deciding its arm. The
/// replacement also reaches the post-match read on the false path.
/// Reuse the existing entrance to that arm, starting after the store.
pub(super) fn route(
    d: &SingleDot,
    b: &SingleBody,
    dots: &[SingleDot],
    strokes: &mut [PendingStroke],
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let fx = |role| one(d.identity.effects.iter().filter(|e| e.role == role));
    let drop = fx(Fx::Drop)?;
    let init = fx(Fx::Init)?;
    let at = init.occurrence.at;
    let key = *b.guard_arm.get(&at)?;
    let EffectSlot::Place(place) = &init.slot else {
        return None;
    };
    if place.projection.is_empty()
        || drop.slot != init.slot
        || b.guard_arm.get(&drop.occurrence.at) != Some(&key)
        || !required(b, drop.occurrence.at, at)
        || b.guard_bypassed_arms.contains_key(&key)
    {
        return None;
    }
    let (failed, _) = b.guard_false_blocks.get(&key)?;
    let (l, i) = lane(strokes, key, d, false)?;
    let PendingStroke::Arm(left) = &strokes[l] else {
        return None;
    };
    let r = one(strokes.iter().enumerate().filter_map(|(i, p)| {
        let PendingStroke::Arm(a) = p else {
            return None;
        };
        (!a.decorative && a.hash == d.hash && BranchId(a.branch as u32) == key.0 && a.arm != key.1)
            .then_some(i)
    }))?;
    let PendingStroke::Arm(right) = &strokes[r] else {
        return None;
    };
    let arm = right.arm;
    let first = &right.segments.first()?.seg;
    let next = &right.segments.get(1)?.seg;
    let to = first.p2;
    let join = right.segments.last()?.seg.p2;
    if i != 0
        || arm != key.1 + 1
        || left.segments.first()?.seg.p1 != first.p1
        || left.segments.last()?.seg.p2 != join
        || to.1 != point(d).1
        || to.0 - point(d).0 < 36.
        || !matches!(first.state, State::FullPrivilege { s: LineState::Full })
        || !matches!(next.state, State::FullPrivilege { s: LineState::Full })
        || next.p1 != to
        || next.p2.0 != to.0
        || next.p2.1 - to.1 < 18.
        || dots.iter().any(|p| {
            p.body == d.body
                && p.hash == d.hash
                && p.x > d.x
                && p.x <= to.0 as i64
                && (p.y - d.y).abs() < 12
                && !(point(p) == first.p1 && p.events.as_slice() == ["branch"] && p.y + 10 <= d.y)
        })
    {
        return None;
    }
    let cfg = &b.model.exec_order;
    let read = dots
        .iter()
        .filter(|t| {
            t.body == d.body
                && t.hash == d.hash
                && !t.dead
                && t.x as f64 == join.0
                && t.y as f64 > join.1
        })
        .min_by_key(|t| t.y)?
        .identity
        .effects
        .iter()
        .filter(|e| e.role == Fx::Borrow)
        .map(|e| e.occurrence.at)
        .min_by_key(|&k| cfg.location_key(k))?;
    if !required(b, at, read)
        || !failed.iter().any(|&block| {
            let edge = Location {
                block,
                statement_index: 0,
            };
            cfg.acyclic_reaches(at, edge) && cfg.acyclic_reaches(edge, read)
        })
    {
        return None;
    }
    let PendingStroke::Arm(right) = &mut strokes[r] else {
        return None;
    };
    reroot(right, 0, point(d), to, false, lines).then_some(())
}
