//! An exit taken before a move. A test and the move it guards can share
//! one source row, and so one dot. When the return is written on a later
//! row, its stub would leave the column below a move that its path never
//! makes. Leave above the dot instead, and carry the value to the exit on
//! the exit's own lane.
use super::break_routes::ink;
use super::*;
use crate::facts::draw_model::exec::ExecOrder;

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
        pending.push(PendingStroke::Arm(PendingArm {
            owner_key: exit.owner_key,
            is_member: exit.is_member,
            hash: exit.hash,
            rap,
            branch: 0,
            arm: 0,
            own_y: None,
            split_row: at.1,
            stop_at: None,
            group_attrs: String::new(),
            segments: vec![skip],
            decorative: true,
        }));
    }
}
