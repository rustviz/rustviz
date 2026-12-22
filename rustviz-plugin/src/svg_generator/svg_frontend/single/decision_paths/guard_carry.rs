//! A guard can read a variable the match doesn't take apart. When the
//! guard fails, the next arm still has it, so that arm's line starts at
//! the guard, as the matched value's does.
use super::*;

/// The guard's arm, when `d` is where that guard reads the variable or
/// passes, and `t` is the first dot of the arm a failed guard leads to.
fn held(b: &SingleBody, dots: &[SingleDot], d: &SingleDot, t: &SingleDot) -> Option<Key> {
    let known = ["static_lend", "static_reacquire", "hold_end"];
    if (t.body, t.hash) != (d.body, d.hash)
        || d.events.is_empty()
        || !d.events.iter().all(|e| known.contains(e))
    {
        return None;
    }
    let key = guard_split::arm(d)?;
    let next = (key.0, key.1 + 1);
    let first = dots
        .iter()
        .filter(|p| {
            !p.dead && p.body == d.body && p.hash == d.hash && guard_split::arm(p) == Some(next)
        })
        .min_by_key(|p| p.y)?;
    if !b.match_branches.contains(&key.0) || (first.x, first.y) != (t.x, t.y) {
        return None;
    }
    let failed = &b.guard_false_blocks.get(&key)?.0;
    let cfg = &b.model.exec_order;
    let to = |block| {
        failed
            .iter()
            .any(|&f| f == block || cfg.block_dag_reaches(f, block))
    };
    let tested = |from| {
        b.switch_terminators.iter().any(|s| {
            b.guard_arm.get(s) == Some(&key)
                && (s.block == from || cfg.block_dag_reaches(from, s.block))
        })
    };
    let own = &d.identity.effects;
    (own.iter()
        .any(|e| b.guard_arm.get(&e.occurrence.at) == Some(&key))
        // Everything on `d` is over before the test, or needs it to pass. A
        // reference that is done before the test has no line to carry on.
        && own.iter().all(|e| {
            let at = &e.occurrence;
            let after = at.successor.map_or(at.at.block, |s| s.block);
            !to(after)
                && (e.role != Fx::HoldEnd || !tested(after))
        })
        // (An arm nothing tests for, `Ok(_)` after `Ok(n) if ..`, has no
        // entry of its own. What `t` states is on its path then.)
        && (b.arm_entries
            .iter()
            .any(|&(branch, arm, entry)| (branch, arm) == next && to(entry))
            || t.identity.effects.iter().any(|e| to(e.occurrence.at.block))))
    .then_some(key)
}

/// Whether the next arm's line can start at `from`: its strokes follow each
/// other and are vertical below it.
pub(super) fn free(arm: &PendingArm, end: usize, from: Point, lines: &[(Point, Point)]) -> bool {
    let part = &arm.segments[..=end];
    let x = part[end].seg.p2.0;
    part.windows(2).all(|p| p[0].seg.p2 == p[1].seg.p1)
        && part.iter().all(|s| {
            let q = &s.seg;
            !s.is_jump
                && !q.paint_only
                && (q.p2.1 <= from.1 || q.p1.0 == x && q.p2.0 == x)
                && lines.contains(&(q.p1, q.p2))
        })
}

