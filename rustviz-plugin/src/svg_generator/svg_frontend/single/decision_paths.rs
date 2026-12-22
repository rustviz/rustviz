//! Complete the routes between already registered control points.
use super::break_routes::ink;
use super::*;
use crate::facts::draw_model::BranchId;
use crate::svg_generator::data::GivenArrow;
#[path = "decision_paths/guard_attempt.rs"]
mod guard_attempt;
#[path = "decision_paths/condition_attempt.rs"]
mod condition_attempt;
type Point = (f64, f64);

fn point(d: &SingleDot) -> Point {
    (d.x as f64, d.y as f64)
}

// Some split temporaries have one placement for the aggregate and
// another, on a child arm, for the extracted field. The receiver
// identifies the exact move even if the aggregate has multiple sites.
fn payload(dots: &[SingleDot], arrows: &mut ModelArrows) {
    for (_, event) in &arrows.events {
        let GivenArrow::Move { from, to, id, .. } = event else {
            continue;
        };
        let (Some(from), Some(to)) = (from.extract_rap(), to.extract_rap()) else {
            continue;
        };
        if !from.is_temporary() || to.is_fn() {
            continue;
        }
        let key = (*id, *from.hash());
        let origin = arrows.ends.get(&key);
        let Some(&dest) = arrows.ends.get(&(*id, *to.hash())) else {
            continue;
        };
        let mut matches = dots.iter().filter(|d| {
            d.hash == *from.hash()
                && !d.dead
                && d.events.as_slice() == ["move"]
                && dots.iter().any(|a| {
                    a.hash == d.hash
                        && a.body == d.body
                        && origin.is_none_or(|x| a.x == *x)
                        && a.x != d.x
                        && (a.row == d.row || d.y - a.y == 10)
                        && a.events.contains(&"acquire")
                        && a.events.contains(&"branch")
                        && a.y < d.y
                        && dots.iter().any(|t| {
                            t.body == d.body
                                && t.hash == *to.hash()
                                && t.row == a.row
                                && t.x == dest
                                && t.y == a.y
                                && t.identity.effects.iter().any(|target| {
                                    target.role == Fx::Move
                                        && d.identity.effects.iter().any(|src| {
                                            src.role == Fx::Move
                                                && src.occurrence.at == target.occurrence.at
                                        })
                                })
                        })
                })
        });
        if let (Some(d), None) = (matches.next(), matches.next()) {
            arrows.ends.insert(key, d.x);
            arrows.end_ys.insert(key, d.y);
        }
    }
}

fn append(
    d: &SingleDot,
    rap: ResourceAccessPoint,
    segments: Vec<PendingArmSeg>,
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) {
    let y = segments[0].seg.p1.1;
    lines.extend(segments.iter().map(|p| (p.seg.p1, p.seg.p2)));
    pending.push(PendingStroke::Arm(PendingArm {
        owner_key: d.owner_key,
        is_member: d.is_member,
        hash: d.hash,
        rap,
        branch: 0,
        arm: 0,
        own_y: None,
        split_row: y,
        stop_at: None,
        group_attrs: String::new(),
        segments,
        decorative: true,
    }));
}

