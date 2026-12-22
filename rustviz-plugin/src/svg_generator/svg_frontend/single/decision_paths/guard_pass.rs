//! A multi-line match guard can continue out of the loop before
//! its final test. Take the crossing from the still-borrowed
//! approach to that test, never from above the earlier exit.
use super::*;

// A call on the same row may share the release disk. Keep its
// hit target on the tested route, away from the direct mismatch.
fn call(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    arrows: &ModelArrows,
) -> Option<Option<usize>> {
    let issue = one(d.identity.effects.iter())?.occurrence.at;
    let end = t.identity.effects.iter().next()?.occurrence.at;
    let cfg = &b.model.exec_order;
    let mut result = None;
    for (row, event) in &arrows.events {
        let GivenArrow::PassByStaticReference { from, id, .. } = event else {
            continue;
        };
        let key = (*id, d.hash);
        if *row != t.row
            || from.extract_rap().is_none_or(|r| *r.hash() != d.hash)
            || arrows.ends.get(&key) != Some(&t.x)
            || arrows.end_ys.get(&key).is_some_and(|&y| y != t.y)
        {
            continue;
        }
        let inst = arrows.instances.get(id)?;
        if result.is_some()
            || inst.body != d.body
            || !inst.records.iter().any(|&r| {
                b.model.arrow_records[r].effect.as_ref().is_some_and(|e| {
                    let place = e.occurrence.at;
                    e.role == Fx::Borrow
                        && cfg.dominates(issue, place)
                        && cfg.acyclic_reaches(place, end)
                        && cfg.dominates(place, end)
                })
            })
        {
            return None;
        }
        result = Some(*id);
    }
    Some(result)
}

fn split(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<(i64, i64)> {
    let (key, true) = failure(b, d, t)? else {
        return None;
    };
    let next = (key.0, key.1 + 1);
    if !b.match_branches.contains(&key.0)
        || guard_split::arm(d)? != key
        || guard_split::arm(t)? != next
        || !b.guard_false_blocks.contains_key(&key)
    {
        return None;
    }
    let issue = one(d.identity.effects.iter())?;
    let at = issue.occurrence.at;
    let ends = &t.identity.effects;
    let cfg = &b.model.exec_order;
    if ends.iter().any(|e| {
        let cut = &e.occurrence;
        e.slot != issue.slot
            || !cfg.dominates(at, cut.at)
            || !cfg.acyclic_reaches(at, cut.at)
            || cut
                .successor
                .is_none_or(|to| !b.arm_entries.contains(&(next.0, next.1, to.block)))
    }) {
        return None;
    }
    let bypass = b
        .guard_bypassed_arms
        .get(&key)
        .is_some_and(|v| v.contains(&next.1));
    if !bypass
        && b.arm_entries
            .iter()
            .any(|&(br, a, to)| (br, a) == next && !cfg.block_dominates(at.block, to))
    {
        return None;
    }
    let (l, _) = lane(strokes, key, d, false)?;
    let (r, j) = lane(strokes, next, t, true)?;
    let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r]) else {
        return None;
    };
    let end = point(t);
    let start = (d.x as f64, end.1);
    let down = &right.segments[j].seg;
    if left.segments.first()?.seg.p1 != right.segments.first()?.seg.p1
        || !left.segments.iter().any(|p| {
            let s = &p.seg;
            !p.is_jump
                && !s.paint_only
                && s.p1.0 == start.0
                && s.p2.0 == start.0
                && s.p1.1 < start.1
                && start.1 <= s.p2.1
                && matches!(s.state, State::PartialPrivilege { s: LineState::Full })
        })
        || down.p1.0 != end.0
        || down.p2.0 != end.0
        || down.p1.1 >= end.1
        || end.1 >= down.p2.1
        || !matches!(down.state, State::FullPrivilege { s: LineState::Gray })
        || lines.iter().any(|(a, b)| *a == start && b.0 != a.0)
        || dots.iter().any(|p| {
            !p.dead
                && !std::ptr::eq(p, t)
                && p.x >= d.x - 7
                && p.x <= t.x + 7
                && (p.y - t.y).abs() < 9
        })
    {
        return None;
    }
    let rap = left.rap.clone();
    let rows = (t.row, t.row);
    let mid = if bypass {
        ((d.x + t.x) / 2, t.y)
    } else {
        (t.x, t.y)
    };
    let cut = (mid.0 as f64, mid.1 as f64);
    let mut parts = vec![ink(start, cut, loan(), rows)];
    if bypass {
        parts.push(ink(
            cut,
            end,
            State::FullPrivilege { s: LineState::Full },
            rows,
        ));
    } else {
        // Some followed by Some. The short initial pieces speak
        // about ownership. They are valid again once the borrow
        // ends. Keep their order, listeners and states.
        let PendingStroke::Arm(right) = &mut strokes[r] else {
            return None;
        };
        guard_split::after_release(right, j, end, lines, true)?;
    }
    append(d, rap, parts, strokes, lines);
    Some(mid)
}

pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    arrows: &mut ModelArrows,
) {
    for k in 0..dots.len() {
        let t = &dots[k];
        if t.dead
            || t.exit_spur
            || t.drop
            || !matches!(
                t.events.as_slice(),
                ["static_reacquire"] | ["conditional_release"]
            )
        {
            continue;
        }
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == t.body && !b.guard_false_blocks.is_empty())
        else {
            continue;
        };
        let Some(d) = one(dots.iter().filter(|p| {
            !p.dead
                && !p.drop
                && !p.exit_spur
                && p.hash == t.hash
                && p.body == t.body
                && p.events.as_slice() == ["static_lend"]
                && p.x + 36 <= t.x
                && p.row < t.row
                && p.y + 20 <= t.y
                && failure(b, p, t).is_some_and(|(_, issued)| issued)
        })) else {
            continue;
        };
        let Some(shared) = call(b, d, t, arrows) else {
            continue;
        };
        if let Some(at) = split(b, d, t, dots, strokes, lines) {
            if let Some(id) = shared {
                arrows.ends.insert((id, d.hash), at.0);
                arrows.end_ys.insert((id, d.hash), at.1);
            }
            (dots[k].x, dots[k].y) = at;
        }
    }
}
