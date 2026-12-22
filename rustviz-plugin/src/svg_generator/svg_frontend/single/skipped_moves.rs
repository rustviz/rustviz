//! An exit taken before a move. A test and the move it guards can share
//! one source row, and so one dot. When the return is written on a later
//! row, its stub would leave the column below a move that its path never
//! makes. Leave above the dot instead, and carry the value to the exit on
//! the exit's own lane. The same holds for the arm of an `if` that skips
//! an assignment inside the condition (`forks`), and for an arm whose first
//! mark no effect of the fork's dot can reach (`arms`). `corners` keeps an
//! arm's way back to its join off the end mark of an exit.
use super::break_routes::ink;
use super::*;
use crate::facts::exec::{ExecOrder, ExecPos};
use crate::facts::draw_model::BranchId;
use crate::facts::schema::SegmentPoint;

type Point = (f64, f64);

/// The rise from a dot to a departure on the same row.
const RISE: f64 = 16.;

fn point(d: &SingleDot) -> Point {
    (d.x as f64, d.y as f64)
}

/// Where the paths ending at this mark leave: the exits of its drops.
/// A shared cleanup block is also reached by paths of other exits.
fn exits(d: &SingleDot) -> BTreeSet<Location> {
    d.identity
        .effects
        .iter()
        .filter(|e| e.role == Fx::Drop)
        .filter_map(|e| e.occurrence.exit)
        .collect()
}

/// Whether no path that ends at `exit` has made any move of `d`, or any
/// other effect that `d` states. Loop edges count: an earlier pass that
/// moved the value does pass the dot.
fn skipped(d: &SingleDot, exit: &SingleDot, order: &ExecOrder) -> bool {
    let ends = exits(exit);
    let effects = &d.identity.effects;
    !ends.is_empty()
        && effects.iter().any(|m| {
            m.role == Fx::Move
                && exit
                    .identity
                    .effects
                    .iter()
                    .any(|e| e.role == Fx::Drop && e.slot == m.slot)
        })
        && effects
            .iter()
            .all(|m| ends.iter().all(|&end| !order.can_reach(m.occurrence.at, end)))
}

fn distance(a: Point, b: Point, p: Point) -> f64 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let len = x * x + y * y;
    let t = if len < 0.01 { 0. } else { (((p.0 - a.0) * x + (p.1 - a.1) * y) / len).clamp(0., 1.) };
    (a.0 + x * t - p.0).hypot(a.1 + y * t - p.1)
}

/// A way into a lane, in the lane's own brush.
fn entry(from: Point, into: Point, lane: &PendingArmSeg) -> PendingArmSeg {
    let mut way = ink(from, into, lane.seg.state.clone(), lane.seg.rows);
    way.seg.inactive_arm = lane.seg.inactive_arm.clone();
    way
}

fn connector(d: &SingleDot, rap: ResourceAccessPoint, way: PendingArmSeg) -> PendingStroke {
    PendingStroke::Arm(PendingArm {
        owner_key: d.owner_key,
        is_member: d.is_member,
        hash: d.hash,
        rap,
        branch: 0,
        arm: 0,
        own_y: None,
        split_row: way.seg.p1.1,
        stop_at: None,
        group_attrs: String::new(),
        segments: vec![way],
        decorative: true,
    })
}

