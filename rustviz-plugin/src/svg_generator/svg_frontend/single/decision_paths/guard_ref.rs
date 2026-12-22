//! Consecutive guarded copies. The first attempt can commit or
//! continue to the second test. The second can copy or fall through
//! to a matching pattern. A different variant can skip both tests.
use super::*;

// Follow the same borrowck loan through both ends of a guard.
// The acquisition may be a pending arm occurrence placed later.
fn outcomes(
    b: &SingleBody,
    d: &SingleDot,
    key: Key,
    failed: &SingleDot,
) -> Option<(Location, Location, Location, Location)> {
    let release = one(failed.identity.effects.iter().filter(|e| {
        e.role == Fx::BorrowEnd
            && b.guard_arm.get(&e.occurrence.at) == Some(&key)
            && b.switch_terminators.contains(&e.occurrence.at)
    }))?;
    let EffectSlot::Loan(id) = &release.slot else {
        return None;
    };
    let issue = one(b
        .model
        .effect_ids
        .iter()
        .filter_map(|(e, edge)| {
            (*edge == EdgeKind::Runtime && e.role == Fx::Borrow && e.slot == release.slot)
                .then_some(e.occurrence.at)
        })
        .collect::<BTreeSet<_>>()
        .into_iter())?;
    let test = release.occurrence.at;
    let no = release.occurrence.successor?;
    let yes =
        one(d.identity.effects.iter().filter(|e| {
            e.role == Fx::BorrowEnd && e.slot == release.slot && e.occurrence.at != test
        }))?;
    let end = yes.occurrence.successor?;
    let copy = one(d.identity.effects.iter().filter(|e| e.role == Fx::Copy))?
        .occurrence
        .at;
    let cfg = &b.model.exec_order;
    if id.origin != "borrowck"
        || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
        || b.guard_arm.get(&issue) != Some(&key)
        || !b.guard_false_blocks.get(&key)?.0.contains(&no.block)
        || cfg.block_reaches(issue.block, issue.block)
        || !cfg.dominates(issue, test)
        || !cfg.dominates(test, copy)
        || !cfg.dominates(yes.occurrence.at, copy)
        || !cfg.acyclic_reaches(end, copy)
        || cfg.acyclic_reaches(no, copy)
        || cfg.acyclic_reaches(no, end)
        || !b.arm_entries.contains(&(key.0, key.1, copy.block))
    {
        return None;
    }
    Some((issue, test, no, copy))
}

fn forks(b: &SingleBody, d: &SingleDot, q: &SingleDot, t: &SingleDot) -> Option<BranchId> {
    let (branch, 0) = guard_split::arm(d)? else {
        return None;
    };
    if !b.match_branches.contains(&branch)
        || guard_split::arm(q)? != (branch, 1)
        || guard_split::arm(t)? != (branch, 2)
        || d.events.as_slice() != ["static_lend", "static_reacquire", "duplicate"]
        || q.events.as_slice() != ["static_reacquire", "duplicate"]
        || t.events.as_slice() != ["conditional_release"]
        || d.hash != q.hash
        || q.hash != t.hash
        || d.body != q.body
        || q.body != t.body
        || d.row >= q.row
        || q.row != t.row
        || d.x + 40 > q.x
        || q.x + 44 > t.x
        || d.y + 30 > q.y
        || q.y != t.y
    {
        return None;
    }
    let (a, test, next, first) = outcomes(b, d, (branch, 0), d)?;
    let (b2, _, fallback, second) = outcomes(b, q, (branch, 1), t)?;
    let cfg = &b.model.exec_order;
    // MIR can carry an imaginary edge from pattern selection straight
    // to the next candidate. Only the real, non-looping predecessors
    // may justify putting the second attempt after this failed guard.
    if !d.at.contains(&a)
        || cfg.preds(next.block) != [test.block]
        || !guard_store::required(b, next, b2)
        || !guard_store::required(b, a, b2)
        || cfg.acyclic_reaches(first, b2)
        || cfg.acyclic_reaches(second, fallback)
        || !b.arm_entries.contains(&(branch, 2, fallback.block))
        || b.arm_entries
            .iter()
            .any(|&(br, i, loc)| br == branch && i == 2 && !cfg.block_dominates(b2.block, loc))
        || b.guard_bypassed_arms
            .get(&(branch, 0))
            .is_some_and(|v| v.contains(&1) || v.contains(&2))
        || b.guard_bypassed_arms
            .get(&(branch, 1))
            .is_some_and(|v| v.contains(&2))
    {
        return None;
    }
    Some(branch)
}

