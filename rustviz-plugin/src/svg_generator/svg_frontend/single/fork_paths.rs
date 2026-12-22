//! Keep a decision's alternatives separate when their place occupies
//! one column. A scrutinee drop and a payload move need not both run.
use super::break_routes::ink;
use super::*;
use crate::facts::draw_model::{EffectId, EffectSlot};
use crate::facts::draw_model::{branch_key, LaneSpan};

pub(super) fn payload(
    cc: &ColCtx<'_>,
    at: &BTreeMap<(Leg, usize), DotEntry>,
    lane: &Leg,
    span: &LaneSpan,
    state: &Permission,
) -> bool {
    if !crate::text_oracle::v2::enabled()
        || !cc.rap.is_temporary()
        || !state.partial
        || state.init != crate::facts::table::Init::Partly
    {
        return false;
    }
    // In straight-line code a later cleanup can belong to an alternative
    // which never took the value. Only carry a partial move to a cleanup
    // reached by each of the moves at this cut (including or-patterns).
    let straight = lane.is_empty()
        && !at
            .iter()
            .any(|((l, r), d)| l == lane && *r <= span.to && d.events.contains(&"break_jump"));
    let order = &cc.body.model.exec_order;
    at.iter().any(|((l, r), d)| {
        l == lane
            && *r <= span.from
            && d.identity.effects.iter().any(|e| e.role == Fx::Move)
            && (!straight
                || d.identity
                    .effects
                    .iter()
                    .filter(|e| e.role == Fx::Move)
                    .all(|e| {
                        at.iter().any(|((other, q), end)| {
                            other == lane
                                && *q >= span.to
                                && end.identity.effects.iter().any(|f| {
                                    f.role == Fx::TempDrop
                                        && order.acyclic_reaches(e.occurrence.at, f.occurrence.at)
                                })
                        })
                    }))
            && at.iter().all(|((other, q), event)| {
                other != lane
                    || q <= r
                    || *q > span.from
                    || !event.identity.effects.iter().any(|f| f.role == Fx::Init)
            })
    })
}

// A later guard can fail after a let-chain has committed a move.
// Its fallback can still be reached by skipping the pattern itself.
fn chain(cc: &ColCtx<'_>, rs: &mut RenderState<'_>, cs: &mut ColState<'_>, a: &SiteLayout) {
    if cc.rap.is_temporary() || cc.rap.is_ref() {
        return;
    }
    for ((leg, r), d) in &cs.at {
        let [(key, 0)] = leg.0.as_slice() else {
            continue;
        };
        if d.events != ["move"]
            || !d
                .identity
                .effects
                .iter()
                .any(|t| t.role == Fx::Move && cc.body.chain_parts.contains_key(&t.occurrence.at))
        {
            continue;
        }
        let Some(&cut) = a.dots.get(&(leg.clone(), *r)) else {
            continue;
        };
        let other = arm_lane(&Leg::default(), key, 1);
        let Some(path) = cc.place.plan.lanes.get(&other) else {
            continue;
        };
        if !path
            .spans
            .iter()
            .any(|s| !s.jump && s.from > *r && s.state.partial)
        {
            continue;
        }
        let Some(pieces) = cs.arm_segments.get_mut(&other) else {
            continue;
        };
        let y = cut as f64;
        let Some(s) = pieces.iter_mut().map(|v| &mut v.seg).find(|s| {
            !s.paint_only
                && s.p1.0 == s.p2.0
                && s.p1.1 < y
                && y < s.p2.1
                && matches!(s.state, State::FullPrivilege { s: LineState::Full })
        }) else {
            continue;
        };
        let end = s.p2;
        let middle = (end.0, y);
        let Some(line) = rs.strokes.iter_mut().rfind(|p| **p == (s.p1, end)) else {
            continue;
        };
        line.1 = middle;
        rs.strokes.push((middle, end));
        s.p2 = middle;
        let rows = s.rows;
        pieces.push(ink(
            middle,
            end,
            State::FullPrivilege {
                s: LineState::Uninit,
            },
            rows,
        ));
    }
}

