//! A loan taken part way through an && condition can end on the
//! failed test. The earlier route to the same arm never took the
//! loan. It must not run through this release.
use super::*;

fn edge(b: &SingleBody, d: &SingleDot, t: &SingleDot) -> Option<Key> {
    let key = guard_split::arm(d)?;
    let next = (key.0, 1);
    if key.1 != 0
        || guard_split::arm(t)? != next
        || d.hash != t.hash
        || d.body != t.body
        || d.x + 42 > t.x
        || d.y > t.y
        || !matches!(
            d.events.as_slice(),
            ["static_lend"] | ["static_lend", "static_reacquire"]
        )
        || t.events.as_slice() != ["static_reacquire"]
    {
        return None;
    }
    let test = &t.identity.effects.iter().next()?.occurrence;
    let fail = test.successor?;
    let order = &b.model.exec_order;
    if !b.later_tests.contains(&(next.0, next.1, test.at))
        || !b.arm_entries.contains(&(next.0, next.1, fail.block))
        || !b.switch_terminators.contains(&test.at)
        || t.identity.effects.iter().any(|e| {
            e.role != Fx::BorrowEnd
                || e.occurrence.at != test.at
                || e.occurrence.successor != Some(fail)
        })
    {
        return None;
    }
    let issue = one(d.identity.effects.iter().filter(|q| q.role == Fx::Borrow))?;
    let EffectSlot::Loan(id) = &issue.slot else {
        return None;
    };
    let at = issue.occurrence.at;
    if id.origin!="borrowck" || !matches!(b.loan_kinds.get(&id.loan),Some(LoanKind::Shared))
        || !t.identity.effects.iter().any(|e|e.slot==issue.slot)
        || order.block_reaches(at.block,at.block)
        || !order.dominates(at,test.at)
        || !order.acyclic_reaches(at,test.at)
        // A different failure can reach this arm without the loan.
        // Both failed tests can have the same successor block.
        || !b.arm_entries.iter().any(|&(br,a,to)|
            (br,a)==next && !order.block_dominates(at.block,to))
    {
        return None;
    }
    // If the issue and a release share a point, the latter must
    // belong to a later step on the successful side of this test.
    if d.identity.effects.iter().any(|q| {
        q.role != Fx::Borrow
            && (q.role != Fx::BorrowEnd
                || !order.acyclic_reaches(test.at, q.occurrence.at)
                || q.occurrence.at == fail
                || order.acyclic_reaches(fail, q.occurrence.at))
    }) {
        return None;
    }
    Some(key)
}

// A borrow arrow can cross the far arm at the height of its
// first turn. Keep the turn clear of that row so the user can
// still point at both ends of the dashed stroke.
fn lower_turn(arm: &mut PendingArm, height: f64, lines: &mut [(Point, Point)]) -> Option<()> {
    let [a, b, ..] = arm.segments.as_mut_slice() else {
        return None;
    };
    if ![&*a, &*b].iter().all(|s| {
        !s.is_jump
            && !s.seg.paint_only
            && matches!(s.seg.state, State::FullPrivilege { s: LineState::Gray })
    }) {
        return None;
    }
    let (first, second) = (&mut a.seg, &mut b.seg);
    if first.p2 != second.p1
        || first.p2.1 != height
        || first.p1.0 >= first.p2.0
        || second.p2.0 != second.p1.0
        || second.p2.1 < height + 40.
    {
        return None;
    }
    let index = |piece| {
        one(lines
            .iter()
            .enumerate()
            .filter_map(|(i, w)| (*w == piece).then_some(i)))
    };
    let x = index((first.p1, first.p2))?;
    let y = index((second.p1, second.p2))?;
    first.p2.1 += 12.;
    second.p1 = first.p2;
    lines[x].1 = first.p2;
    lines[y].0 = first.p2;
    Some(())
}

