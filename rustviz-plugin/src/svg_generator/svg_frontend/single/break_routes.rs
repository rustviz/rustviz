//! A break can be the only path to the use beyond a loop. A separate
//! assignment on the back edge does not supply that use.
use super::*;
use crate::facts::exits::{ExitTarget, ExitKind};
use crate::facts::draw_model::branch_key;

type Point = (f64, f64);

pub(super) fn ink(a: Point, b: Point, state: State, rows: (usize, usize)) -> PendingArmSeg {
    PendingArmSeg {
        seg: layout::BranchSeg {
            paint_only: true,
            p1: a,
            p2: b,
            state,
            title: String::new(),
            inactive_arm: None,
            own_row: false,
            rows,
            provenance: None,
        },
        is_jump: true,
        sites: (None, None),
    }
}

pub(super) fn connect(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    a: &SiteLayout,
) {
    if !crate::text_oracle::v2::enabled() || cc.rap.is_ref() {
        return;
    }
    let model = &cc.body.model;
    let order = &model.exec_order;
    let trunk = Leg::default();
    for e in &model.exit_points {
        if e.kind != ExitKind::Break || !matches!(e.target, ExitTarget::LoopExit(_)) {
            continue;
        }
        let Some(src) = e.route.last() else { continue };
        let key = branch_key(src.branch);
        let Some(branch) = cc.plan.get(&key) else {
            continue;
        };
        let Some(arm) = branch.arms.iter().find(|arm| arm.index == src.index) else {
            continue;
        };
        let Some(end) = arm.breaks_to else { continue };
        if !model.loop_ends.contains(&end) || arm.exits.as_slice() != [e.row] || e.row >= end {
            continue;
        }
        let leg = arm_lane(&trunk, &key, src.index);
        // An exit can collect a previous move at the break dot. The
        // receiving site of the same transfer gives its actual row.
        // Availability on the incoming arm stops at the moved operand.
        if let Some(dot) = cs
            .at
            .get(&(leg.clone(), e.row))
            .filter(|d| d.events.contains(&"exit_path_move"))
        {
            let mut moves = dot.identity.effects.iter().filter(|t| t.role == Fx::Move);
            if let (Some(movement), None) = (moves.next(), moves.next()) {
                let rows = model
                    .sites
                    .sites
                    .iter()
                    .filter(|s| {
                        s.place != cc.place.place_ix
                            && s.effects
                                .iter()
                                .any(|i| model.effect_ids[i.0 as usize].0 == *movement)
                    })
                    .map(|s| s.preferred_row)
                    .collect::<BTreeSet<_>>();
                if let Some(&cut) = rows.first().filter(|&&r| {
                    rows.len() == 1
                        && r < e.row
                        && arm.rows.is_some_and(|(lo, hi)| lo < r && r <= hi)
                }) {
                    let Some(&SvgRow(r)) = rs.display.get(&ModelRow(cut)) else {
                        continue;
                    };
                    let y = get_y_axis_pos(r) as f64;
                    let Some(parts) = cs.arm_segments.get_mut(&leg) else {
                        continue;
                    };
                    let Some(s) = parts.iter_mut().map(|p| &mut p.seg).find(|s| {
                        !s.paint_only
                            && s.p1.0 == s.p2.0
                            && s.p1.1 < y
                            && y < s.p2.1
                            && Some(&(s.p2.1 as i64)) == a.dots.get(&(leg.clone(), e.row))
                            && matches!(s.state, State::FullPrivilege { s: LineState::Full })
                    }) else {
                        continue;
                    };
                    let old = s.p2;
                    let mid = (old.0, y);
                    if let Some(prev) = rs.strokes.iter_mut().rfind(|p| **p == (s.p1, old)) {
                        prev.1 = mid;
                    }
                    rs.strokes.push((mid, old));
                    s.p2 = mid;
                    let rows = s.rows;
                    parts.push(ink(
                        mid,
                        old,
                        State::FullPrivilege {
                            s: LineState::Uninit,
                        },
                        rows,
                    ));
                }
            }
        }
        let Some(pos) = cs
            .trunk_lines
            .iter()
            .position(|(_, _, (r, _), _, _, _)| *r == end)
        else {
            continue;
        };
        if pos == 0 {
            continue;
        }
        // The path after the loop starts at the very same sample as
        // the end of a break arm. The intervening return consumed the
        // value and can never lead to this sample.
        let prior = &cs.trunk_lines[pos - 1];
        if prior.2 .1 == end
            && prior.2 .0 > e.row
            && prior.5 .0.is_some()
            && cs
                .at
                .get(&(trunk.clone(), prior.2 .0))
                .is_some_and(|d| d.events.contains(&"exit_path_scope_end"))
            && model
                .exit_points
                .iter()
                .any(|p| p.row == prior.2 .0 && p.kind == ExitKind::Return)
            && matches!(prior.0, State::FullPrivilege { s: LineState::Full })
        {
            let Some(parts) = cs.arm_segments.get_mut(&leg) else {
                continue;
            };
            let Some(s) = parts.last().filter(|s| {
                s.sites.1 == prior.5 .0
                    && matches!(s.seg.state, State::FullPrivilege { s: LineState::Full })
            }) else {
                continue;
            };
            let start = s.seg.p2;
            let stop = (start.0, prior.1.y1 as f64);
            if stop.1 <= start.1 || start.0 == prior.1.x1 {
                continue;
            }
            let from = (prior.1.x1, prior.1.y1 as f64);
            let to = (prior.1.x2, prior.1.y2 as f64);
            let Some(prev) = rs.strokes.iter_mut().rfind(|p| **p == (from, to)) else {
                continue;
            };
            *prev = (stop, to);
            rs.strokes.push((start, stop));
            let mut arm = ink(start, stop, prior.0.clone(), prior.3);
            arm.sites.1 = prior.5 .0;
            parts.push(arm);
            cs.drawn_spans
                .entry(leg.clone())
                .or_default()
                .push((e.row, prior.2 .0));
            cs.trunk_lines[pos - 1].1.x1 = start.0;
            continue;
        }
        if pos < 2 || branch.divides() {
            continue;
        }
        let give = &cs.trunk_lines[pos - 2];
        let usage = &cs.trunk_lines[pos];
        if give.2 .1 != e.row
            || prior.2 .0 <= e.row
            || prior.2 .1 != end
            || give.1.x2 != usage.1.x1
            || prior.1.x2 != usage.1.x1
            || ![give, prior, usage]
                .iter()
                .all(|l| matches!(l.0, State::FullPrivilege { s: LineState::Full }))
            || cc
                .place
                .boundaries
                .iter()
                .any(|b| b.row == end && b.selection.is_dot())
        {
            continue;
        }
        let event = |r, role| {
            let d = cs.at.get(&(trunk.clone(), r))?;
            let mut loc = d
                .identity
                .effects
                .iter()
                .filter(|t| t.role == role)
                .map(|t| t.occurrence.at);
            let l = loc.next()?;
            loc.next().is_none().then_some(l)
        };
        let (Some(chosen), Some(again), Some(used)) = (
            event(give.2 .0, Fx::Init),
            event(prior.2 .0, Fx::Init),
            event(usage.2 .1, Fx::Move),
        ) else {
            continue;
        };
        if !e.stops.contains(&used)
            || !order.strictly_acyclic_reaches(chosen, used)
            || order.acyclic_reaches(again, used)
            || !order.can_reach(again, chosen)
            || !e
                .departure
                .iter()
                .any(|&(at, _)| order.acyclic_reaches(chosen, at))
        {
            continue;
        }
        let x = give.1.x2;
        let outer = x - JUMP_DX;
        let start = (x, give.1.y2 as f64);
        let turn = (outer, start.1 + SLANT as f64);
        let stop = (outer, usage.1.y1 as f64);
        if turn.1 >= stop.1 || outer < 12.0 {
            continue;
        }
        let from = (x, stop.1);
        let to = (usage.1.x2, usage.1.y2 as f64);
        let Some(prev) = rs.strokes.iter_mut().rfind(|p| **p == (from, to)) else {
            continue;
        };
        *prev = (stop, to);
        rs.strokes.extend([(start, turn), (turn, stop)]);
        let (owner_key, is_member) = arm_panel_key(cc.data);
        let segments = vec![
            ink(start, turn, give.0.clone(), give.3),
            ink(turn, stop, give.0.clone(), give.3),
        ];
        rs.pending_strokes.push(PendingStroke::Arm(PendingArm {
            owner_key,
            is_member,
            hash: cc.hash,
            rap: cc.rap.clone(),
            branch: key.0 as usize,
            arm: src.index,
            own_y: None,
            split_row: start.1,
            stop_at: None,
            group_attrs: format!(r#" data-rv-leg="{leg}" stroke-linecap="round""#),
            segments,
            decorative: true,
        }));
        cs.trunk_lines[pos].1.x1 = outer;
    }
}