// A plain scope end on a failing let-else belongs to the unselected
// arm. On the other arm the matched fields are already moved by
// the join. Resume the exact post-match brush at the successful split.
fn partial(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    width: i32,
) {
    for d in dots {
        if d.dead
            || d.events.as_slice() != ["exit_path_scope_end"]
            || !d
                .identity
                .effects
                .iter()
                .any(|e| e.role == Fx::Drop && e.occurrence.exit.is_some())
        {
            continue;
        }
        let Some(join) = dots
            .iter()
            .filter(|n| n.body == d.body && n.hash == d.hash && n.y > d.y)
            .min_by_key(|n| n.y)
        else {
            continue;
        };
        if join.events.as_slice() != ["branch_join"] || d.x != join.x || join.y - d.y < 20 {
            continue;
        }
        let (x, y) = point(d);
        let Some(live) = pending.iter().find_map(|entry| match entry {
            PendingStroke::Line(l)
                if l.hash == d.hash
                    && l.line.y2 == d.y
                    && l.line.x2 == x
                    && l.line.y1 <= d.y - 18
                    && matches!(l.state, State::FullPrivilege { s: LineState::Full }) =>
            {
                Some(l)
            }
            _ => None,
        }) else {
            continue;
        };
        // The root can keep a nominal full brush until V2 attaches
        // the projected ownership facts. Require a move of each
        // possible payload on a sibling column on the success arms.
        let parts: Vec<_>=d.identity.effects.iter().filter(|e|e.role==Fx::Drop && matches!(&e.slot,crate::facts::draw_model::EffectSlot::Place(p) if !p.projection.is_empty())).collect();
        if parts.len() < 2
            || !parts.iter().all(|e| {
                dots.iter().any(|q| {
                    q.body == d.body
                        && q.hash != d.hash
                        && q.y == d.y
                        && q.identity
                            .effects
                            .iter()
                            .any(|m| m.role == Fx::Move && m.slot == e.slot)
                        && q.identity.effects.contains(e)
                })
            })
        {
            continue;
        }
        if !pending.iter().any(|entry|matches!(entry,PendingStroke::Line(l) if l.hash==d.hash && l.line.y1==join.y && l.line.x1==x && matches!(l.state,State::FullPrivilege{..}))){continue}
        if pending.iter().any(|entry| match entry {
            PendingStroke::Line(l) => l.hash == d.hash && l.line.y1 < join.y && l.line.y2 > d.y,
            PendingStroke::Arm(a) => {
                a.hash == d.hash
                    && a.segments
                        .iter()
                        .any(|s| s.seg.p1.1 < point(join).1 && s.seg.p2.1 > y)
            }
        }) {
            continue;
        }
        let Some(side) = [x + 18., x - 18.].into_iter().find(|&k| {
            k > 7.
                && k < width as f64 - 7.
                && dots
                    .iter()
                    .all(|p| (p.x as f64 - k).abs() >= 14. || (p.y - d.y).abs() >= 14)
        }) else {
            continue;
        };
        let start = (x, y - 16.);
        let mid = (side, y);
        let segs = vec![
            ink(start, mid, live.state.clone(), live.display_rows),
            ink(
                mid,
                point(join),
                State::FullPrivilege {
                    s: LineState::Uninit,
                },
                (d.row, join.row),
            ),
        ];
        append(d, live.rap.clone(), segs, pending, lines);
    }
}

// When the left test fails a short-circuit needs no call. If the test
// succeeds, the call itself can return false. Its result reaches the
// bypass after (and only after) its loan has ended.
fn short(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    for d in dots {
        if d.dead || !d.events.contains(&"mutable_reacquire") {
            continue;
        }
        let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            continue;
        };
        let Some(t) = dots.iter().find(|t| {
            t.hash == d.hash
                && t.body == d.body
                && !t.dead
                && t.x != d.x
                && t.y == d.y
                && t.events.contains(&"conditional_release")
                && t.identity.effects.iter().any(|u| {
                    u.role == Fx::BorrowEnd
                        && d.identity.effects.iter().any(|e| {
                            e.role == Fx::BorrowEnd
                                && e.slot == u.slot
                                && e.occurrence.at != u.occurrence.at
                        })
                })
        }) else {
            continue;
        };
        let Some((arm, part)) = pending.iter().find_map(|entry| {
            let PendingStroke::Arm(a) = entry else {
                return None;
            };
            if a.hash != d.hash
                || a.arm != 0
                || a.decorative
                || body.match_branches.contains(&BranchId(a.branch as u32))
            {
                return None;
            }
            let seg = a.segments.iter().find(|s| {
                s.seg.p1 == point(d)
                    && s.seg.p2.0 == point(d).0
                    && s.seg.p2.1 >= d.y as f64 + 18.
                    && matches!(s.seg.state, State::FullPrivilege { s: LineState::Full })
            })?;
            Some((a, &seg.seg))
        }) else {
            continue;
        };
        let Some(bypass) = pending.iter().find_map(|entry| {
            let PendingStroke::Arm(a) = entry else {
                return None;
            };
            if a.hash != d.hash || a.branch != arm.branch || a.arm != 1 || a.decorative {
                return None;
            }
            a.segments.iter().map(|s| &s.seg).find(|s| {
                s.p1 == point(t)
                    && s.p2.0 == point(t).0
                    && s.p2.1 >= t.y as f64 + 18.
                    && matches!(s.state, State::FullPrivilege { s: LineState::Full })
            })
        }) else {
            continue;
        };
        let end = (bypass.p1.0, bypass.p1.1 + 16.);
        let first = point(d);
        if lines.contains(&(first, end)) {
            continue;
        }
        append(
            d,
            arm.rap.clone(),
            vec![ink(first, end, part.state.clone(), part.rows)],
            pending,
            lines,
        );
    }
}