pub(super) fn split(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    a: &SiteLayout,
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    chain(cc, rs, cs, a);
    if !cc.rap.is_temporary() || cs.trunk_lines.len() > 2 || !cs.arm_segments.is_empty() {
        return;
    }
    let order = &cc.body.model.exec_order;
    let trunk = Leg::default();
    let events = |role| {
        cs.at
            .iter()
            .filter(|((l, _), _)| l == &trunk)
            .flat_map(move |((_, r), d)| {
                d.identity
                    .effects
                    .iter()
                    .filter(move |t| t.role == role)
                    .map(move |t| (*r, t.occurrence.at))
            })
            .collect::<BTreeSet<_>>()
    };
    let unique = |role| {
        let group = events(role);
        (group.len() == 1).then(|| *group.first().unwrap())
    };
    let (Some((start, init)), Some((cut, taken)), Some((end, drop))) =
        (unique(Fx::Init), unique(Fx::Move), unique(Fx::TempDrop))
    else {
        return;
    };
    if start > cut
        || cut >= end
        || !order.acyclic_reaches(init, taken)
        || !order.acyclic_reaches(init, drop)
        || order.acyclic_reaches(taken, drop)
        || order.acyclic_reaches(drop, taken)
    {
        return;
    }
    let Some(last) = cs.trunk_lines.last_mut() else {
        return;
    };
    if last.2 != (cut, end)
        || last.1.x1 != last.1.x2
        || last.5 .0.is_none()
        || last.5 .1.is_none()
        || !matches!(last.0, State::FullPrivilege { s: LineState::Full })
    {
        return;
    }
    let Some(&top) = a.dots.get(&(trunk, start)) else {
        return;
    };
    let x = last.1.x1;
    let y = if start == cut { top - 16 } else { top };
    let bottom = last.1.y2;
    let r = x + 20.;
    if bottom - y < 40 || r + 6. > rs.width as f64 {
        return;
    }
    let fork = (x, y as f64);
    let high = (r, (y + SLANT) as f64);
    let low = (r, (bottom - SLANT) as f64);
    let base = (x, bottom as f64);
    let Some(seg) = rs
        .strokes
        .iter_mut()
        .rfind(|p| **p == ((x, last.1.y1 as f64), base))
    else {
        return;
    };
    *seg = (high, low);
    rs.strokes.extend([(fork, high), (low, base)]);
    let make = |u, v| ink(u, v, last.0.clone(), last.3);
    let mut entry = make(fork, high);
    entry.sites.1 = last.5 .0;
    let mut exit = make(low, base);
    exit.sites.0 = last.5 .1;
    let mut segments = vec![entry, exit];
    if start == cut {
        let target = (x, top as f64);
        rs.strokes.push((fork, target));
        segments.push(make(fork, target));
    }
    let (owner_key, is_member) = arm_panel_key(cc.data);
    rs.pending_strokes.push(PendingStroke::Arm(PendingArm {
        owner_key,
        is_member,
        hash: cc.hash,
        rap: cc.rap.clone(),
        branch: 0,
        arm: 0,
        own_y: None,
        split_row: fork.1,
        stop_at: None,
        group_attrs: String::new(),
        segments,
        decorative: true,
    }));
    last.1.x1 = r;
    last.1.x2 = r;
    last.1.y1 = y + SLANT;
    last.1.y2 = bottom - SLANT;
}

pub(super) fn cleanup(cc: &ColCtx<'_>, rs: &mut RenderState<'_>) {
    if !crate::text_oracle::v2::enabled() || !cc.rap.is_temporary() {
        return;
    }
    for e in &cc.body.model.exit_points {
        let [outer, inner] = e.route.as_slice() else {
            continue;
        };
        let Some((_, y)) = rs.y_of(e.row) else {
            continue;
        };
        let mut candidates = rs.pending_dots.iter_mut().filter(|d| {
            d.hash == cc.hash
                && d.y == y
                && d.events == ["exit_path_drop"]
                && d.identity.effects.iter().any(|t| t.role == Fx::TempDrop)
        });
        let (Some(early), None) = (candidates.next(), candidates.next()) else {
            continue;
        };
        let x = early.x as f64;
        let Some(p) = cc.plan.get(&branch_key(inner.branch)) else {
            continue;
        };
        let Some(at) = p.fork else { continue };
        let Some(&SvgRow(fork)) = rs.display.get(&ModelRow(at)) else {
            continue;
        };
        let top = get_y_axis_pos(fork);
        if top >= y {
            continue;
        }
        let Some(arm) = rs.pending_strokes.iter_mut().find_map(|s| match s {
            PendingStroke::Arm(a)
                if a.hash == cc.hash
                    && a.branch == branch_key(outer.branch).0 as usize
                    && a.arm == outer.index =>
            {
                Some(a)
            }
            _ => None,
        }) else {
            continue;
        };
        let Some(line) = arm.segments.iter().find(|s| {
            s.seg.p1 == (x, top as f64)
                && s.seg.p2 == (x, y as f64)
                && matches!(s.seg.state, State::FullPrivilege { s: LineState::Full })
        }) else {
            continue;
        };
        if !arm
            .segments
            .iter()
            .any(|s| s.seg.p1 == line.seg.p2 && s.seg.p2.0 == x && s.sites == line.sites)
        {
            continue;
        }
        let turn = (x + 18., y as f64);
        let old = (x, top as f64);
        let piece = ink(old, turn, line.seg.state.clone(), line.seg.rows);
        early.x = turn.0 as i64;
        early.exit_spur = true;
        rs.strokes.push((old, turn));
        arm.segments.push(piece);
    }
}

// A mark for an exit cannot terminate a lane that the other path
// continues to use. Reuse the existing dot and the incoming stroke's
// brush. The connector is decoration, never an extra hover or fact.
type Point = (f64, f64);

struct ExitPath {
    from: Point,
    toward: Point,
    state: State,
    rows: (usize, usize),
    rap: ResourceAccessPoint,
}

fn path_at(d: &SingleDot, strokes: &[PendingStroke], shared: bool) -> Option<ExitPath> {
    let x = d.x as f64;
    let y = d.y as f64;
    let mut arrival = None;
    let mut continuation = None;
    let mut outgoing = None;
    let mut visit =
        |a: Point, b: Point, state: &State, rows: (usize, usize), rap: &ResourceAccessPoint| {
            if a.1 >= b.1 || a.1 > y || b.1 < y {
                return;
            }
            let slope = (b.0 - a.0) / (b.1 - a.1);
            if (a.0 + (y - a.1) * slope - x).abs() > 0.01 {
                return;
            }
            // Include a dot part way along a continuous line, a short
            // vertical before a join and an arm that turns at the exit.
            if b.1 > y {
                continuation = Some(b);
                if shared {
                    outgoing = Some(((x, y), state.clone(), rows, rap.clone()));
                }
            }
            if a.1 < y {
                let start = a.1.max(y - 24.);
                arrival = Some((
                    (x + (start - y) * slope, start),
                    state.clone(),
                    rows,
                    rap.clone(),
                ));
            }
        };
    for stroke in strokes {
        match stroke {
            PendingStroke::Line(l)
                if l.hash == d.hash
                    && (!l.is_jump || (l.line.y1 as f64 == y && l.line.x1 == x)) =>
            {
                visit(
                    (l.line.x1, l.line.y1 as f64),
                    (l.line.x2, l.line.y2 as f64),
                    &l.state,
                    l.display_rows,
                    &l.rap,
                );
            }
            PendingStroke::Arm(a) if a.hash == d.hash && !a.decorative => {
                for p in &a.segments {
                    let s = &p.seg;
                    if (!p.is_jump || s.p1 == (x, y)) && s.inactive_arm.is_none() {
                        visit(s.p1, s.p2, &s.state, s.rows, &a.rap);
                    }
                }
            }
            _ => {}
        }
    }
    let (from, state, rows, rap) = arrival.or(outgoing)?;
    Some(ExitPath {
        from,
        toward: continuation?,
        state,
        rows,
        rap,
    })
}

