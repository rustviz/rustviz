//! Keep a compulsory guard read in front of either outcome. A loan
//! taken for a ref mut binding needs its own path to a failed guard.
use super::*;

pub(super) fn arm(d: &SingleDot) -> Option<Key> {
    let contract::MarkHandle::Dot { leg, .. } = d.contract_mark.as_ref()? else {
        return None;
    };
    leg.0.last().copied()
}

// A tuple or wildcard arm can have a guard but no discriminant test.
// When every way out goes through the read, start the second approach
// only after the read. A later operand of && need not run.
fn copy(
    b: &SingleBody,
    d: &SingleDot,
    dots: &[SingleDot],
    strokes: &mut [PendingStroke],
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let at = one(d.identity.effects.iter())?;
    let pos = at.occurrence.at;
    let key = *b.guard_arm.get(&pos)?;
    let cfg = &b.model.exec_order;
    if at.role != Fx::Copy
        || key.1 != 0
        || arm(d)? != key
        || !b.match_branches.contains(&key.0)
        || b.arm_labels.get(&key.0)?.len() != 2
        || cfg.block_reaches(pos.block, pos.block)
        || b.guard_bypassed_arms
            .get(&key)
            .is_some_and(|v| v.contains(&1))
    {
        return None;
    }
    // The scope marker of a Copy parameter can have no operation
    // of its own. The two arm entries give us a stronger test: in
    // this match, reaching either arm requires the same read.
    for arm in [0, 1] {
        let mut seen = false;
        for &(br, index, target) in &b.arm_entries {
            if br == key.0 && index == arm {
                if !cfg.block_dominates(pos.block, target) || target == pos.block {
                    return None;
                }
                seen = true;
            }
        }
        if !seen {
            return None;
        }
    }
    if dots
        .iter()
        .filter(|t| !t.dead && t.body == d.body && t.hash == d.hash && t.y > d.y)
        .flat_map(|t| t.at.iter())
        .any(|&u| !cfg.dominates(pos, u))
        || !b
            .switch_terminators
            .iter()
            .any(|&s| b.guard_arm.get(&s) == Some(&key) && cfg.acyclic_reaches(pos, s))
    {
        return None;
    }
    let (l, i) = lane(strokes, key, d, false)?;
    let r = one(strokes.iter().enumerate().filter_map(|(j, p)| {
        matches!(p, PendingStroke::Arm(a) if !a.decorative && a.hash == d.hash
            && BranchId(a.branch as u32) == key.0 && a.arm == 1)
        .then_some(j)
    }))?;
    let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r]) else {
        return None;
    };
    let part = right.segments.first()?;
    let q = &part.seg;
    if i != 0
        || part.is_jump
        || q.paint_only
        || left.segments[i].seg.p1 != q.p1
        || q.p2.1 != point(d).1
        || q.p2.0 <= point(d).0 + 24.
        || !matches!(
            q.state,
            State::FullPrivilege {
                s: LineState::Full | LineState::Gray
            }
        )
        || dots
            .iter()
            .any(|m| !m.dead && m.x > d.x && m.x as f64 <= q.p2.0 && (m.y - d.y).abs() < 10)
    {
        return None;
    }
    let k = one(lines
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| (*p == (q.p1, q.p2)).then_some(idx)))?;
    let PendingStroke::Arm(right) = &mut strokes[r] else {
        return None;
    };
    right.segments[0].seg.p1 = point(d);
    lines[k].0 = point(d);
    Some(())
}

fn binding(
    b: &SingleBody,
    source: usize,
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<()> {
    let d = &dots[source];
    let key = arm(d)?;
    let next = (key.0, key.1 + 1);
    let issue = one(d.identity.effects.iter())?;
    let EffectSlot::Loan(loan) = &issue.slot else {
        return None;
    };
    let at = issue.occurrence.at;
    let false_edges = &b.guard_false_blocks.get(&key)?.0;
    let cfg = &b.model.exec_order;
    if issue.role != Fx::Borrow
        || !b.match_branches.contains(&key.0)
        || loan.origin != "borrowck"
        || !matches!(b.loan_kinds.get(&loan.loan), Some(LoanKind::Mutable))
        || cfg.block_reaches(at.block, at.block)
    {
        return None;
    }
    let (k, t) = one(dots.iter().enumerate().filter(|(_, t)| {
        !t.dead
            && !t.exit_spur
            && t.body == d.body
            && t.hash == d.hash
            && t.row == d.row
            && t.y == d.y
            && t.x >= d.x + 36
            && arm(t) == Some(next)
            && t.events.as_slice() == ["conditional_release"]
            && !t.identity.effects.is_empty()
            && t.identity.effects.iter().all(|e| {
                let cut = &e.occurrence;
                e.slot == issue.slot
                    && e.role == Fx::BorrowEnd
                    && b.guard_arm.get(&cut.at) == Some(&key)
                    && cfg.dominates(at, cut.at)
                    && cut
                        .successor
                        .is_some_and(|s| false_edges.contains(&s.block))
            })
    }))?;
    let (l, i) = lane(strokes, key, d, false)?;
    let (r, j) = lane(strokes, next, t, false)?;
    let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r]) else {
        return None;
    };
    if left.segments.first()?.seg.p1 != right.segments.first()?.seg.p1
        || left.segments[i].seg.p2 != point(d)
        || right.segments[..=j].iter().any(|s| {
            s.is_jump || s.seg.paint_only || !matches!(s.seg.state, State::FullPrivilege { .. })
        })
    {
        return None;
    }
    let rap = left.rap.clone();
    let rows = (d.row, d.row);
    let direct = b
        .guard_bypassed_arms
        .get(&key)
        .is_some_and(|s| s.contains(&next.1));
    let mut entries = b
        .arm_entries
        .iter()
        .filter(|&&(br, index, _)| (br, index) == next)
        .peekable();
    entries.peek()?;
    if !direct && entries.any(|&(_, _, dest)| !cfg.block_dominates(at.block, dest)) {
        return None;
    }
    let end = point(t);
    // The branch point can be only ten pixels above the row.
    // Keep both ends of the new short approach outside its disk.
    let mid = [((d.x + t.x) / 2, d.y), (d.x + 17, d.y)]
        .into_iter()
        .find(|&(x, y)| {
            !dots.iter().any(|p| {
                !p.dead
                    && (p.x - x).abs() < 12
                    && (p.y - y).abs() < 12
                    && (p.x - x).pow(2) + (p.y - y).pow(2) < 144
            })
        })?;
    let cut = (mid.0 as f64, mid.1 as f64);
    let mut parts = vec![ink(point(d), cut, State::RevokedPrivilege, rows)];
    if direct {
        let q = &right.segments.get(j + 1)?.seg;
        if q.p1 != end || q.p1.0 != q.p2.0 || !matches!(q.state, State::FullPrivilege { .. }) {
            return None;
        }
        parts.push(ink(cut, end, q.state.clone(), rows));
    } else {
        let PendingStroke::Arm(right) = &mut strokes[r] else {
            return None;
        };
        if !reroot(right, j, cut, end, false, lines) {
            return None;
        }
    }
    append(d, rap, parts, strokes, lines);
    dots[k].x = mid.0;
    dots[k].y = mid.1;
    Some(())
}