pub(super) fn separate(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for exit in dots {
        if exit.dead || !exit.events.contains(&"exit_path_drop") {
            continue;
        }
        let Some(body) = bodies.iter().find(|b| b.function.body.index == exit.body) else {
            continue;
        };
        let end = point(exit);
        // The stub from the shared column to the exit's mark.
        let Some((arm, part)) = pending.iter().enumerate().find_map(|(i, p)| {
            let PendingStroke::Arm(a) = p else { return None };
            if a.hash != exit.hash {
                return None;
            }
            let [s] = a.segments.as_slice() else { return None };
            (!s.is_jump && s.seg.p2 == end && s.seg.p1.0 != end.0 && s.seg.p1.1 < end.1).then_some((i, s.seg.p1))
        }) else {
            continue;
        };
        let x = part.0;
        let Some(dot) = dots
            .iter()
            .filter(|d| d.hash == exit.hash && d.body == exit.body && d.x as f64 == x && (d.y as f64) < end.1)
            .max_by_key(|d| d.y)
        else {
            continue;
        };
        if dot.dead || !skipped(dot, exit, &body.model.exec_order) {
            continue;
        }
        let at = point(dot);
        let trunk = |p: &PendingStroke, from: Option<i64>, to: Option<i64>| {
            matches!(p, PendingStroke::Line(l) if l.hash == exit.hash && !l.is_jump && l.line.x1 == x && l.line.x2 == x
                && from.is_none_or(|y| l.line.y1 == y) && to.is_none_or(|y| l.line.y2 == y))
        };
        // The value arrives here, only the exit keeps it, and the other
        // paths go on in the state that the column has below the exit.
        let (Some(before), Some(held), Some(after)) = (
            pending.iter().position(|p| trunk(p, None, Some(dot.y))),
            pending.iter().position(|p| trunk(p, Some(dot.y), Some(exit.y))),
            pending.iter().position(|p| trunk(p, Some(exit.y), None)),
        ) else {
            continue;
        };
        let line = |i: usize| match &pending[i] {
            PendingStroke::Line(l) => l,
            PendingStroke::Arm(_) => unreachable!(),
        };
        let owned = |s: &State| matches!(s, State::FullPrivilege { s: LineState::Full });
        if !owned(&line(before).state)
            || !owned(&line(held).state)
            || !matches!(line(after).state, State::FullPrivilege { s: LineState::Uninit })
            || line(before).line.y1 as f64 > at.1 - RISE
        {
            continue;
        }
        let (fork, turn) = ((x, at.1 - RISE), (end.0, at.1));
        let own = [(x, part.1), (x, at.1), (x, end.1)];
        if dots.iter().filter(|d| !std::ptr::eq(*d, exit) && !std::ptr::eq(*d, dot)).any(|d| {
            distance(fork, turn, point(d)) < 9. || distance(turn, end, point(d)) < 14.
        }) || geometry.iter().any(|&(a, b)| {
            !(own.contains(&a) || own.contains(&b))
                && a.0.min(b.0) < end.0 + 7.
                && a.0.max(b.0) > end.0 - 7.
                && a.1.min(b.1) < end.1
                && a.1.max(b.1) > fork.1
        }) {
            continue;
        }
        let skip = ink(at, (x, end.1), line(after).state.clone(), line(held).display_rows);
        let rap = line(held).rap.clone();
        let old = (at, (x, end.1));
        for edge in geometry.iter_mut() {
            if *edge == old {
                *edge = (turn, end);
            } else if *edge == (part, end) {
                *edge = (fork, turn);
            }
        }
        geometry.push(old);
        if let PendingStroke::Arm(a) = &mut pending[arm] {
            a.segments[0].seg.p1 = fork;
            a.segments[0].seg.p2 = turn;
            a.split_row = fork.1;
        }
        if let PendingStroke::Line(l) = &mut pending[held] {
            l.line.x1 = end.0;
            l.line.x2 = end.0;
        }
        pending.push(connector(exit, rap, skip));
    }
}

