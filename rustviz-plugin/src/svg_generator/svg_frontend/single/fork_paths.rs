//! Keep a decision's alternatives separate when their place occupies
//! one column. A scrutinee drop and a payload move need not both run.
use super::break_routes::ink;
use super::*;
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
    // A ref binding can still read its sibling through the shared loan.
    if straight && state.shared {
        return false;
    }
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
        rs.strokes.push((old, turn));
        arm.segments.push(piece);
    }
}
