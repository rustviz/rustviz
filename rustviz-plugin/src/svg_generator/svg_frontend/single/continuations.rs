//! Complete a route between existing ports. The extra paint supplies
//! neither an access interval nor a new occurrence on the event ledger.
use super::*;
use crate::facts::table::Init;

pub(super) fn connect(
    cc: &ColCtx<'_>,
    cs: &mut ColState<'_>,
    a: &SiteLayout,
    strokes: &mut Vec<((f64, f64), (f64, f64))>,
    row: &impl Fn(usize) -> Option<(usize, i64)>,
) {
    let pending = State::FullPrivilege {
        s: LineState::Uninit,
    };
    for key in &cc.forked {
        let branch = &cc.plan[*key];
        let (Some(fork), Some(join), Some(&fy), Some(&jy)) =
            (branch.fork, branch.join, a.fork.get(*key), a.join.get(*key))
        else {
            continue;
        };
        let (Some((r0, _)), Some((r1, _))) = (row(fork), row(join)) else {
            continue;
        };
        let parent = branch.lane.clone().unwrap_or_default();
        let px = a.x_of(&parent);
        let arrive = cs.at.get(&(parent.clone(), join)).filter(|e| {
            e.marks.contains(&(true, **key))
                || e.events.contains(&"branch_join")
                    && e.events.contains(&"acquire")
                    && a.dots.get(&(parent.clone(), join)) == Some(&jy)
        });
        // A dead reference may have no receiving trunk dot. In
        // that case the normal placement pass folds the join into a
        // later scope-end note. Do not create a target by reviving it.
        let arrive = arrive.filter(|_| {
            !parent.is_empty()
                || !branch
                    .join_cell
                    .as_ref()
                    .is_some_and(|s| s.reference_live == Some(false))
        });
        let depart = cs
            .at
            .get(&(parent.clone(), fork))
            .is_some_and(|e| e.marks.contains(&(false, **key)));
        for arm in &branch.arms {
            let lane = arm_lane(&parent, key, arm.index);
            let (Some(path), Some(&top), Some(&bottom)) = (
                cc.place.plan.lanes.get(&lane),
                a.top.get(&lane),
                a.bottom.get(&lane),
            ) else {
                continue;
            };
            let x = a.x_of(&lane);
            let dots: Vec<_> = cs
                .at
                .range((lane.clone(), fork)..=(lane.clone(), join))
                .map(|((_, r), e)| (*r, e))
                .collect();
            let vacant =
                !cs.arm_segments.contains_key(&lane) && !cs.drawn_spans.contains_key(&lane);
            let mut draw = |points: &[(f64, i64)], state: State| {
                for pair in points.windows(2) {
                    let p1 = (pair[0].0, pair[0].1 as f64);
                    let p2 = (pair[1].0, pair[1].1 as f64);
                    if p2.1 <= p1.1 || strokes.contains(&(p1, p2)) {
                        continue;
                    }
                    strokes.push((p1, p2));
                    cs.arm_segments
                        .entry(lane.clone())
                        .or_default()
                        .push(PendingArmSeg {
                            seg: layout::BranchSeg {
                                paint_only: true,
                                p1,
                                p2,
                                state: state.clone(),
                                title: String::new(),
                                inactive_arm: None,
                                own_row: false,
                                rows: (r0, r1),
                                provenance: String::new(),
                            },
                            is_jump: false,
                            sites: (None, None),
                        });
                }
            };
            // A pure continue sometimes has no place span at all.
            // Stop at its jump. No continuation into the following join.
            if arm.goes_round && depart && vacant && dots.is_empty() && a.open.contains(&lane) {
                if let ([jump], Some(state)) = (
                    arm.exits.as_slice(),
                    arm.entry.as_ref().filter(|s| has_value(s)),
                ) {
                    if let Some((_, end)) = row(*jump).filter(|_| fork < *jump && *jump < join) {
                        draw(&[(px, fy), (x, top), (x, end)], state_of(cc.rap, state));
                    }
                }
            }
            let Some(dot) = arrive else { continue };
            if a.open.contains(&lane)
                || arm.returns
                || arm.goes_round
                || arm.breaks_to.is_some()
                || !arm.leaves.is_empty()
            {
                continue;
            }
            let maybe = branch
                .join_cell
                .as_ref()
                .is_some_and(|s| s.init == Init::Maybe);
            // Direct assignment on one arm and a bypass of the
            // uninitialized binding on another. Only the prefix to
            // the acquisition, or the whole bypass, is uninitialized.
            if depart
                && maybe
                && arm
                    .entry
                    .as_ref()
                    .is_some_and(|s| s.init == Init::Unassigned)
                && arm.nested.is_empty()
                && branch.arms.iter().any(|other| {
                    other
                        .exit
                        .as_ref()
                        .is_some_and(|s| s.init == Init::Unassigned)
                })
                && branch
                    .arms
                    .iter()
                    .any(|other| other.exit.as_ref().is_some_and(has_value))
            {
                if vacant
                    && dots.is_empty()
                    && arm
                        .exit
                        .as_ref()
                        .is_some_and(|s| s.init == Init::Unassigned)
                {
                    draw(
                        &[(px, fy), (x, top), (x, bottom), (px, jy)],
                        pending.clone(),
                    );
                } else if let Some(&(r, e)) = dots.first() {
                    if e.events.contains(&"acquire")
                        && path.spans.first().is_some_and(|sp| sp.from == r)
                    {
                        if let Some(&sy) = a.dots.get(&(lane.clone(), r)).filter(|&&y| y >= top) {
                            draw(&[(px, fy), (x, top), (x, sy)], pending.clone());
                        }
                    }
                }
            }
            // An or-pattern can move out of distinct payloads on
            // different alternatives. Its first use already has the
            // merged restriction. Fill the gap from the move to that
            // same lane's entry join with the unavailable brush.
            for w in dots.windows(2) {
                let [(p, before), (q, after)] = w else {
                    continue;
                };
                if before.events.contains(&"move")
                    && after.events == ["branch_join"]
                    && after.mark.is_none()
                    && path
                        .spans
                        .first()
                        .is_some_and(|sp| sp.from == *q && sp.state.init == Init::Partly)
                    && alternative_part_moved(cc.body, cc.place, *q)
                {
                    if let (Some(&sy), Some(&ey)) = (
                        a.dots.get(&(lane.clone(), *p)),
                        a.dots.get(&(lane.clone(), *q)),
                    ) {
                        draw(&[(x, sy), (x, ey)], pending.clone());
                    }
                }
            }
            let Some(&(r, origin)) = dots.last() else {
                continue;
            };
            if let Some((true, inner)) = origin.mark {
                let Some(child) = cc.plan.get(&inner) else {
                    continue;
                };
                if child.join != Some(r)
                    || child.lane.as_ref() != Some(&lane)
                    || !cc.forked.contains(&inner)
                {
                    continue;
                }
                let Some(&sy) = a.join.get(&inner) else {
                    continue;
                };
                if sy >= jy || cc.ends_at(&cs.at, &lane, r) {
                    continue;
                }
                // Nested joins can occupy distinct ports of the same
                // row. A possibly moved reference has no usable value
                // here, even where the loan itself has already ended.
                if r == join {
                    if let Some(state) = arm
                        .exit
                        .as_ref()
                        .filter(|s| has_value(s) || s.init == Init::Maybe)
                    {
                        // This join concerns the whole place, which cannot
                        // be read if any projection may have moved.
                        let shown = if state.init == Init::Partly {
                            pending.clone()
                        } else {
                            state_of(cc.rap, state)
                        };
                        draw(&[(x, sy), (px, jy)], shown);
                    }
                } else if maybe
                    && r < join
                    && sy <= bottom
                    && !path.spans.iter().any(|sp| sp.to > r)
                    && (arm.exit.as_ref().is_some_and(|s| s.init == Init::Maybe)
                        || arm.exit.is_none()
                            && child.arms.iter().any(|s| s.returns)
                            && child.arms.iter().any(|s| !s.returns && s.leaves.is_empty()))
                {
                    draw(&[(x, sy), (x, bottom), (px, jy)], pending.clone());
                }
                continue;
            }
            // A nested exit can cut off the interval before later
            // sibling patterns. Carry the surviving borrow release or
            // the staged result to its own merge, never a returning arm.
            if arm.exit.is_some() || arm.nested.is_empty() || !arm.exits.is_empty() {
                continue;
            }
            let Some(span) = path
                .spans
                .last()
                .filter(|sp| !sp.jump && sp.to < join && has_value(&sp.state))
            else {
                continue;
            };
            let Some((_, sy)) = row(span.to).filter(|&(_, y)| y < bottom) else {
                continue;
            };
            if dot.events.contains(&"acquire")
                && r > span.to
                && dots.iter().all(|(_, e)| e.events == ["staged_init"])
            {
                draw(&[(x, sy), (x, bottom), (px, jy)], pending.clone());
            } else if r <= span.to
                && origin.events.contains(&"static_reacquire")
                && arm.rows.is_some_and(|(_, last)| last == span.to)
                && branch.arms.iter().any(|s| s.returns)
                && branch.join_cell.as_ref().is_some_and(has_value)
            {
                draw(
                    &[(x, sy), (x, bottom), (px, jy)],
                    state_of(cc.rap, &span.state),
                );
            }
        }
    }
}