/// `n > 1 && { r = &s; n > 5 }` ends r's old borrow and stores the new one
/// before either arm is entered. Only `n > 1` leads there, and `n > 5` can
/// still fail. So the arm that skips the body leaves above the dot of the
/// old borrow's end, and the new value has its own way into that arm.
pub(super) fn forks(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for d in dots {
        if d.dead || !d.events.contains(&"branch") || d.identity.effects.is_empty() {
            continue;
        }
        let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            continue;
        };
        // Every effect of the dot is on the one edge into the later part.
        let edges: BTreeSet<_> = d
            .identity
            .effects
            .iter()
            .map(|e| e.occurrence.successor.filter(|_| e.role == Fx::BorrowEnd))
            .collect();
        let [Some(edge)] = edges.into_iter().collect::<Vec<_>>()[..] else {
            continue;
        };
        let at = point(d);
        // The arm that enters the body starts with the later part's dot.
        let Some((branch, stored, rap)) = pending.iter().find_map(|p| {
            let PendingStroke::Arm(a) = p else { return None };
            if a.hash != d.hash || a.arm != 0 || a.decorative || body.match_branches.contains(&BranchId(a.branch as u32)) {
                return None;
            }
            let i = a.segments.iter().position(|s| !s.is_jump && s.seg.p1 == at && s.seg.p2.0 != at.0)?;
            let t = dots.iter().find(|t| t.hash == d.hash && t.body == d.body && !t.dead && point(t) == a.segments[i].seg.p2)?;
            let later = &t.identity.effects;
            (!later.is_empty()
                && later.iter().any(|e| matches!(e.role, Fx::Borrow | Fx::Init))
                && later.iter().all(|e| {
                    e.occurrence.at.block == edge.block && body.condition_parts.contains_key(&e.occurrence.at)
                }))
            .then(|| (a.branch, t, a.rap.clone()))
        }) else {
            continue;
        };
        let Some((arm, i)) = pending.iter().enumerate().find_map(|(n, p)| {
            let PendingStroke::Arm(a) = p else { return None };
            if a.hash != d.hash || a.branch != branch || a.arm != 1 || a.decorative {
                return None;
            }
            let i = a.segments.iter().position(|s| s.seg.p1 == at && s.seg.p2.0 != at.0)?;
            let lane = &a.segments.get(i + 1)?.seg;
            (lane.p1 == a.segments[i].seg.p2 && lane.p2.0 == lane.p1.0 && lane.p2.1 - lane.p1.1 >= 24.).then_some((n, i))
        }) else {
            continue;
        };
        let PendingStroke::Arm(a) = &mut pending[arm] else { unreachable!() };
        let (old, turn, foot) = (a.segments[i].seg.p2, (a.segments[i].seg.p2.0, at.1), a.segments[i + 1].seg.p2);
        let fork = (at.0, at.1 - RISE);
        let (from, into) = (point(stored), (old.0, old.1 + RISE));
        let clear = |a: Point, b: Point| {
            dots.iter().all(|t| [at, from].contains(&point(t)) || distance(a, b, point(t)) >= 9.)
        };
        if !geometry.iter().any(|&(p, q)| p.0 == at.0 && q == at && p.1 < fork.1)
            || !clear(fork, turn)
            || !clear(from, into)
        {
            continue;
        }
        a.segments[i].seg.p1 = fork;
        a.segments[i].seg.p2 = turn;
        a.segments[i + 1].seg.p1 = turn;
        for edge in geometry.iter_mut() {
            if *edge == (at, old) {
                *edge = (fork, turn);
            } else if *edge == (old, foot) {
                *edge = (turn, foot);
            }
        }
        let way = entry(from, into, &a.segments[i + 1]);
        // The later test of the condition can have drawn this way over.
        let drawn = pending.iter().any(|p| {
            matches!(p, PendingStroke::Arm(w) if w.decorative && w.hash == d.hash
                && w.segments.first().is_some_and(|s| s.seg.p1.0 == from.0 && (from.1..=into.1).contains(&s.seg.p1.1))
                && w.segments.last().is_some_and(|s| s.seg.p2.0 == into.0 && s.seg.p2.1 >= from.1))
        });
        if !drawn {
            geometry.push((from, into));
            pending.push(connector(d, rap, way));
        }
    }
}

/// Where an effect has happened: past the edge that it needs, if any. Exits
/// share their cleanup blocks, so an exit's drop counts as the exit.
fn after(o: &crate::facts::schema::Occurrence) -> ExecPos {
    match o.successor {
        Some(to) => SegmentPoint::Edge { from: o.at, to }.into(),
        None => o.exit.unwrap_or(o.at).into(),
    }
}

fn cross(a: (Point, Point), b: (Point, Point)) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0. && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0.
}