fn separate(
    b: &SingleBody,
    dots: &mut [SingleDot],
    ids: [usize; 3],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    arrows: &mut ModelArrows,
) -> Option<()> {
    let [i, j, k] = ids;
    let (d, q, t) = (&dots[i], &dots[j], &dots[k]);
    let br = forks(b, d, q, t)?;
    let first = commit(b, d, arrows)?;
    let second = commit(b, q, arrows)?;
    let (l, li) = lane(strokes, (br, 0), d, false)?;
    let (m, 1) = lane(strokes, (br, 1), q, false)? else {
        return None;
    };
    let (r, 1) = lane(strokes, (br, 2), t, true)? else {
        return None;
    };
    let (PendingStroke::Arm(left), PendingStroke::Arm(mid), PendingStroke::Arm(right)) =
        (&strokes[l], &strokes[m], &strokes[r])
    else {
        return None;
    };
    let root = left.segments.first()?.seg.p1;
    let after = |arm: &PendingArm, j: usize, base: Point| {
        arm.segments.get(j + 1).is_some_and(|s| {
            let u = &s.seg;
            u.p1 == base
                && u.p2.0 == base.0
                && u.p2.1 >= base.1 + 28.
                && !s.is_jump
                && !u.paint_only
                && matches!(u.state, State::FullPrivilege { s: LineState::Full })
        })
    };
    let intact = |arm: &PendingArm| {
        arm.segments[0].seg.p1 == root
            && arm.segments[0].seg.p2 == arm.segments[1].seg.p1
            && arm.segments[..=1].iter().all(|s| {
                !s.is_jump
                    && !s.seg.paint_only
                    && matches!(s.seg.state, State::FullPrivilege { s: LineState::Gray })
            })
    };
    if !after(left, li, point(d))
        || !after(mid, 1, point(q))
        || !intact(mid)
        || !intact(right)
        || right.segments[1].seg.p2.1 < t.y as f64 + 44.
        || right.segments[1].seg.p2.0 != t.x as f64
        || dots.iter().any(|u| {
            !u.dead
                && !std::ptr::eq(u, d)
                && !std::ptr::eq(u, q)
                && !std::ptr::eq(u, t)
                && u.x >= d.x - 11
                && u.x <= t.x + 11
                && u.y >= d.y - 11
                && u.y <= t.y + 23
        })
    {
        return None;
    }
    let locate = |arm: &PendingArm, k: usize| {
        let seg = &arm.segments[k].seg;
        one(lines
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (*p == (seg.p1, seg.p2)).then_some(i)))
    };
    let sites = [
        locate(mid, 0)?,
        locate(mid, 1)?,
        locate(right, 0)?,
        locate(right, 1)?,
    ];
    let start = point(d);
    let attempt = point(q);
    // The failure still enters the fallback vertically. Keep a real
    // bend in its two approach strokes. Making them collinear discards
    // the two existing hoverable joins.
    let refusal = (t.x - 20, t.y);
    let fail = (refusal.0 as f64, refusal.1 as f64);
    let to = right.segments[1].seg.p2;
    // Leave sideways at the first test. Turning above the copy
    // keeps its shaft clear of both the bend and the next loan.
    let turn = (attempt.0, start.1);
    let below = (to.0, fail.1 + 28.);
    let rap = mid.rap.clone();
    for (arm, indices, path) in [
        (m, [sites[0], sites[1]], [start, turn, attempt]),
        (r, [sites[2], sites[3]], [fail, below, to]),
    ] {
        let PendingStroke::Arm(arm) = &mut strokes[arm] else {
            unreachable!()
        };
        for (k, x) in indices.into_iter().enumerate() {
            let seg = &mut arm.segments[k].seg;
            (seg.p1, seg.p2) = (path[k], path[k + 1]);
            lines[x] = (seg.p1, seg.p2);
        }
    }
    append(
        q,
        rap,
        vec![ink(attempt, fail, loan(), (q.row, q.row))],
        strokes,
        lines,
    );
    let tail = (d.x, d.y + 12);
    arrows.end_ys.insert((first, d.hash), tail.1);
    arrows.end_ys.insert((second, q.hash), q.y + 12);
    dots[i].exit_spur = true;
    dots[i].exit_junction = Some(tail);
    // Leave the incoming end of the second active vertical free
    // for the already scheduled guard borrow (arm_occurrences).
    dots[j].y += 12;
    dots[k].x = refusal.0;
    Some(())
}
pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    arrows: &mut ModelArrows,
) {
    for i in 0..dots.len() {
        let d = &dots[i];
        if d.dead
            || d.exit_spur
            || d.drop
            || d.events.as_slice() != ["static_lend", "static_reacquire", "duplicate"]
        {
            continue;
        }
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == d.body && !b.guard_false_blocks.is_empty())
        else {
            continue;
        };
        let choose = |events: &[&str]| {
            one(dots.iter().enumerate().filter_map(|(i, s)| {
                (!s.dead
                    && !s.exit_spur
                    && !s.drop
                    && s.hash == d.hash
                    && s.body == d.body
                    && s.events.as_slice() == events
                    && s.row > d.row)
                    .then_some(i)
            }))
        };
        let (Some(j), Some(k)) = (
            choose(&["static_reacquire", "duplicate"]),
            choose(&["conditional_release"]),
        ) else {
            continue;
        };
        separate(b, dots, [i, j, k], strokes, lines, arrows);
    }
}