fn separate(
    b: &SingleBody,
    d: &SingleDot,
    t: &SingleDot,
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<(i64, i64)> {
    let branch = edge(b, d, t)?;
    let (l, _) = lane(strokes, branch, d, false)?;
    let (r, j) = lane(strokes, (branch.0, 1), t, false)?;
    let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r]) else {
        return None;
    };
    if left.segments.first()?.seg.p1 != right.segments.first()?.seg.p1
        || right.segments[..=j].iter().any(|q| {
            q.seg.paint_only || q.is_jump || !matches!(q.seg.state, State::FullPrivilege { .. })
        })
    {
        return None;
    }
    let rap = left.rap.clone();
    let last = point(t);
    let mut old = strokes.iter().enumerate().filter_map(|(k, s)| {
        let PendingStroke::Arm(a) = s else {
            return None;
        };
        let [first, second] = a.segments.as_slice() else {
            return None;
        };
        let x = &first.seg;
        let y = &second.seg;
        (a.decorative
            && a.hash == d.hash
            && x.paint_only
            && y.paint_only
            && x.p2 == y.p1
            && y.p2 == last
            && x.p1.0 == d.x as f64
            && (x.p1.1 == d.y as f64 || x.p1.1 == d.y as f64 + 22.)
            && x.p1.0 < x.p2.0
            && x.p2.0 < y.p2.0)
            .then_some((k, x.p1, x.p2))
    });
    let prior = old.next();
    if old.next().is_some() || prior.is_none() && d.events.as_slice() == ["static_lend"] {
        return None;
    }
    // Reuse the route drawn for this test. If the first point
    // already records a later release, other crossings out of it
    // belong to other tests and must stay exactly as they were.
    let start = prior.map_or(point(d), |(_, p, _)| p);
    let mut end = last;
    let same = d.y == t.y;
    if same {
        let next = &right.segments.get(j + 1)?.seg;
        if next.p1 != last
            || next.p2.0 != last.0
            || next.p2.1 < last.1 + 29.
            || !matches!(next.state, State::FullPrivilege { .. })
        {
            return None;
        }
        end.1 += 24.;
    } else if last.1 - start.1 < 30. {
        return None;
    }
    // Keep the turn on the release's own row. On a tall
    // crossing, leave the first lane early enough to miss its
    // other uses and the separate crossing for a later test.
    // A still later test can cross to a lower point on the same
    // lane. Keep that crossing outside this release disk. Only
    // the two segments being replaced can be ignored.
    let clear = |&(x, y): &(i64, i64)| {
        let c = (x as f64, y as f64);
        !dots
            .iter()
            .any(|p| !p.dead && (p.x - x).abs() < 11 && (p.y - y).abs() < 11)
            && !lines.iter().any(|&piece| {
                if prior.is_some_and(|(_, a, mid)| piece == (a, mid) || piece == (mid, last)) {
                    return false;
                }
                crate::svg_generator::svg_frontend::arrow_cost::off_piece(c, piece) < 10.
            })
    };
    let at = if same {
        // A borrow can also have an arrow across other bindings.
        // Keep the end near that row, so the arrow goes around
        // the release and the corners of the neighboring arms.
        let x = (d.x + t.x) / 2;
        [(x, t.y + 4), (x, t.y + 12)].into_iter().find(clear)?
    } else {
        [(t.x - 17, t.y - 4), (t.x - 12, t.y - 10)]
            .into_iter()
            .find(clear)?
    };
    let cut = (at.0 as f64, at.1 as f64);
    let rows = (d.row, t.row);
    let mut parts = Vec::new();
    if same {
        parts.push(ink(start, cut, loan(), rows));
    } else {
        let turn = (cut.0, start.1 + 14.);
        parts.push(ink(start, turn, loan(), rows));
        parts.push(ink(turn, cut, loan(), rows));
    }
    parts.push(ink(
        cut,
        end,
        State::FullPrivilege { s: LineState::Full },
        (t.row, t.row),
    ));
    if let Some((k, a, mid)) = prior {
        let index = |seg| {
            one(lines
                .iter()
                .enumerate()
                .filter_map(|(i, p)| (*p == seg).then_some(i)))
        };
        let x = index((a, mid))?;
        let y = index((mid, last))?;
        let PendingStroke::Arm(p) = &mut strokes[k] else {
            return None;
        };
        lines[x] = (parts[0].seg.p1, parts[0].seg.p2);
        lines[y] = (parts[1].seg.p1, parts[1].seg.p2);
        for part in &parts[2..] {
            lines.push((part.seg.p1, part.seg.p2));
        }
        p.segments = parts;
    } else {
        append(d, rap, parts, strokes, lines);
    }
    if !same
        && j == 1
        && start == point(d)
        && d.events.as_slice() == ["static_lend", "static_reacquire"]
    {
        if let PendingStroke::Arm(right) = &mut strokes[r] {
            lower_turn(right, start.1, lines);
        }
    }
    Some(at)
}

pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    for k in 0..dots.len() {
        let t = &dots[k];
        if t.dead || t.drop || t.exit_spur || t.events.as_slice() != ["static_reacquire"] {
            continue;
        }
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == t.body && !b.later_tests.is_empty())
        else {
            continue;
        };
        let Some(d) = one(dots.iter().filter(|p| {
            !p.dead
                && !p.drop
                && !p.exit_spur
                && p.hash == t.hash
                && p.body == t.body
                && edge(b, p, t).is_some()
        })) else {
            continue;
        };
        if let Some(at) = separate(b, d, t, dots, strokes, lines) {
            (dots[k].x, dots[k].y) = at;
        }
    }
}