/// A loan can end on two edges: `"hi" | "ab"` ends one where "hi" matches
/// and another after the test of "ab". A `?` ends it on the exit, or on the
/// way on. When the first mark of an arm is the one end and the fork's dot
/// the other, no path runs both. That arm leaves above the fork's dot. If
/// the fork's effect can lead into the arm as well, it enters below the mark.
pub(super) fn arms(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for d in dots {
        if d.dead || !d.events.contains(&"branch") || d.identity.effects.is_empty() {
            continue;
        }
        let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            continue;
        };
        let order = &body.model.exec_order;
        let past: Vec<ExecPos> = d.identity.effects.iter().map(|e| after(&e.occurrence)).collect();
        let at = point(d);
        let fork = (at.0, at.1 - RISE);
        if !geometry.iter().any(|&(p, q)| p.0 == at.0 && q == at && p.1 <= fork.1) {
            continue;
        }
        for n in 0..pending.len() {
            let PendingStroke::Arm(a) = &pending[n] else { continue };
            if a.hash != d.hash {
                continue;
            }
            let Some(i) = a.segments.iter().position(|s| !s.is_jump && s.seg.p1 == at && s.seg.p2.0 != at.0) else {
                continue;
            };
            let first = a.segments[i].seg.p2;
            let Some(mark) = dots.iter().find(|t| t.hash == d.hash && t.body == d.body && !t.dead && point(t) == first)
            else {
                continue;
            };
            let ends = &mark.identity.effects;
            // Both marks can state one event of the arm: nothing is skipped.
            if ends.is_empty()
                || ends.iter().any(|e| d.identity.effects.contains(e))
                || ends.iter().any(|e| {
                    let end = e.occurrence.exit.unwrap_or(e.occurrence.at);
                    past.iter().any(|&p| order.can_reach(p, end))
                })
            {
                continue;
            }
            // Whether the fork's effect can still lead into this arm.
            let mut enters = None;
            if !a.decorative {
                let mut entries = body
                    .arm_entries
                    .iter()
                    .filter(|(b, arm, _)| b.0 as usize == a.branch && *arm == a.arm)
                    .map(|&(_, _, block)| Location { block, statement_index: 0 })
                    .peekable();
                if entries.peek().is_none() {
                    continue;
                }
                if entries.any(|e| past.iter().any(|&p| order.can_reach(p, e))) {
                    let Some(lane) = a.segments.get(i + 1).filter(|s| {
                        s.seg.p1 == first && s.seg.p2.0 == first.0 && s.seg.p2.1 >= first.1 + RISE
                    }) else {
                        continue;
                    };
                    let into = (first.0, first.1 + RISE);
                    enters = Some((into, entry(at, into, lane), a.rap.clone()));
                }
            }
            let free = |p: Point, q: Point, ends: [Point; 1]| {
                dots.iter().all(|t| ends.contains(&point(t)) || distance(p, q, point(t)) >= 9.)
                    && !geometry.iter().any(|&edge| cross((p, q), edge))
            };
            if !free(fork, first, [first]) || enters.as_ref().is_some_and(|(into, ..)| !free(at, *into, [at])) {
                continue;
            }
            for edge in geometry.iter_mut() {
                if *edge == (at, first) {
                    *edge = (fork, first);
                }
            }
            if let PendingStroke::Arm(a) = &mut pending[n] {
                a.segments[i].seg.p1 = fork;
            }
            if let Some((into, way, rap)) = enters {
                geometry.push((at, into));
                pending.push(connector(d, rap, way));
            }
        }
    }
}

/// An arm turns to its join one half row above it. The end mark of an exit
/// beside the arm can lie under that slope. Turn on the join's own row.
pub(super) fn corners(dots: &[SingleDot], pending: &mut [PendingStroke], geometry: &mut [(Point, Point)]) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for p in pending {
        let PendingStroke::Arm(a) = p else { continue };
        if a.decorative {
            continue;
        }
        for i in 1..a.segments.len() {
            let (lane, way) = (&a.segments[i - 1].seg, &a.segments[i].seg);
            let (top, corner, join) = (lane.p1, way.p1, way.p2);
            if lane.p2 != corner || top.0 != corner.0 || top.1 >= corner.1 || join.0 == corner.0 || join.1 <= corner.1 {
                continue;
            }
            let turn = (corner.0, join.1);
            let clips = dots.iter().any(|t| {
                t.hash == a.hash
                    && !t.dead
                    && point(t) != join
                    && point(t).0 != corner.0
                    && t.identity.effects.iter().any(|e| e.occurrence.exit.is_some())
                    && distance(corner, join, point(t)) < 7.
            });
            let clear = dots.iter().all(|t| {
                let p = point(t);
                p == join || distance(turn, join, p) >= 9. && distance(corner, turn, p) >= 9.
            });
            if !clips || !clear {
                continue;
            }
            for edge in geometry.iter_mut() {
                if *edge == (top, corner) {
                    *edge = (top, turn);
                } else if *edge == (corner, join) {
                    *edge = (turn, join);
                }
            }
            a.segments[i - 1].seg.p2 = turn;
            a.segments[i].seg.p1 = turn;
        }
    }
}