// The wildcard may be reached from a failed guard even if there is
// also a direct path here on which the guard never ran. Carry the
// permission which holds at the end of the guard to that arm.
fn guard(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    let mut additions = Vec::new();
    for entry in pending.iter() {
        let PendingStroke::Arm(a) = entry else {
            continue;
        };
        if a.decorative {
            continue;
        }
        let key = (BranchId(a.branch as u32), a.arm);
        for s in a.segments.iter().map(|p| &p.seg) {
            if s.p1.0 != s.p2.0
                || s.p2.1 - s.p1.1 < 22.
                || !matches!(
                    s.state,
                    State::PartialPrivilege { s: LineState::Full }
                        | State::FullPrivilege { s: LineState::Full }
                )
            {
                continue;
            }
            let Some(d) = dots.iter().find(|d| {
                d.hash == a.hash && !d.dead && point(d) == s.p1 && !d.identity.effects.is_empty()
            }) else {
                continue;
            };
            let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
                continue;
            };
            if !d
                .identity
                .effects
                .iter()
                .any(|e| body.guard_arm.get(&e.occurrence.at) == Some(&key))
            {
                continue;
            }
            let Some(target) = dots.iter().find(|t| {
                t.body == d.body
                    && t.hash == d.hash
                    && !t.dead
                    && t.x > d.x
                    && t.y as f64 == s.p2.1
                    && (t.events.as_slice() == ["branch_join"]
                        || t.events.as_slice() == ["guard_fail"])
            }) else {
                continue;
            };
            if !pending.iter().any(|e| {
                matches!(e,PendingStroke::Arm(p) if p.hash==a.hash && p.branch==a.branch &&
                p.arm==a.arm+1 && p.segments.iter().any(|u|u.seg.p2==point(target)))
            }) {
                continue;
            }
            let start = (s.p2.0, s.p2.1 - 16.);
            let end = point(target);
            if lines.contains(&(start, end)) {
                continue;
            }
            additions.push((d, a.rap.clone(), ink(start, end, s.state.clone(), s.rows)));
        }
    }
    for (d, rap, seg) in additions {
        append(d, rap, vec![seg], pending, lines);
    }
}

pub(super) fn connect(
    dots: &mut [SingleDot],
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    width: i32,
    bodies: &[SingleBody],
    display: &BTreeMap<ModelRow, SvgRow>,
    arrows: &mut ModelArrows,
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    payload(dots, arrows);
    partial(dots, pending, lines, width);
    short(dots, pending, lines, bodies);
    guard(dots, pending, lines, bodies);
    forced_guards(dots, pending, lines, bodies);
    guard_attempt::route(dots, pending, lines, bodies, arrows);
    condition_attempt::route(dots, pending, lines, bodies, display);
    guard_attempt::separate(dots, pending, lines, bodies);
}