// A release can sit inside a straight skipped interval leading
// to the second Some arm. That arm is available *only* after the
// first guard fails. Keep the original skipped pieces after the
// release, tiling the remaining interval without a branch above it.
pub(super) fn inside(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    right: &mut PendingArm,
    j: usize,
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let issue = one(d.identity.effects.iter().filter(|q| {
        q.role == Fx::Borrow
            && t.identity
                .effects
                .iter()
                .any(|e| e.slot == q.slot && e.role == Fx::BorrowEnd)
    }))?;
    let key = *b.guard_arm.get(&issue.occurrence.at)?;
    let next = (key.0, key.1 + 1);
    let order = &b.model.exec_order;
    if arm(t)? != next
        || arm(d)? != key
        || t.events.as_slice() != ["static_reacquire"]
        || d.y != t.y
        || d.row != t.row
        || !b.guard_false_blocks.contains_key(&key)
        || !b.match_branches.contains(&key.0)
        || b.guard_bypassed_arms
            .get(&key)
            .is_some_and(|v| v.contains(&next.1))
        || !b
            .arm_entries
            .iter()
            .any(|&(br, index, _)| (br, index) == next)
        || b.arm_entries.iter().any(|&(br, index, target)| {
            (br, index) == next && !order.block_dominates(issue.occurrence.at.block, target)
        })
    {
        return None;
    }
    after_release(right, j, point(t), lines, false)
}

pub(super) fn after_release(
    right: &mut PendingArm,
    j: usize,
    at: Point,
    lines: &mut [(Point, Point)],
    owns: bool,
) -> Option<()> {
    let prefix = &mut right.segments[..=j];
    let low = prefix.last()?.seg.p2.1;
    let step = (low - at.1) / prefix.len() as f64;
    let minimum = if owns { 10. } else { 12. };
    if step < minimum
        || prefix.last()?.seg.p1.1 >= at.1
        || prefix.windows(2).any(|z| z[0].seg.p2 != z[1].seg.p1)
        || prefix.iter().any(|p| {
            p.is_jump
                || p.seg.paint_only
                || p.seg.p1.0 != at.0
                || p.seg.p2.0 != at.0
                || p.seg.p1.1 >= p.seg.p2.1
                || !(matches!(p.seg.state, State::FullPrivilege { s: LineState::Gray })
                    || owns && matches!(p.seg.state, State::FullPrivilege { s: LineState::Full }))
        })
    {
        return None;
    }
    let indices = prefix
        .iter()
        .map(|p| {
            one(lines
                .iter()
                .enumerate()
                .filter_map(|(i, v)| (*v == (p.seg.p1, p.seg.p2)).then_some(i)))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut prev = at;
    let last = prefix.len() - 1;
    // If a call shares this endpoint, its icon covers the top
    // of the first segment. Leave some of that segment exposed.
    // Take at most two pixels from each subsequent piece.
    let extra = if owns {
        (14. - step).clamp(0., 2. * last as f64)
    } else {
        0.
    };
    let following = step - extra / last.max(1) as f64;
    for (idx, (part, line)) in prefix.iter_mut().zip(indices).enumerate() {
        let to = if idx == last {
            (at.0, low)
        } else {
            (at.0, at.1 + step + extra + following * idx as f64)
        };
        (part.seg.p1, part.seg.p2) = (prev, to);
        lines[line] = (prev, to);
        prev = to;
    }
    Some(())
}

pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    for i in 0..dots.len() {
        let d = &dots[i];
        if d.dead || d.exit_spur || d.drop {
            continue;
        }
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == d.body && !b.guard_arm.is_empty())
        else {
            continue;
        };
        match d.events.as_slice() {
            ["duplicate"] => {
                copy(b, d, dots, strokes, lines);
            }
            ["mutable_lend"] => {
                binding(b, i, dots, strokes, lines);
            }
            _ => {}
        }
    }
}