// `if c { break b.name; }` moves the value on the way out, and b.name's
// line goes on where c is false. A last exit's drop can lie on a line that
// goes on to the scope end in the same way. No arm may end at the mark.
fn leaves_line(d: &SingleDot, strokes: &[PendingStroke], geometry: &[(Point, Point)]) -> bool {
    let (x, y) = (d.x as f64, d.y as f64);
    let exits = |e: &&str| {
        matches!(*e, "exit_path_move" | "exit_path_drop" | "exit_path_scope_end" | "hold_end" | "branch_join" | "exits_only")
    };
    (d.events.contains(&"exit_path_move") || d.events.contains(&"exits_only") && d.events.contains(&"exit_path_drop"))
        && d.events.iter().all(|e| exits(&e))
        && !geometry.iter().any(|&(a, b)| a.0 != b.0 && (a == (x, y) || b == (x, y)))
        && strokes.iter().any(|s| {
            let on = |a: Point, b: Point, state: &State| {
                a.0 == x && b.0 == x && a.1 <= y && b.1 > y && !crate::svg_generator::svg_frontend::layout::state_is_dashed(state)
            };
            match s {
                PendingStroke::Line(l) => {
                    l.hash == d.hash
                        && !l.is_jump
                        && on((l.line.x1, l.line.y1 as f64), (l.line.x2, l.line.y2 as f64), &l.state)
                }
                PendingStroke::Arm(a) => {
                    a.hash == d.hash
                        && !a.decorative
                        && a.segments.iter().any(|p| {
                            !p.is_jump && p.seg.inactive_arm.is_none() && on(p.seg.p1, p.seg.p2, &p.seg.state)
                        })
                }
            }
        })
}

// `break b.name` moves the field, and the rest of b drops on the same way
// out.
fn drops_rest(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    let effects = &d.identity.effects;
    effects.iter().filter(|e| e.role == Fx::Move).any(|m| {
        effects.iter().filter(|e| matches!(e.role, Fx::Drop | Fx::TempDrop)).any(|end| {
            body.model.exec_order.can_reach(m.occurrence.at, end.occurrence.exit.unwrap_or(end.occurrence.at))
        })
    })
}

// `if c { break 'out Some(if d { x } else { y }); }` moves x on the way out,
// and x's line goes on where c is false. The `break`'s own route already
// leaves the line at the mark: the mark belongs on that route.
fn on_break_route(d: &mut SingleDot, pending: &mut Vec<PendingStroke>, geometry: &mut Vec<(Point, Point)>, arrows: &mut ModelArrows) -> bool {
    let at = (d.x as f64, d.y as f64);
    let moved = d.identity.effects.iter().any(|e| e.role == Fx::Move) && d.identity.effects.iter().all(|e| e.role == Fx::Move);
    if !moved || !d.events.contains(&"break_jump")
        || !d.events.iter().all(|e| matches!(*e, "break_jump" | "move" | "exit_path_move" | "branch_join"))
    {
        return false;
    }
    let hash = d.hash;
    let pieces = |s: &PendingStroke| -> Vec<(Point, Point, bool, State)> {
        match s {
            PendingStroke::Line(l) if l.hash == hash => vec![((l.line.x1, l.line.y1 as f64), (l.line.x2, l.line.y2 as f64), l.is_jump, l.state.clone())],
            PendingStroke::Arm(a) if a.hash == hash && !a.decorative => a.segments.iter().filter(|p| p.seg.inactive_arm.is_none())
                .map(|p| (p.seg.p1, p.seg.p2, p.is_jump, p.seg.state.clone())).collect(),
            _ => Vec::new(),
        }
    };
    let all: Vec<_> = pending.iter().flat_map(&pieces).collect();
    let goes_on = all.iter().any(|(a, b, jump, state)| !jump && a.0 == at.0 && b.0 == at.0 && a.1 <= at.1 && b.1 > at.1
        && !crate::svg_generator::svg_frontend::layout::state_is_dashed(state));
    let mut bends = all.iter().filter(|(a, _, jump, _)| *jump && *a == at).map(|(_, b, ..)| *b);
    let (Some(bend), None) = (bends.next(), bends.next()) else { return false };
    if !goes_on || bend.0 == at.0 || !all.iter().any(|(a, b, jump, _)| *jump && *a == bend && b.0 == bend.0) {
        return false;
    }
    let Some(path) = path_at(d, pending, false) else { return false };
    let to = (bend.0, at.1);
    let from = (at.0, path.from.1.max(at.1 - 10.));
    let first = |a: Point, b: Point, jump: bool| jump && a == at && b == bend;
    pending.retain(|s| !matches!(s, PendingStroke::Line(l) if l.hash == hash
        && first((l.line.x1, l.line.y1 as f64), (l.line.x2, l.line.y2 as f64), l.is_jump)));
    for s in pending.iter_mut() {
        match s {
            PendingStroke::Line(l) if l.hash == hash && l.is_jump && (l.line.x1, l.line.y1 as f64) == bend => l.line.y1 = d.y,
            PendingStroke::Arm(a) if a.hash == hash && !a.decorative => {
                a.segments.retain(|p| !first(p.seg.p1, p.seg.p2, p.is_jump));
                for p in a.segments.iter_mut().filter(|p| p.is_jump && p.seg.p1 == bend) { p.seg.p1 = to; }
            }
            _ => {}
        }
    }
    geometry.retain(|g| *g != (at, bend));
    for g in geometry.iter_mut().filter(|g| g.0 == bend) { g.0 = to; }
    geometry.push((from, to));
    pending.push(PendingStroke::Arm(PendingArm {
        owner_key: d.owner_key,
        is_member: d.is_member,
        hash,
        rap: path.rap,
        branch: 0,
        arm: 0,
        own_y: None,
        split_row: from.1,
        stop_at: None,
        group_attrs: String::new(),
        segments: vec![ink(from, to, path.state, path.rows)],
        decorative: true,
    }));
    let sent: Vec<_> = arrows.ends.iter()
        .filter(|&(k, end)| k.1 == hash && *end == d.x && arrows.end_ys.get(k).copied().unwrap_or_else(|| arrow_row(arrows, k.0)) == d.y)
        .map(|(k, _)| *k).collect();
    for k in sent { arrows.ends.insert(k, to.0 as i64); }
    d.x = to.0 as i64;
    d.exit_spur = true;
    true
}