// `a || b` and `x | y` lead into their arm from two tests of one row. The
// arm leaves the line once, from the dot on that row.
pub(super) fn once(dots: &[SingleDot], pending: &mut Vec<PendingStroke>, lines: &mut Vec<(Point, Point)>) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for d in dots.iter().filter(|d| !d.dead) {
        let (from, above) = (point(d), (d.x as f64, d.y as f64 - 16.));
        let entry = pending.iter().position(|entry| matches!(entry, PendingStroke::Arm(a)
            if a.hash == d.hash && !a.decorative && a.segments.iter().any(|s| s.seg.p1 == above && s.seg.p2.0 != above.0
                && dots.iter().any(|t| !t.dead && t.hash == d.hash && point(t) == s.seg.p2))));
        let Some(entry) = entry else { continue };
        let PendingStroke::Arm(a) = &pending[entry] else { continue };
        let Some(at) = a.segments.iter().position(|s| s.seg.p1 == above && s.seg.p2.0 != above.0) else { continue };
        let to = a.segments[at].seg.p2;
        let second = (to.0, to.1 + 16.);
        let twin = pending.iter().position(|entry| matches!(entry, PendingStroke::Arm(a)
            if a.hash == d.hash && a.decorative && a.segments.len() == 1
                && a.segments[0].seg.p1 == from && a.segments[0].seg.p2 == second));
        let Some(twin) = twin.filter(|_| to.1 > from.1) else { continue };
        if let PendingStroke::Arm(a) = &mut pending[entry] {
            a.segments[at].seg.p1 = from;
        }
        pending.remove(twin);
        lines.retain(|&(p, q)| (p, q) != (from, second));
        if let Some(line) = lines.iter_mut().find(|l| **l == (above, to)) {
            line.0 = from;
        }
    }
}

// Two different pattern paths may both arrive at the same guarded
// operation. Keep their two approaches, but start the gray skip only
// after the shared operation, never before it.
fn forced_guards(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    for d in dots {
        if d.dead || !d.events.contains(&"mutable_lend") || !d.events.contains(&"mutable_reacquire")
        {
            continue;
        }
        let Some(b) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            continue;
        };
        let ends = d
            .identity
            .effects
            .iter()
            .filter(|e| e.role == Fx::BorrowEnd)
            .map(|e| e.occurrence.at)
            .collect::<BTreeSet<_>>();
        if ends.len() < 2 || !ends.is_subset(&b.forced_guard_calls) {
            continue;
        }
        let Some(&(ref key, idx)) = ends.iter().find_map(|at| b.guard_arm.get(at)) else {
            continue;
        };
        if !ends
            .iter()
            .all(|at| b.guard_arm.get(at) == Some(&(*key, idx)))
        {
            continue;
        }
        let at = point(d);
        for entry in pending.iter_mut() {
            let PendingStroke::Arm(a) = entry else {
                continue;
            };
            if a.hash != d.hash || a.branch != key.0 as usize || a.arm != idx + 1 || a.decorative {
                continue;
            }
            let Some(i) = a.segments.iter().position(|s| {
                let s = &s.seg;
                s.p1.0 == s.p2.0
                    && s.p1.0 != at.0
                    && s.p1.1 + 15. <= at.1
                    && at.1 + 15. <= s.p2.1
                    && matches!(
                        s.state,
                        State::PartialPrivilege { s: LineState::Gray }
                            | State::FullPrivilege { s: LineState::Gray }
                    )
            }) else {
                continue;
            };
            if i == 0 {
                continue;
            }
            let (xs, ys) = a.segments.split_at_mut(i);
            let prev = &xs[i - 1].seg;
            let leg = &mut ys[0].seg;
            if prev.p2 != leg.p1
                || !matches!(
                    prev.state,
                    State::PartialPrivilege { s: LineState::Full }
                        | State::FullPrivilege { s: LineState::Full }
                )
            {
                continue;
            }
            let Some(edge) = lines.iter_mut().find(|e| **e == (leg.p1, leg.p2)) else {
                continue;
            };
            // Keep the bend in the same run. Otherwise its unrelated
            // neighbors would acquire two artificial hover bevels.
            let link = ink(leg.p1, at, prev.state.clone(), leg.rows);
            leg.p1 = at;
            edge.0 = at;
            lines.push((link.seg.p1, link.seg.p2));
            a.segments.insert(i, link);
        }
    }
}