/// Start the line of the next arm at `from`: level with it to the arm's own
/// axis, then down as before. Strokes that lay above `from` make up the level
/// part. Without any, it is a new stroke, which is returned.
pub(super) fn corner(
    arm: &mut PendingArm,
    end: usize,
    from: Point,
    to: Point,
    lines: &mut [(Point, Point)],
) -> Option<PendingArmSeg> {
    let part = &mut arm.segments[..=end];
    let above = part.iter().take_while(|s| s.seg.p2.1 <= from.1).count();
    let state = part[0].seg.state.clone();
    let rows = part[0].seg.rows;
    // (Meet the dot inside its disk.)
    let stop = if to.1 == from.1 { to.0 - 2.5 } else { to.0 };
    let mut prev = from;
    for (i, s) in part.iter_mut().enumerate() {
        let old = (s.seg.p1, s.seg.p2);
        if i < above {
            let share = (i + 1) as f64 / above as f64;
            s.seg.p1 = prev;
            s.seg.p2 = (from.0 + share * (stop - from.0), from.1);
            prev = s.seg.p2;
        } else if i == above {
            s.seg.p1 = (to.0, from.1);
        }
        if let Some(line) = lines.iter_mut().find(|line| **line == old) {
            *line = (s.seg.p1, s.seg.p2);
        }
    }
    (above == 0).then(|| ink(from, (to.0, from.1), state, rows))
}

/// Lead the next arm's line out of `d`. An arm that can be reached past
/// the guard as well keeps its own line, and the failed guard joins it.
fn connect(
    d: &SingleDot,
    t: &SingleDot,
    key: Key,
    bypassed: bool,
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<()> {
    let next = (key.0, key.1 + 1);
    let (reference, (l, pos)) = [false, true]
        .into_iter()
        .find_map(|r| Some((r, find_lane(strokes, key, d, false, r)?)))?;
    let (r, end) = find_lane(strokes, next, t, bypassed, reference)?;
    let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r]) else {
        return None;
    };
    let fork = left.segments.first()?.seg.p1;
    if fork != right.segments.first()?.seg.p1 {
        return None;
    }
    let (from, to) = (point(d), point(t));
    // Another rule can have joined the two arms already.
    let joined = strokes.iter().any(|s| {
        let PendingStroke::Arm(a) = s else {
            return false;
        };
        a.hash == d.hash
            && a.segments.iter().any(|s| {
                let (p, q) = (s.seg.p1, s.seg.p2);
                p != fork
                    && p.0 == from.0
                    && q.0 > p.0
                    && q.0 <= to.0
                    && p.1 >= from.1
                    && q.1 < to.1 + 60.
            })
    });
    if joined {
        return None;
    }
    let rap = left.rap.clone();
    if bypassed {
        let meets = right.segments.iter().any(|s| {
            let q = &s.seg;
            !q.paint_only && q.p1.0 == to.0 && q.p2.0 == to.0 && q.p1.1 < from.1 && from.1 <= q.p2.1
        });
        let state = left.segments[pos].seg.state.clone();
        let part = meets.then(|| ink(from, (to.0, from.1), state, (d.row, d.row)))?;
        append(d, rap, vec![part], strokes, lines);
        return Some(());
    }
    if !free(right, end, from, lines) {
        return None;
    }
    let PendingStroke::Arm(right) = &mut strokes[r] else {
        return None;
    };
    if let Some(part) = corner(right, end, from, to, lines) {
        append(d, rap, vec![part], strokes, lines);
    }
    Some(())
}

pub(super) fn route(
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    arrows: &ModelArrows,
) {
    // (From the right: a line that is led on no longer starts at the fork.)
    let mut order: Vec<_> = dots
        .iter()
        // (Beside an arrow the line needs another height: guard_rest.)
        .filter(|d| !d.dead && !d.exit_spur && !d.drop && guard_rest::leaving(d, arrows) == 0)
        .collect();
    order.sort_by_key(|d| std::cmp::Reverse(d.x));
    for d in order {
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == d.body && !b.guard_false_blocks.is_empty())
        else {
            continue;
        };
        let landing = one(dots
            .iter()
            .filter(|t| !t.dead && !t.exit_spur && !t.drop && t.x - d.x >= 36 && t.y >= d.y)
            .filter_map(|t| Some((t, held(b, dots, d, t)?))));
        if let Some((t, key)) = landing {
            let bypassed = b
                .guard_bypassed_arms
                .get(&key)
                .is_some_and(|a| a.contains(&(key.1 + 1)));
            connect(d, t, key, bypassed, strokes, lines);
        }
    }
}