pub(super) fn separate(
    dots: &mut [SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    width: i32,
    arrows: &mut ModelArrows,
    bodies: &[SingleBody],
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for i in 0..dots.len() {
        if !dots[i].dead && !dots[i].exit_spur && on_break_route(&mut dots[i], pending, geometry, arrows) { continue; }
        let d = &dots[i];
        let leaves = leaves_line(d, pending, geometry);
        let quiet = !leaves && quiet_exit(d, bodies);
        if d.dead || d.exit_spur || !leaves && !quiet && !released_exit(d, bodies) && (!d.events.contains(&"exit_path_drop")
            || !d.events.iter().all(|s|matches!(*s,"exit_path_drop"|"exit_path_scope_end"|"exit_path_move"))
            || d.identity.effects.is_empty()
            || !d.identity.effects.iter().all(|id|matches!(id.role,Fx::Drop|Fx::TempDrop|Fx::ScopeEnd|Fx::StorageDead) || (id.role==Fx::Move && d.events.contains(&"exit_path_move") && matches!(&id.slot,crate::facts::draw_model::EffectSlot::Place(p) if !p.projection.is_empty())))) {
            continue;
        }
        let Some(mut path) = path_at(d, pending, false) else {
            continue;
        };
        let (x, y) = (d.x as f64, d.y as f64);
        // The paths part on the exit's own row, not at the dot above it: the
        // spur leaves the line just before, as an arm's does.
        if quiet && y - path.from.1 > 10. {
            let t = 10. / (y - path.from.1);
            path.from = (x + (path.from.0 - x) * t, y - 10.);
        }
        // The value's own arrow leaves from the mark, on the mark's side.
        let sent: Vec<_> = arrows
            .ends
            .iter()
            .filter(|&(k, end)| {
                k.1 == d.hash && *end == d.x && arrows.end_ys.get(k).copied().unwrap_or_else(|| arrow_row(arrows, k.0)) == d.y
            })
            .map(|(k, _)| *k)
            .collect();
        let left = sent.iter().any(|k| arrows.ends.range((k.0, 0)..=(k.0, u64::MAX)).any(|(_, end)| *end < d.x));
        // A reference has a rail of its own to the right of its line.
        // A call that takes a copy on this exit has its symbol at the left
        // of the dot. Keep it there if nothing is in the way.
        let call = quiet
            && arrows.events.iter().any(|(line, event)| {
                *line == d.row
                    && arrows.ends.get(&(event.id(), d.hash)) == Some(&d.x)
                    && matches!(event.endpoints().1, ResourceTy::Value(to) if to.is_fn())
            })
            && {
                let (left, right) = (x - 66., x - 11.);
                left >= 7.
                    && dots.iter().all(|p| {
                        let (px, py) = (p.x as f64, p.y as f64);
                        px < left - 7. || px >= x || (py - y).abs() >= 14.
                    })
                    && geometry.iter().all(|&(a, b)| {
                        a.0.min(b.0) > right || a.0.max(b.0) < left
                            || a.1.min(b.1) > y + 9. || a.1.max(b.1) < y - 13.
                    })
            };
        let side = if call || path.toward.0 > x || leaves && (left || path.rap.is_ref()) { -18. } else { 18. };
        let free = |u: f64| {
            u >= 7.
                && u + 7. <= width as f64
                && dots
                    .iter()
                    .all(|p| (p.x as f64 - u).abs() >= 14. || (p.y as f64 - y).abs() >= 14.)
                && geometry.iter().all(|&(a, b)| {
                    a.0.min(b.0) > u + 7.
                        || a.0.max(b.0) < u - 7.
                        || a.1.min(b.1) > y + 7.
                        || a.1.max(b.1) < y - 7.
                        || ((a.0 - x).abs() < 0.01 && a.1 == y
                            || (b.0 - x).abs() < 0.01 && b.1 == y)
                            && (path.toward.0 - x) * (u - x) <= 0.
                })
        };
        let Some(u) = [x + side, x - side].into_iter().find(|&u| free(u)) else {
            continue;
        };
        let to = (u, y);
        let (d_row, d_hash) = (d.row, d.hash);
        // A drop that no path runs after the move has an end of its own,
        // across the line. One notched mark states a move and the drop of
        // the rest behind it.
        let mut dropped = None;
        if leaves
            && d.events.contains(&"exit_path_move")
            && d.events.contains(&"exit_path_drop")
            && !drops_rest(d, bodies)
        {
            let p = (x - (u - x), y);
            if p.0 < 7.
                || p.0 + 7. > width as f64
                || dots.iter().any(|t| (t.x as f64 - p.0).hypot(t.y as f64 - p.1) < 14.)
                || !geometry.iter().all(|&(a, b)| clear(a, b, p, 9.))
            {
                continue;
            }
            dropped = Some((path.from, p));
        }
        geometry.push((path.from, to));
        geometry.extend(dropped);
        pending.push(PendingStroke::Arm(PendingArm {
            owner_key: d.owner_key,
            is_member: d.is_member,
            hash: d.hash,
            rap: path.rap,
            branch: 0,
            arm: 0,
            own_y: None,
            split_row: path.from.1,
            stop_at: None,
            group_attrs: String::new(),
            segments: std::iter::once((path.from, to))
                .chain(dropped)
                .map(|(a, b)| ink(a, b, path.state.clone(), path.rows))
                .collect(),
            decorative: true,
        }));
        if leaves {
            dots[i].exit_junction = dropped.map(|(_, p)| (p.0 as i64, p.1 as i64));
            for k in sent {
                arrows.ends.insert(k, u as i64);
            }
        } else if quiet {
            // The arrow of a value copied out on this exit starts at its dot.
            let (row, hash, at) = (d_row, d_hash, x as i64);
            for (_, event) in arrows.events.iter().filter(|(line, _)| *line == row) {
                if let Some(end) = arrows.ends.get_mut(&(event.id(), hash)).filter(|end| **end == at) {
                    *end = u as i64;
                }
            }
        }
        dots[i].x = u as i64;
        dots[i].exit_spur = true;
    }
}

// A scope that ends only where the function, or this pass of a loop, is left
// early, with nothing to drop, doesn't end the line that goes on. (It can have no effect of its own:
// a field's end, a moved owner's.) A copy read by that very exit is on the
// same path; one read before the paths part is not.
fn quiet_exit(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    let copied = match d.events.as_slice() {
        ["exit_path_scope_end"] => false,
        ["duplicate", "exit_path_scope_end"] => true,
        _ => return false,
    };
    let Some(contract::MarkHandle::Dot { row, .. }) = &d.contract_mark else {
        return false;
    };
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    use crate::facts::draw_model::ExitKind;
    let mut exits: Vec<_> = body.model.exit_points.iter().filter(|e| e.row == *row).collect();
    if exits.is_empty() {
        // The row plan can place a departure below the line that writes it,
        // past a loop's arm. The end of the scope stays on that line.
        exits.extend(body.model.exit_points.iter().filter(|e| e.written.0 == *row));
    }
    !exits.is_empty()
        && exits.iter().all(|e| !matches!(e.kind, ExitKind::Diverge))
        && d.identity.effects.iter().all(|t| match t.role {
            Fx::Drop | Fx::ScopeEnd | Fx::StorageDead => true,
            Fx::Copy => copied && exits.iter().any(|e| {
                e.own.contains(&t.occurrence.at) || e.tail.contains(&t.occurrence.at)
            }),
            _ => false,
        })
}

// A borrowed value dropped on the way out: the borrow ends on that way too
// (`if let Some(s) = &a && b? { .. }`). Nothing the mark states is on the
// line that goes on.
fn released_exit(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    if !d.events.contains(&"exit_path_drop")
        || !d.events.iter().all(|e| matches!(*e, "exit_path_drop" | "exit_path_scope_end" | "conditional_release"))
    {
        return false;
    }
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    let ends: Vec<_> = d.identity.effects.iter().filter(|e| matches!(e.role, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
        .map(|e| e.occurrence.at).collect();
    !ends.is_empty()
        && d.identity.effects.iter().all(|e| match e.role {
            Fx::Drop | Fx::ScopeEnd | Fx::StorageDead => true,
            Fx::BorrowEnd | Fx::HoldEnd => e.occurrence.successor.is_some_and(|to| {
                ends.iter().all(|&end| body.model.exec_order.acyclic_reaches(to, end))
            }),
            _ => false,
        })
}

// The row of an arrow with no end of its own height.
fn arrow_row(arrows: &ModelArrows, id: usize) -> i64 {
    arrows
        .events
        .iter()
        .find(|(_, event)| event.id() == id)
        .map_or(i64::MIN, |(line, _)| get_y_axis_pos(*line))
}

// A dot for an acquisition, call or test shared by success and failure
// must stay on the live lane. The actual cleanup gets a separate end.
// Keep the pointer target, effects and registration at the shared point.
fn shared_exit(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    if d.dead
        || d.exit_spur
        || !d.events.contains(&"exit_path_drop")
        || d.events.contains(&"exits_only")
    {
        return false;
    }
    let effects = &d.identity.effects;
    let mut exits = effects
        .iter()
        .filter(|t| matches!(t.role, Fx::Drop | Fx::TempDrop) && t.occurrence.successor.is_none())
        .filter_map(|t| t.occurrence.exit)
        .peekable();
    if exits.peek().is_none() {
        return false;
    }
    if d.events.contains(&"owner_drop_at_reassign") {
        // Reassignment itself already destroys the old value. A later
        // exit on that same row may also clean up the replacement.
        let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            return false;
        };
        return exits.any(|end| {
            effects.iter().any(|v| {
                v.role == Fx::Init
                    && body
                        .model
                        .exec_order
                        .strictly_acyclic_reaches(v.occurrence.at, end)
            })
        });
    }
    d.events.iter().any(|e| {
        !matches!(
            *e,
            "exit_path_drop" | "exit_path_scope_end" | "exit_path_move"
        )
    }) || effects
        .iter()
        .any(|t| matches!(t.role, Fx::BorrowEnd | Fx::Move))
}

// A one-line let-else can move the value on success and drop it on
// failure. The dot's drop notch then marks the move as well. Both are the value's last event, on one dot, yet no path runs
// both. The failure leaves above the move, for its own end beside it.
fn moved_or_dropped(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    if d.dead
        || d.exit_spur
        || !d.events.contains(&"move")
        || !d.events.contains(&"owner_go_out_of_scope")
        || d.events.contains(&"acquire")
        || d.events.contains(&"exit_path_drop")
    {
        return false;
    }
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    let order = &body.model.exec_order;
    let of = |role| d.identity.effects.iter().filter(move |e| e.role == role);
    let moves: Vec<_> = of(Fx::Move).collect();
    let drops: Vec<_> = of(Fx::Drop).chain(of(Fx::TempDrop)).collect();
    // The failure can drop a parent of this column, and so other parts too.
    let same = |drop: &EffectId| match &drop.slot {
        EffectSlot::Place(whole) => moves
            .iter()
            .all(|m| matches!(&m.slot, EffectSlot::Place(part) if whole.contains(part))),
        _ => false,
    };
    // A part that the parent's drop destroys gets its notch from that drop.
    let part = |drop: &EffectId| {
        matches!(&drop.slot, EffectSlot::Place(p) if !p.projection.is_empty()) && moves.iter().any(|m| m.slot == drop.slot)
    };
    !moves.is_empty()
        && drops.iter().any(|end| same(end) && (d.drop || part(end)))
        && drops.iter().all(|end| {
            end.occurrence.exit.is_some_and(|exit| {
                moves.iter().all(|m| {
                    !order.can_reach(m.occurrence.at, exit) && !order.can_reach(exit, m.occurrence.at)
                })
            })
        })
}

// The stroke that ends at this dot, where none goes on. Its other path
// leaves before the dot.
fn arrival(d: &SingleDot, strokes: &[PendingStroke]) -> Option<ExitPath> {
    let at = (d.x as f64, d.y as f64);
    strokes.iter().find_map(|s| {
        let (state, rows, rap) = match s {
            PendingStroke::Line(l)
                if l.hash == d.hash
                    && !l.is_jump
                    && (l.line.x2, l.line.y2 as f64) == at
                    && l.line.x1 == at.0
                    && l.line.y1 as f64 <= at.1 - 16. =>
            {
                (&l.state, l.display_rows, &l.rap)
            }
            PendingStroke::Arm(a) if a.hash == d.hash && !a.decorative => {
                let p = a
                    .segments
                    .iter()
                    .find(|p| !p.is_jump && p.seg.p2 == at && p.seg.p1.0 == at.0 && p.seg.p1.1 <= at.1 - 16.)?;
                (&p.seg.state, p.seg.rows, &a.rap)
            }
            _ => return None,
        };
        matches!(state, State::FullPrivilege { s: LineState::Full }).then(|| ExitPath {
            from: (at.0, at.1 - 16.),
            toward: at,
            state: state.clone(),
            rows,
            rap: rap.clone(),
        })
    })
}

fn clear(a: Point, b: Point, p: Point, gap: f64) -> bool {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let len = x * x + y * y;
    let t = if len < 0.01 {
        0.
    } else {
        (((p.0 - a.0) * x + (p.1 - a.1) * y) / len).clamp(0., 1.)
    };
    (a.0 + x * t - p.0).hypot(a.1 + y * t - p.1) >= gap
}

pub(super) fn junctions(
    dots: &mut [SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    width: i32,
    bodies: &[SingleBody],
    arrows: &ModelArrows,
    vd: &VisualizationData,
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    for i in 0..dots.len() {
        let d = &dots[i];
        let on_row = staged(d, bodies);
        let either = moved_or_dropped(d, bodies);
        if !on_row && !either && !shared_exit(d, bodies) && !temporary_exits(d, dots, bodies) {
            continue;
        }
        let (x, y) = (d.x as f64, d.y as f64);
        if d.events.contains(&"break_jump") {
            if let Some(at) = pending.iter().find_map(|v| match v {
                PendingStroke::Line(l)
                    if l.hash == d.hash
                        && l.is_jump
                        && l.line.x1 == x
                        && l.line.y1 == d.y
                        && l.line.x2 != x =>
                {
                    Some((l.line.x2 as i64, l.line.y2))
                }
                _ => None,
            }) {
                dots[i].exit_junction = Some(at);
                dots[i].exit_spur = true;
            }
            continue;
        }
        let Some(path) = path_at(d, pending, true).filter(|_| !either).or_else(|| {
            if !on_row {
                return None;
            }
            let rap = &vd.timelines.get(&d.hash)?.resource_access_point;
            rap.is_temporary().then(|| ExitPath {
                from: (x, y),
                toward: (x, y),
                state: State::FullPrivilege { s: LineState::Full },
                rows: (d.row, d.row),
                rap: rap.clone(),
            })
        })
        .or_else(|| either.then(|| arrival(d, pending)).flatten()) else {
            continue;
        };
        let from = if either { path.from } else { (x, y) };
        // Respect the side from which a returning loan approaches.
        // A call supplying an assignment also needs the right side.
        let incoming = d
            .identity
            .effects
            .iter()
            .any(|e| matches!(e.role, Fx::Move | Fx::Copy));
        let call = d.events.contains(&"acquire") && !incoming;
        let returns_on_right = d.identity.effects.iter().any(|e| e.role == Fx::BorrowEnd)
            && arrows.events.iter().any(|(line, event)| {
                use crate::svg_generator::data::GivenArrow;
                if !matches!(
                    event,
                    GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. }
                ) {
                    return false;
                }
                let id = event.id();
                let key = (id, d.hash);
                arrows.ends.get(&key) == Some(&d.x)
                    && arrows.end_ys.get(&key).copied().unwrap_or_else(|| {
                        crate::svg_generator::svg_frontend::layout::get_y_axis_pos(*line)
                    }) == d.y
                    && arrows
                        .ends
                        .range((id, 0)..=(id, u64::MAX))
                        .any(|(_, u)| *u > d.x)
            });
        // The value itself can leave to the right.
        let moves_right = either
            && arrows.events.iter().any(|(_, event)| {
                let id = event.id();
                arrows.ends.get(&(id, d.hash)) == Some(&d.x)
                    && matches!(event, crate::svg_generator::data::GivenArrow::Move { from, .. }
                        if from.extract_rap().is_some_and(|r| *r.hash() == d.hash))
                    && arrows.end_ys.get(&(id, d.hash)).is_none_or(|y| *y == d.y)
                    && arrows.ends.range((id, 0)..=(id, u64::MAX)).any(|(_, u)| *u > d.x)
            });
        let dx = if call || returns_on_right || moves_right || path.toward.0 > x {
            -18.
        } else {
            18.
        };
        let Some(to) = [
            (x, y + 20.),
            (x + dx, y + 12.),
            (x - dx, y + 12.),
            (x + dx, y + 5.),
            (x - dx, y + 5.),
            (x + dx, y),
            (x - dx, y),
        ]
        .into_iter()
        .find(|&p| {
            p.0 >= 7.
                && p.0 + 7. <= width as f64
                && (!either || clear(from, p, (x, y), 9.))
                && dots.iter().all(|other| {
                    std::iter::once((other.x, other.y))
                        .chain(other.exit_junction)
                        .all(|(u, v)| (p.0 - u as f64).hypot(p.1 - v as f64) >= 14.)
                })
                && geometry
                    .iter()
                    .all(|&(a, b)| clear(a, b, p, if incoming { 9. } else { 11. }))
        }) else {
            continue;
        };
        geometry.push((from, to));
        pending.push(PendingStroke::Arm(PendingArm {
            owner_key: d.owner_key,
            is_member: d.is_member,
            hash: d.hash,
            rap: path.rap,
            branch: 0,
            arm: 0,
            own_y: None,
            split_row: y,
            stop_at: None,
            group_attrs: String::new(),
            segments: vec![ink(from, to, path.state, path.rows)],
            decorative: true,
        }));
        dots[i].exit_spur = true;
        dots[i].exit_junction = Some((to.0 as i64, to.1 as i64));
    }
}

// Two separate destructions of the same temporary may be drawn as a
// creation and its scope end. The creation point is common, the cleanup
// at that point belongs to the early alternative only.
fn temporary_exits(d: &SingleDot, dots: &[SingleDot], bodies: &[SingleBody]) -> bool {
    if d.dead
        || d.exit_spur
        || !d.events.contains(&"acquire")
        || !d.events.contains(&"temporary_drop")
    {
        return false;
    }
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    let order = &body.model.exec_order;
    d.identity
        .effects
        .iter()
        .filter(|e| e.role == Fx::TempDrop)
        .any(|drop| {
            d.identity
                .effects
                .iter()
                .any(|i| i.role == Fx::Init && i.slot == drop.slot)
                && dots.iter().any(|t| {
                    t.body == d.body
                        && t.hash == d.hash
                        && t.y > d.y
                        && t.x == d.x
                        && !t.dead
                        && t.identity.effects.iter().any(|e| {
                            e.role == Fx::TempDrop
                                && e.slot == drop.slot
                                && e.occurrence.at != drop.occurrence.at
                                && !order
                                    .strictly_acyclic_reaches(drop.occurrence.at, e.occurrence.at)
                        })
                })
        })
}

// A returned local ends on one edge. In a let-else the next borrow
// (on success) can start directly with a fork and have no incoming
// column. Keep the return and its existing arrow at their own point.
// Carry the incoming permission around that terminal to the fork.
fn transfer(
    d: &SingleDot,
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    width: i32,
    bodies: &[SingleBody],
) {
    if d.dead || d.exit_spur || d.events.as_slice() != ["move", "exit_path_scope_end"] {
        return;
    }
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return;
    };
    let effects = &d.identity.effects;
    let Some(m) = effects.iter().find(|e| e.role == Fx::Move) else {
        return;
    };
    if !effects.iter().any(|e| {
        e.role == Fx::Drop && e.slot == m.slot && e.occurrence.exit == Some(m.occurrence.at)
    }) {
        return;
    }
    let Some(t) = dots
        .iter()
        .filter(|e| e.hash == d.hash && e.body == d.body && e.y > d.y && !e.dead)
        .min_by_key(|e| e.y)
    else {
        return;
    };
    if t.x != d.x
        || t.y - d.y < 24
        || !t.events.contains(&"branch")
        || !t.identity.effects.iter().any(|e| e.role == Fx::Borrow)
        || t.identity.effects.iter().any(|e| {
            body.model
                .exec_order
                .strictly_acyclic_reaches(m.occurrence.at, e.occurrence.at)
        })
    {
        return;
    }
    let (x, y) = (d.x as f64, d.y as f64);
    let end = (x, t.y as f64);
    if path_at(d, pending, false).is_some() || path_at(t, pending, false).is_some() {
        return;
    }
    let Some(l) = pending.iter().find_map(|item| match item {
        PendingStroke::Line(l)
            if l.hash == d.hash
                && l.line.x1 == x
                && l.line.x2 == x
                && l.line.y2 == d.y
                && l.line.y1 <= d.y - 18
                && !l.is_jump
                && matches!(l.state, State::FullPrivilege { s: LineState::Full }) =>
        {
            Some(l)
        }
        _ => None,
    }) else {
        return;
    };
    let start = (x, (y - 24.).max(l.line.y1 as f64));
    let Some(u) = [x + 18., x - 18.].into_iter().find(|&u| {
        u >= 7.
            && u + 7. <= width as f64
            && dots.iter().all(|p| {
                let pos = (p.x as f64, p.y as f64);
                (p.hash == d.hash && (p.y == d.y || p.y == t.y))
                    || (clear(start, (u, y), pos, 9.) && clear((u, y), end, pos, 9.))
            })
            && geometry.iter().all(|&(a, b)| clear(a, b, (u, y), 9.))
    }) else {
        return;
    };
    let corner = (u, y);
    geometry.extend([(start, corner), (corner, end)]);
    pending.push(PendingStroke::Arm(PendingArm {
        owner_key: d.owner_key,
        is_member: d.is_member,
        hash: d.hash,
        rap: l.rap.clone(),
        branch: 0,
        arm: 0,
        own_y: None,
        split_row: start.1,
        stop_at: None,
        group_attrs: String::new(),
        segments: vec![
            ink(start, corner, l.state.clone(), l.display_rows),
            ink(corner, end, l.state.clone(), (d.row, t.row)),
        ],
        decorative: true,
    }));
}

// An explicit empty arm which continues the loop never arrives at
// the sibling's resource drop. Terminate its last gray guide separately.
// Its plain cap belongs to that guide and has no tooltip of its own.
pub(super) fn terminals(
    dots: &[SingleDot],
    pending: &mut Vec<PendingStroke>,
    geometry: &mut Vec<(Point, Point)>,
    width: i32,
    bodies: &[SingleBody],
) -> BTreeMap<usize, String> {
    let mut caps = BTreeMap::new();
    if !crate::text_oracle::v2::enabled() {
        return caps;
    }
    for d in dots {
        transfer(d, dots, pending, geometry, width, bodies);
        if d.dead
            || !d.events.contains(&"branch_join")
            || !d.events.contains(&"owner_go_out_of_scope")
            || !d.identity.effects.iter().any(|e| e.role == Fx::Drop)
        {
            continue;
        }
        let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
            continue;
        };
        if d.locals.is_disjoint(&body.variants) {
            continue;
        }
        for (index, item) in pending.iter_mut().enumerate() {
            let PendingStroke::Arm(arm) = item else {
                continue;
            };
            if arm.hash != d.hash || arm.decorative {
                continue;
            }
            let Some(last) = arm.segments.last_mut() else {
                continue;
            };
            let at = (d.x as f64, d.y as f64);
            let s = &mut last.seg;
            if s.p2 != at || (s.p1.0 - at.0).abs() < 40. || s.p1.1 >= at.1 {
                continue;
            }
            let key = crate::facts::draw_model::BranchId(arm.branch as u32);
            if !body.match_branches.contains(&key)
                || body
                    .arm_labels
                    .get(&key)
                    .and_then(|l| l.get(arm.arm))
                    .map(String::as_str)
                    != Some("None")
                || !body.model.exit_points.iter().any(|e| {
                    e.kind == crate::facts::draw_model::ExitKind::Continue
                        && e.route
                            .last()
                            .is_some_and(|r| branch_key(r.branch) == key && r.index == arm.arm)
                })
            {
                continue;
            }
            let end = (s.p1.0 + (at.0 - s.p1.0).signum() * 18., at.1);
            if dots
                .iter()
                .any(|t| (end.0 - t.x as f64).hypot(end.1 - t.y as f64) < 14.)
            {
                continue;
            }
            let old = (s.p1, at);
            s.p2 = end;
            if let Some(edge) = geometry.iter_mut().find(|p| **p == old) {
                edge.1 = end
            }
            caps.insert(index,format!(r#"            <circle cx="{}" cy="{}" r="5" data-hash="{}" pointer-events="none"/>
"#,end.0,end.1,d.hash));
        }
    }
    caps
}

// A field staged before a fallible operand can have its creation,
// successful transfer and cleanup all on one row, without a vertical
// timeline. Put the cleanup at its own end, leaving the arrows intact.
fn staged(d: &SingleDot, bodies: &[SingleBody]) -> bool {
    if d.dead
        || d.exit_spur
        || !d.events.contains(&"acquire")
        || !d.events.contains(&"move")
        || !d.events.contains(&"owner_go_out_of_scope")
    {
        return false;
    }
    let Some(body) = bodies.iter().find(|b| b.function.body.index == d.body) else {
        return false;
    };
    let order = &body.model.exec_order;
    let fx = &d.identity.effects;
    fx.iter().filter(|e| e.role == Fx::TempDrop).any(|end| {
        let Some(exit) = end.occurrence.exit else {
            return false;
        };
        fx.iter().any(|i| {
            i.role == Fx::Init
                && i.slot == end.slot
                && order.acyclic_reaches(i.occurrence.at, exit)
                && fx.iter().any(|m| {
                    m.role == Fx::Move
                        && m.slot == end.slot
                        && order.acyclic_reaches(i.occurrence.at, m.occurrence.at)
                        && !order.acyclic_reaches(exit, m.occurrence.at)
                        && !order.acyclic_reaches(m.occurrence.at, exit)
                })
        })
    })
}
