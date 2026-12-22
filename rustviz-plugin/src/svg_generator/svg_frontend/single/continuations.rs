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
            // (A deferred binding's join has its mark alone. The middle
            // joins of `if … else if … else if … else` acquire nothing.)
            e.marks.contains(&(true, **key))
                || e.mark == Some((true, **key))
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
            let waiting = if cc.rap.is_ref() && !cc.rap.is_mutref() {
                State::PartialPrivilege { s: LineState::Gray }
            } else {
                pending.clone()
            };
            // A deferred initializer can write directly at the enclosing
            // join. The sibling's staged value already has a waiting
            // stroke. The final receipt needs only its last shoulder.
            if path.spans.is_empty()
                && cc.deferred(key)
                && arm.exit.as_ref().is_some_and(has_value)
                && !arm.leaves_branch()
                && cs.staged_forks.iter().any(|(k, ..)| k == *key)
                && cs
                    .at
                    .get(&(parent.clone(), join))
                    .is_some_and(|e| e.events == ["branch_join"])
                && dots.last().is_some_and(|&(r, e)| {
                    // (An `else if`'s own arms can have met there already.)
                    r == join
                        && (e.events == ["branch_join"]
                            || e.events.contains(&"acquire")
                                && e.identity.effects.iter().any(|t| t.role == Fx::Init))
                })
                && a.dots.get(&(lane.clone(), join)) == Some(&bottom)
            {
                // An else-if can deliver two distinct borrows to the same
                // deferred store. Neither ever flows into the other. Keep
                // both existing arrow ends, bypassing the first receipt on
                // the way in and the second receipt on the way to the store.
                if cc.rap.is_ref() && !cc.rap.is_mutref() && !cc.rap.is_member() && x > px {
                    if let [(p, first), (q, second), (_, store)] = dots.as_slice() {
                        if first.events == ["static_borrow"]
                            && second.events == ["static_borrow"]
                            && *p < *q
                            && *q < join
                        {
                            let one = |d: &DotEntry, kind| {
                                let mut m = d.identity.effects.iter().filter(|e| e.role == kind);
                                let loc = m.next()?.occurrence.at;
                                m.next().is_none().then_some(loc)
                            };
                            if let (Some(left), Some(right), Some(dest), Some(&y), Some(&z)) = (
                                one(first, Fx::Borrow),
                                one(second, Fx::Borrow),
                                one(store, Fx::Init),
                                a.dots.get(&(lane.clone(), *p)),
                                a.dots.get(&(lane.clone(), *q)),
                            ) {
                                let order = &cc.body.model.exec_order;
                                if !order.can_reach(left, right)
                                    && !order.can_reach(right, left)
                                    && order.can_reach(left, dest)
                                    && order.can_reach(right, dest)
                                    && y - top >= 30
                                    && z - y >= 30
                                    && bottom - z >= 20
                                    && x > 42.
                                {
                                    let r = x + 20.;
                                    let l = x - 32.;
                                    draw(
                                        &[
                                            (x, y - 30),
                                            (r, y - 20),
                                            (r, z - 10),
                                            (x, z),
                                            (x, bottom),
                                        ],
                                        waiting.clone(),
                                    );
                                    draw(
                                        &[(x, y), (l, y + 10), (l, bottom - 10), (x, bottom)],
                                        waiting.clone(),
                                    );
                                }
                            }
                        }
                    }
                }
                draw(&[(x, bottom), (px, jy)], waiting.clone());
                continue;
            }

            // The RHS may move the old holder, then take a fresh
            // reference for its replacement. The old field stays
            // unusable until the store common to both alternatives.
            if cc.rap.is_ref()
                && cc.rap.is_member()
                && arm.exit.as_ref().is_some_and(|s| s.init == Init::Moved)
                && !arm.leaves_branch()
                && arm.nested.is_empty()
                && cs.at.get(&(parent.clone(), join)).is_some_and(|e| {
                    e.events.contains(&"branch_join")
                        && e.events.contains(&"acquire")
                        && e.identity.effects.iter().any(|t| t.role == Fx::Init)
                })
            {
                if let [(m, taken), (r, borrowed)] = dots.as_slice() {
                    if *m < *r
                        && *r < join
                        && taken.events == ["move"]
                        && borrowed.events == ["static_borrow"]
                        && borrowed
                            .identity
                            .effects
                            .iter()
                            .any(|t| t.role == Fx::Borrow)
                        && path.spans.last().is_some_and(|span| span.to == *m)
                    {
                        if let Some(&sy) = a.dots.get(&(lane.clone(), *r)) {
                            draw(&[(x, sy), (x, bottom), (px, jy)], waiting.clone());
                            continue;
                        }
                    }
                }
            }
            // On the selected edge the reborrow has ended. Its release
            // restores access through the old reference before the next
            // instruction overwrites the binding.
            if cc.rap.is_mutref() && cc.rap.is_mut() {
                if let ([(r, release), (q, assignment), ..], Some(span)) =
                    (dots.as_slice(), path.spans.first())
                {
                    if *r == fork
                        && *q == r + 1
                        && *q == span.from
                        && span.state.init == Init::Own
                        && !span.state.shared
                        && !span.state.mutable
                        && release.events == ["mutable_reacquire"]
                        && release
                            .identity
                            .effects
                            .iter()
                            .any(|t| t.role == Fx::BorrowEnd)
                        && assignment.events.contains(&"mutable_borrow")
                        && assignment
                            .identity
                            .effects
                            .iter()
                            .any(|t| t.role == Fx::Repoint)
                        && a.dots.get(&(lane.clone(), *r)) == Some(&top)
                    {
                        if let Some(&end) = a.dots.get(&(lane.clone(), *q)) {
                            draw(
                                &[(x, top), (x, end)],
                                State::FullPrivilege { s: LineState::Full },
                            );
                        }
                    }
                }
            }
            // The guard binds through a shared view of the mutable
            // reference. Carry that restriction from the binding dot
            // to the first observed call in the same arm.
            if cc.rap.is_mutref() && cc.body.match_branches.contains(*key) {
                if let ([(first, binding), (next, use_), ..], Some(span)) =
                    (dots.as_slice(), path.spans.first())
                {
                    if *first == fork
                        && span.from == *next
                        && first < next
                        && binding.events.contains(&"mutable_borrow")
                        && binding.events.contains(&"static_lend")
                        && use_.events.contains(&"static_lend")
                        && use_
                            .at
                            .iter()
                            .any(|p| cc.body.guard_arm.get(p) == Some(&(**key, arm.index)))
                    {
                        if let (Some(&s), Some(&e)) = (
                            a.dots.get(&(lane.clone(), *first)),
                            a.dots.get(&(lane.clone(), *next)),
                        ) {
                            draw(
                                &[(x, s), (x, e)],
                                State::PartialPrivilege { s: LineState::Full },
                            );
                        }
                    }
                }
            }
            // The successful guard can release a view, move the
            // pattern payload and break in the same arm. The view
            // still protects this place right up to the exit dot,
            // even when the cleanup shares the loop's join row.
            if arm.breaks_to == Some(join)
                && cc.body.match_branches.contains(*key)
                && !cc.rap.is_ref()
                && arm.entry.as_ref().is_some_and(|p| p.shared)
            {
                if let ([stop], Some(span), Some((r, end))) =
                    (arm.exits.as_slice(), path.spans.last(), dots.last())
                {
                    let taken = cc.place.boundaries.iter().any(|b| {
                        b.effects.contains(&Fx::Move)
                            && b.at.is_some_and(|p| {
                                cc.body.committed.contains(&(**key, arm.index, p.block))
                                    && cc.body.guard_arm.get(&p) == Some(&(**key, arm.index))
                            })
                    });
                    if stop == r
                        && span.to + 1 == *r
                        && span.state.shared
                        && !span.jump
                        && end.events.contains(&"exit_path_scope_end")
                        && taken
                        && dots.iter().any(|(start, mark)| {
                            *start <= span.from && mark.events.contains(&"static_lend")
                        })
                        && cs
                            .drawn_spans
                            .get(&lane)
                            .is_some_and(|v| v.iter().any(|&(_, e)| e == span.to))
                    {
                        if let (Some((_, sy)), Some(&ey)) =
                            (row(span.to), a.dots.get(&(lane.clone(), *r)))
                        {
                            draw(&[(x, sy), (x, ey)], state_of(cc.rap, &span.state));
                        }
                    }
                }
            }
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
            // A short-circuiting expansion can end the scope or
            // copy the input and continue. The copy leaves the same
            // value on both sides of the ordinary arm.
            if !a.open.contains(&lane)
                && !arm.leaves.is_empty()
                && arm.leaves.iter().all(|r| *r == fork)
                && !arm.returns
                && !arm.goes_round
                && arm.breaks_to.is_none()
                && dot.events.contains(&"branch_join")
                && dots.first().is_some_and(|(r, e)| {
                    *r == fork
                        && e.events.contains(&"duplicate")
                        && e.events.contains(&"exit_path_scope_end")
                })
                && dots.len() == 1
                && !cc.rap.is_ref()
            {
                if let ([sp], Some(entry), Some(exit)) =
                    (path.spans.as_slice(), &arm.entry, &arm.exit)
                {
                    if sp.from == fork
                        && sp.to < join
                        && !sp.jump
                        && entry == exit
                        && &sp.state == exit
                        && exit.init == Init::Own
                        && !exit.shared
                        && !exit.mutable
                        && cs
                            .drawn_spans
                            .get(&lane)
                            .is_some_and(|v| v.as_slice() == [(fork, sp.to)])
                    {
                        if let Some((_, sy)) = row(sp.to).filter(|&(_, y)| y < bottom) {
                            draw(&[(x, sy), (x, bottom), (px, jy)], state_of(cc.rap, exit));
                            continue;
                        }
                    }
                }
            }
            if a.open.contains(&lane)
                || arm.returns
                || arm.goes_round
                || arm.breaks_to.is_some()
                || !arm.leaves.is_empty()
            {
                continue;
            }
            // A ? in the condition can leave the function on the
            // same row as the attempt. Its stop belongs to that exit
            // alone. Continue the successful arm around the stop to
            // the existing release, or to the join if still owned.
            if depart
                && !cc.rap.is_ref()
                && parent.is_empty()
                && dots
                    .first()
                    .is_some_and(|(r, e)| *r == fork && e.events.contains(&"owner_go_out_of_scope"))
                && cc.place.boundaries.iter().any(|b| {
                    b.row == fork
                        && cc.lane_at(&b.leg, fork) == lane
                        && b.route.as_ref().is_some_and(|r| {
                            r.leaves_fn && r.kind == Some(crate::facts::draw_model::ExitKind::Try)
                        })
                })
                && (px - x).abs() >= 22.0
            {
                if let (Some(entry), Some(exit), Some((_, end)), Some(first)) =
                    (&arm.entry, &arm.exit, arm.rows, path.spans.first())
                {
                    let release = match (dots.as_slice(), path.spans.as_slice()) {
                        ([_], [sp]) if sp.from == fork && sp.to == end && entry == exit => {
                            Some(None)
                        }
                        ([_, (r, e)], [left, right])
                            if left.from == fork
                                && left.to == *r
                                && right.from == *r
                                && right.to == end
                                && (entry.shared && e.events.contains(&"static_reacquire")
                                    || entry.mutable
                                        && e.events.contains(&"mutable_reacquire"))
                                && !exit.mutable
                                && !exit.shared =>
                        {
                            a.dots.get(&(lane.clone(), *r)).copied().map(Some)
                        }
                        _ => None,
                    };
                    let own = |s: &Permission| s.init == Init::Own || s.init == Init::Partly;
                    let brush = |s: &Permission| {
                        if s.init == Init::Partly {
                            pending.clone()
                        } else {
                            state_of(cc.rap, s)
                        }
                    };
                    if let (Some(release), Some((_, end_y))) = (release, row(end)) {
                        // A nested conditional sometimes supplies a
                        // real middle piece on the successful path.
                        // Reach its start, then resume at its end.
                        let middle = cs.drawn_spans.get(&lane).and_then(|v| match v.as_slice() {
                            [(p, q)]
                                if fork < *p
                                    && *p < end
                                    && *q == end
                                    && release.is_none()
                                    && entry == exit
                                    && entry.init == Init::Partly =>
                            {
                                row(*p).map(|(_, y)| y)
                            }
                            _ => None,
                        });
                        let target = release.or(middle).unwrap_or(bottom);
                        if !first.jump
                            && own(entry)
                            && own(exit)
                            && target >= top + 2 * SLANT
                            && end_y <= bottom
                        {
                            let via = x + (px - x).signum() * 14.;
                            draw(
                                &[(px, fy), (via, top), (via, target - SLANT), (x, target)],
                                brush(entry),
                            );
                            let tail = if release.is_some() || middle.is_some() {
                                end_y
                            } else {
                                bottom
                            };
                            draw(&[(x, tail), (x, bottom), (px, jy)], brush(exit));
                            continue;
                        }
                    }
                }
            }
            let maybe = branch
                .join_cell
                .as_ref()
                .is_some_and(|s| s.init == Init::Maybe);
            // A nested if can finish on the same closing brace as
            // its enclosing if. With no intermediate join on this
            // column, both continuing paths lead to the outer dot.
            if maybe
                && path.spans.is_empty()
                && arm.exit.as_ref().is_some_and(|s| s.init == Init::Maybe)
                && !cc.rap.is_ref()
                && !branch.loop_test
            {
                let through = (|| {
                    let [(r, e)] = dots.as_slice() else {
                        return None;
                    };
                    let (false, child) = e.mark? else { return None };
                    let inner = cc.plan.get(&child)?;
                    if inner.lane.as_ref() != Some(&lane)
                        || inner.fork != Some(*r)
                        || inner.join.is_some()
                        || !cc.forked.contains(&child)
                    {
                        return None;
                    }
                    let [left, right] = inner.arms.as_slice() else {
                        return None;
                    };
                    let tail = |sub: &crate::facts::draw_model::PlaceArm| {
                        let l = arm_lane(&lane, &child, sub.index);
                        let last = cc.place.plan.lanes.get(&l)?.spans.last()?;
                        let end = last.to;
                        let (_, sy) = row(end)?;
                        let (_, hi) = sub.rows?;
                        (!last.jump
                            && end < hi
                            && hi <= join
                            && sub.exit.is_none()
                            && sub.exits.is_empty()
                            && !sub.returns
                            && !sub.goes_round
                            && sub.leaves.is_empty()
                            && sub.breaks_to.is_none()
                            && !cc.ends_at(&cs.at, &l, end)
                            && cs.drawn_spans.get(&l)?.iter().any(|&(_, t)| t == end)
                            && !cc.place.boundaries.iter().any(|b| {
                                b.row >= end
                                    && b.row <= join
                                    && !b.effects.is_empty()
                                    && cc.lane_at(&b.leg, b.row) == l
                            }))
                        .then_some((a.x_of(&l), sy, hi, &last.state))
                    };
                    let (near, y1, h1, first) = tail(left)?;
                    let (far, y2, h2, second) = tail(right)?;
                    // The nearer path turns early so the two
                    // approaches stay apart up to the existing dot.
                    let turn = jy - (near - px).abs().round() as i64;
                    (first.init == Init::Maybe
                        && second.init == Init::Own
                        && !second.mutable
                        && !second.shared
                        && h1 < h2
                        && h2 == join
                        && (near - px) * (far - near) > 0.
                        && y2 < bottom
                        && turn > y1
                        && turn < bottom)
                        .then_some((near, y1, turn, far, y2, second))
                })();
                if let Some((near, y1, turn, far, y2, second)) = through {
                    draw(&[(near, y1), (near, turn), (px, jy)], pending.clone());
                    draw(
                        &[(far, y2), (far, bottom), (px, jy)],
                        state_of(cc.rap, second),
                    );
                    continue;
                }
            }
            // The observation can stop before a closing brace even
            // though the arm reaches the merge. Preserve the last
            // brush only when this lane has no later effect. A value
            // staged by an initializer is still outside its scope.
            if arm.exit.is_none()
                && arm.exits.is_empty()
                && arm.latch_row.is_none()
                && !branch.loop_test
                && !cc.rap.is_ref()
                && !cs.retired_joins.contains(*key)
                && branch.arms.iter().any(|s| !s.nested.is_empty())
            {
                if let [last] = path.spans.as_slice() {
                    let plain =
                        last.state.init == Init::Own && !last.state.shared && !last.state.mutable;
                    let reaches = !last.jump
                        && last.to < join
                        && last.sites.rules == ["observed"]
                        && cs
                            .drawn_spans
                            .get(&lane)
                            .is_some_and(|runs| runs.iter().any(|&(_, end)| end == last.to))
                        && !cc.place.boundaries.iter().any(|b| {
                            b.row >= last.to
                                && b.row <= join
                                && !b.effects.is_empty()
                                && cc.lane_at(&b.leg, b.row) == lane
                        });
                    let unchanged = maybe
                        && arm.nested.is_empty()
                        && dots.is_empty()
                        && arm.rows == Some((last.from, join))
                        && arm.entry.as_ref() == Some(&last.state);
                    let staged = dot.events.contains(&"acquire")
                        && !arm.nested.is_empty()
                        && arm.rows.is_some_and(|(_, end)| end == last.to)
                        && arm
                            .entry
                            .as_ref()
                            .is_some_and(|s| s.init == Init::Unassigned)
                        && dots
                            .last()
                            .is_some_and(|(r, e)| *r == last.from && e.events == ["branch_join"]);
                    if plain && reaches && (unchanged || staged) {
                        if let Some((_, sy)) = row(last.to).filter(|&(_, y)| y < bottom) {
                            let brush = if staged {
                                pending.clone()
                            } else {
                                state_of(cc.rap, &last.state)
                            };
                            draw(&[(x, sy), (x, bottom), (px, jy)], brush);
                            continue;
                        }
                    }
                }
            }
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
