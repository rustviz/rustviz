//! A guard tests the matched value before it commits the bindings.
//! A failed attempt and an unmatched pattern need different entrances
//! to the next arm, even when both continue down the same column.
use super::*;
use crate::facts::effects::EffectSlot;
use crate::facts::draw_model::EdgeKind;

#[path = "guard_carry.rs"]
mod guard_carry;
#[path = "guard_chain.rs"]
mod guard_chain;
#[path = "guard_copy.rs"]
mod guard_copy;
#[path = "guard_fall.rs"]
mod guard_fall;
#[path = "guard_group.rs"]
mod guard_group;
#[path = "guard_pass.rs"]
mod guard_pass;
#[path = "guard_ref.rs"]
mod guard_ref;
#[path = "guard_rest.rs"]
mod guard_rest;
#[path = "guard_split.rs"]
mod guard_split;
#[path = "guard_store.rs"]
mod guard_store;
type Key = (BranchId, usize);

fn one<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.next().is_none().then_some(first)
}

// The next arm's dot also states the end of loans the guard didn't take.
fn older(t: &SingleDot) -> bool {
    t.events.as_slice() == ["loan_end", "static_reacquire"]
}

// Look up the same compiler loan at both points. A composite release
// can return more than one loan, but every end on it must be a failed
// guard edge. Never infer an arm or a choice from the row or caption.
fn failure(b: &SingleBody, d: &SingleDot, t: &SingleDot) -> Option<(Key, bool)> {
    let cfg = &b.model.exec_order;
    let arm = guard_split::arm(d);
    let taken_by_guard = |slot: &EffectSlot| {
        b.model.effect_ids.iter().any(|(e, _)| {
            e.role == Fx::Borrow
                && &e.slot == slot
                && arm.is_some()
                && b.guard_arm.get(&e.occurrence.at).copied() == arm
        })
    };
    // (Moving one element out of an array, or the content out of a box,
    // is also listed on the other arms' dots. No failed edge reaches it.)
    let fx: Vec<_> = t
        .identity
        .effects
        .iter()
        // (Neither is an older loan the guard's, `best = Some(old)` on an
        // earlier turn of the loop. It ends on every way into this arm.)
        .filter(|e| !older(t) || taken_by_guard(&e.slot))
        .filter(|e| {
            e.role != Fx::Move
                || t.identity.effects.iter().any(|end| {
                    end.role == Fx::BorrowEnd
                        && end
                            .occurrence
                            .successor
                            .is_none_or(|to| cfg.acyclic_reaches(to, e.occurrence.at))
                })
        })
        .collect();
    let release = &fx.first()?.occurrence;
    let key = *b.guard_arm.get(&release.at)?;
    let failed = b.guard_false_blocks.get(&key).map(|m| &m.0);
    let transfer = d.events.contains(&"move") || d.events.contains(&"duplicate");
    if failed.is_none() && !transfer {
        return None;
    }
    if !fx.iter().all(|e| {
        let cut = &e.occurrence;
        e.role == Fx::BorrowEnd
            && b.guard_arm.get(&cut.at) == Some(&key)
            && cut
                .successor
                .is_some_and(|to| failed.is_none_or(|f| f.contains(&to.block)))
    }) {
        return None;
    }
    let slot = one(d
        .identity
        .effects
        .iter()
        .filter_map(|e| {
            let EffectSlot::Loan(id) = &e.slot else {
                return None;
            };
            (id.origin == "borrowck"
                && matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
                && matches!(e.role, Fx::Borrow | Fx::BorrowEnd)
                && fx.iter().any(|f| f.slot == e.slot))
            .then_some(&e.slot)
        })
        .collect::<BTreeSet<_>>()
        .into_iter())?;
    let issue = one(b
        .model
        .effect_ids
        .iter()
        .filter_map(|(e, edge)| {
            (*edge == EdgeKind::Runtime && e.role == Fx::Borrow && &e.slot == slot)
                .then_some(e.occurrence.at)
        })
        .collect::<BTreeSet<_>>()
        .into_iter())?;
    // (The borrow a guard takes to look at a Copy payload can have its own
    // dot above, or none. Its successful end and the copy stay on `d`.)
    let copied = d.events.contains(&"static_reacquire") && d.events.contains(&"duplicate");
    if b.guard_arm.get(&issue) != Some(&key) || !d.at.contains(&issue) && !copied {
        return None;
    }
    let complete = d
        .identity
        .effects
        .iter()
        .any(|e| e.role == Fx::Borrow && &e.slot == slot);
    if !complete
        && !(transfer
            && d.events.contains(&"static_reacquire")
            && d.identity.effects.iter().any(|e| {
                e.role == Fx::BorrowEnd
                    && &e.slot == slot
                    && e.occurrence
                        .successor
                        .is_some_and(|to| failed.is_none_or(|f| !f.contains(&to.block)))
            }))
    {
        return None;
    }
    // A transfer must be downstream of the *successful* end of
    // this loan. A false successor must never run that operation.
    if transfer {
        let at = one(d
            .identity
            .effects
            .iter()
            .filter(|e| matches!(e.role, Fx::Move | Fx::Copy))
            .map(|e| e.occurrence.at))?;
        let reaches = |to: Location| cfg.acyclic_reaches(to, at);
        // An arm consisting entirely of a macro expansion can lack
        // a false-block map. Accept only an unambiguous pair of ends
        // of this guard loan. One edge reaches the binding and the
        // other cannot. Composite ends must all use that same edge.
        if failed.is_none() {
            let cut = release;
            if !fx
                .iter()
                .all(|e| e.occurrence.at == cut.at && e.occurrence.successor == cut.successor)
                || !cfg.acyclic_reaches(issue, cut.at)
                || !reaches(cut.at)
            {
                return None;
            }
        }
        if fx
            .iter()
            .any(|e| e.occurrence.successor.is_some_and(reaches))
            || !d.identity.effects.iter().any(|e| {
                e.role == Fx::BorrowEnd
                    && &e.slot == slot
                    && (failed.is_some() || cfg.acyclic_reaches(release.at, e.occurrence.at))
                    && e.occurrence.successor.is_some_and(|to| {
                        failed.is_none_or(|f| !f.contains(&to.block)) && reaches(to)
                    })
            })
        {
            return None;
        }
    }
    // A second explicit borrow inside the guard can have a
    // separate issue just above the dot. Its use on the dot is
    // before either conclusion of the original attempt.
    let tested = !complete
        && d.identity.effects.iter().any(|e| {
            e.role == Fx::BorrowEnd
                && &e.slot != slot
                && d.identity
                    .effects
                    .iter()
                    .any(|q| q.role == Fx::Borrow && q.slot == e.slot)
                && e.occurrence.successor.is_some_and(|s| {
                    cfg.acyclic_reaches(issue, e.occurrence.at)
                        && fx.iter().all(|f| cfg.acyclic_reaches(s, f.occurrence.at))
                })
        });
    Some((key, complete || tested))
}

// A second guard may be reached through an end folded into the
// first guard's point. The *failed successor*, not the successful
// binding or a loop backedge, must lead to the new loan.
fn next_test(b: &SingleBody, d: &SingleDot, t: &SingleDot) -> Option<(Key, bool)> {
    let key = guard_split::arm(d)?;
    let next = (key.0, key.1 + 1);
    // (`=> continue` has no map of its false blocks. The way to the next
    // test tells the two ends apart as well.)
    let failure = b.guard_false_blocks.get(&key).map(|m| &m.0);
    if guard_split::arm(t)? != next
        || b.guard_bypassed_arms
            .get(&key)
            .is_some_and(|a| a.contains(&next.1))
    {
        return None;
    }
    let cfg = &b.model.exec_order;
    // (The new loan can start on a dot of its own, just above `t`. Its end
    // is on `t` then.)
    let tests: BTreeSet<_> = b
        .model
        .effect_ids
        .iter()
        .filter(|(e, edge)| {
            *edge == EdgeKind::Runtime
                && e.role == Fx::Borrow
                && b.guard_arm.get(&e.occurrence.at) == Some(&next)
                && t.identity.effects.iter().any(|q| {
                    matches!(q.role, Fx::Borrow | Fx::BorrowEnd)
                        && q.slot == e.slot
                        && (q.role == Fx::BorrowEnd || q.occurrence.at == e.occurrence.at)
                })
        })
        .map(|(e, _)| e.occurrence.at)
        .collect();
    if tests.is_empty() {
        return None;
    }
    let reaches = |to: Location| tests.iter().all(|&at| cfg.acyclic_reaches(to, at));
    let ends = |slot: &EffectSlot| {
        d.identity
            .effects
            .iter()
            .filter(|e| e.role == Fx::BorrowEnd && &e.slot == slot)
            .filter_map(|e| e.occurrence.successor)
            .partition::<Vec<_>, _>(|to| match failure {
                Some(f) => f.contains(&to.block),
                None => reaches(*to),
            })
    };
    let (failed, passed) = one(d
        .identity
        .effects
        .iter()
        .filter_map(|e| match &e.slot {
            EffectSlot::Loan(id)
                if e.role == Fx::BorrowEnd
                    && id.origin == "borrowck"
                    && matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared)) =>
            {
                Some(&e.slot)
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(ends)
        .filter(|(failed, passed)| !failed.is_empty() && !passed.is_empty()))?;
    let binds: Vec<_> = d
        .identity
        .effects
        .iter()
        .filter(|e| matches!(e.role, Fx::Move | Fx::Copy))
        .map(|e| e.occurrence.at)
        .collect();
    (!binds.is_empty()
        && failed
            .iter()
            .all(|&to| reaches(to) && !binds.iter().any(|&at| cfg.acyclic_reaches(to, at)))
        && passed
            .iter()
            .all(|&to| !reaches(to) && binds.iter().all(|&at| cfg.acyclic_reaches(to, at))))
    .then_some((key, d.events.contains(&"static_lend")))
}

// Each alternative of `Ok(n) | Err(n) if n > 0` has a guard loan of its
// own. They share both dots, and every one of them needs both ends there.
fn alternatives(b: &SingleBody, d: &SingleDot, t: &SingleDot) -> Option<(Key, bool)> {
    let key = guard_split::arm(d)?;
    let exits = &t.identity.effects;
    if d.events.as_slice() != ["static_reacquire", "duplicate"]
        || guard_split::arm(t)? != (key.0, key.1 + 1)
        || !b.match_branches.contains(&key.0)
        || exits.len() < 2
    {
        return None;
    }
    let cfg = &b.model.exec_order;
    let own = |role| d.identity.effects.iter().filter(move |e| e.role == role);
    let mut copies = BTreeSet::new();
    for exit in exits {
        let EffectSlot::Loan(id) = &exit.slot else {
            return None;
        };
        let failed = exit.occurrence.successor?;
        let passed = one(own(Fx::BorrowEnd).filter(|e| e.slot == exit.slot))?
            .occurrence
            .successor?;
        let copy = one(own(Fx::Copy).filter(|e| cfg.dominates(passed, e.occurrence.at)))?;
        if exit.role != Fx::BorrowEnd
            || id.origin != "borrowck"
            || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
            || b.guard_arm.get(&exit.occurrence.at) != Some(&key)
            || !b.switch_terminators.contains(&exit.occurrence.at)
            || !cfg.dominates(exit.occurrence.at, passed)
            || own(Fx::Copy).any(|e| cfg.acyclic_reaches(failed, e.occurrence.at))
            || !copies.insert(copy)
        {
            return None;
        }
    }
    (copies.len() == own(Fx::Copy).count() && copies.len() == own(Fx::BorrowEnd).count())
        .then_some((key, false))
}

// The guard borrows a variable of its own and gives it back before the
// test. The arm then moves it, so only the failed guard keeps it for the
// next arm, whose line has nothing on it before its first row.
fn outer_read(b: &SingleBody, d: &SingleDot, t: &SingleDot) -> Option<(Key, bool)> {
    let own: Vec<_> = d.events.iter().filter(|e| **e != "break_jump").collect();
    if own != [&"static_lend", &"static_reacquire", &"move"]
        || t.events.as_slice() != ["guard_fail"]
        || !t.identity.effects.is_empty()
    {
        return None;
    }
    let key = guard_split::arm(d)?;
    if guard_split::arm(t)? != (key.0, key.1 + 1)
        || !b.match_branches.contains(&key.0)
        || !b.guard_bypassed_arms.contains_key(&key)
    {
        return None;
    }
    let at = |role| one(d.identity.effects.iter().filter(|e| e.role == role));
    let (issue, end, moved) = (at(Fx::Borrow)?, at(Fx::BorrowEnd)?, at(Fx::Move)?);
    let (failed, _) = b.guard_false_blocks.get(&key)?;
    let cfg = &b.model.exec_order;
    let test = one(b.switch_terminators.iter().copied().filter(|s| {
        b.guard_arm.get(s) == Some(&key)
            && cfg.acyclic_reaches(end.occurrence.at, *s)
            && cfg.dominates(*s, moved.occurrence.at)
    }))?;
    (issue.slot == end.slot
        && b.guard_arm.get(&issue.occurrence.at) == Some(&key)
        && b.guard_arm.get(&end.occurrence.at) == Some(&key)
        && cfg.dominates(issue.occurrence.at, end.occurrence.at)
        && cfg.dominates(end.occurrence.at, test)
        && !failed.is_empty()
        && !failed.contains(&moved.occurrence.at.block)
        && !failed
            .iter()
            .any(|&f| cfg.block_dag_reaches(f, moved.occurrence.at.block)))
    .then_some((key, true))
}

fn lane(
    strokes: &[PendingStroke],
    key: Key,
    dot: &SingleDot,
    interior: bool,
) -> Option<(usize, usize)> {
    find_lane(strokes, key, dot, interior, false)
}

fn find_lane(
    strokes: &[PendingStroke],
    key: Key,
    dot: &SingleDot,
    interior: bool,
    reference: bool,
) -> Option<(usize, usize)> {
    one(strokes.iter().enumerate().filter_map(|(s, p)| {
        let PendingStroke::Arm(a) = p else {
            return None;
        };
        if a.decorative
            || a.hash != dot.hash
            || a.rap.is_ref() != reference
            || BranchId(a.branch as u32) != key.0
            || a.arm != key.1
        {
            return None;
        }
        let j = one(a.segments.iter().enumerate().filter_map(|(i, u)| {
            // A direct mismatch can have an unbroken vertical.
            // Only look inside it to take a failed release off it.
            let q = &u.seg;
            let (x, y) = point(dot);
            let through =
                interior && !u.is_jump && q.p1.0 == x && q.p2.0 == x && q.p1.1 < y && y < q.p2.1;
            (!q.paint_only && (q.p2 == (x, y) || through)).then_some(i)
        }))?;
        Some((s, j))
    }))
}

fn loan() -> State {
    State::PartialPrivilege { s: LineState::Full }
}

// The next pattern can also be reached directly. Keep that straight
// lane and put the guard-only release on the connector, before the join.
fn bypass(
    d: &SingleDot,
    t: &SingleDot,
    issued: bool,
    a: &PendingArm,
    i: usize,
    r: &PendingArm,
    j: usize,
) -> Option<((i64, i64), Vec<PendingArmSeg>)> {
    if t.events.as_slice() != ["conditional_release"] {
        return None;
    }
    let left = &a.segments[i].seg;
    let right = &r.segments[j].seg;
    let next = &r.segments.get(j + 1)?.seg;
    if right.p1.0 != right.p2.0
        || right.p2 != next.p1
        || next.p1.0 != next.p2.0
        || !matches!(
            next.state,
            State::FullPrivilege { s: LineState::Gray }
                | State::PartialPrivilege { s: LineState::Gray }
        )
    {
        return None;
    }
    let x = (d.x + t.x) / 2;
    let (start, end, after) = if issued {
        if !d.events.contains(&"static_lend")
            || d.events.contains(&"move")
            || next.p2.1 - point(d).1 < 30.
        {
            return None;
        }
        (point(d), (x, d.y + 12), next.state.clone())
    } else {
        // The existing auxiliary guard borrow goes on the incoming
        // vertical one dot above the commit (arm_occurrences::target).
        if left.p1.0 != left.p2.0 || left.p1.1 > left.p2.1 - 12. || right.p1.1 > right.p2.1 - 12. {
            return None;
        }
        (
            (d.x as f64, (d.y - 12) as f64),
            (x, d.y - 12),
            right.state.clone(),
        )
    };
    let mid = (end.0 as f64, end.1 as f64);
    let join = (t.x as f64, if issued { start.1 + 24. } else { mid.1 });
    let rows = (d.row, d.row);
    Some((
        end,
        vec![ink(start, mid, loan(), rows), ink(mid, join, after, rows)],
    ))
}

// The explicit release belongs to the failed path, even when
// the same destination is reachable without entering the guard.
// Join only after it. Keep the release clear of the midpoint
// where an auxiliary occurrence in the guard can have its axis.
fn join(
    d: &SingleDot,
    t: &SingleDot,
    issued: bool,
    left: &PendingArmSeg,
    r: &PendingArm,
    j: usize,
) -> Option<((i64, i64), Vec<PendingArmSeg>)> {
    let a = &r.segments[j];
    let b = if a.seg.p2 == point(t) {
        r.segments.get(j + 1)?
    } else {
        a
    };
    let (tx, ty) = point(t);
    if [a, b]
        .iter()
        .any(|s| s.seg.paint_only || s.is_jump || s.seg.p1.0 != tx || s.seg.p2.0 != tx)
        || a.seg.p1.1 > ty - 12.
        || b.seg.p2.1 < ty + 12.
        || a.seg.p2.1 != b.seg.p1.1 && a.seg.p2 == point(t)
        || !matches!(
            b.seg.state,
            State::FullPrivilege {
                s: LineState::Full | LineState::Gray
            } | State::PartialPrivilege {
                s: LineState::Full | LineState::Gray
            }
        )
    {
        return None;
    }
    let y = if issued {
        d.y
    } else {
        if left.seg.p1.0 != left.seg.p2.0 || left.seg.p1.1 > left.seg.p2.1 - 12. {
            return None;
        }
        d.y - 12
    };
    let x = t.x - (t.x - d.x) / 3;
    let (from, mid, to) = ((d.x as f64, y as f64), (x as f64, y as f64), (tx, y as f64));
    // This horizontal piece still belongs to the attempted guard.
    // A gray lane skips other arms. Its dashes start at the junction,
    // after the guard has returned the payload on this path.
    let after = &if issued { b } else { a }.seg.state;
    let restored = match after {
        State::FullPrivilege { s: LineState::Gray } => State::FullPrivilege { s: LineState::Full },
        State::PartialPrivilege { s: LineState::Gray } => {
            State::PartialPrivilege { s: LineState::Full }
        }
        _ => after.clone(),
    };
    let rows = (d.row, d.row);
    Some((
        (x, y),
        vec![ink(from, mid, loan(), rows), ink(mid, to, restored, rows)],
    ))
}

// Retain the listener shared by the test and the commit but isolate
// the arrow on a second physical port, as for a split exit. Only the
// arrow for this exact successful binding can leave from that port.
fn commit(b: &SingleBody, d: &SingleDot, arrows: &ModelArrows) -> Option<usize> {
    let effect = one(d
        .identity
        .effects
        .iter()
        .filter(|e| matches!(e.role, Fx::Move | Fx::Copy)))?;
    transfer(b, d, arrows, effect)
}

fn transfer(
    b: &SingleBody,
    d: &SingleDot,
    arrows: &ModelArrows,
    effect: &EffectId,
) -> Option<usize> {
    one(arrows.events.iter().filter_map(|(_, ev)| {
        let (from, id) = match ev {
            GivenArrow::Move { from, id, .. } if effect.role == Fx::Move => (from, *id),
            GivenArrow::Copy { from, id, .. } if effect.role == Fx::Copy => (from, *id),
            _ => return None,
        };
        let instance = arrows.instances.get(&id)?;
        let key = (id, d.hash);
        (instance.body == d.body
            && *from.extract_rap()?.hash() == d.hash
            && arrows.ends.get(&key) == Some(&d.x)
            && arrows.end_ys.get(&key).is_none_or(|y| *y == d.y)
            && instance.records.iter().any(|&r| {
                b.model.arrow_records[r].effect.as_ref().is_some_and(|s| {
                    s.role == effect.role && s.occurrence.at == effect.occurrence.at
                })
            }))
        .then_some(id)
    }))
}

// All paths to this next arm come from the test. Divide the same
// approach strokes between the two points, retaining each part's
// proof, listener and brush. Avoid giving a later arm an independent
// entrance through a pattern which cannot select it.
fn reroot(
    r: &mut PendingArm,
    j: usize,
    from: Point,
    to: Point,
    bend: bool,
    lines: &mut [(Point, Point)],
) -> bool {
    let (head, rest) = r.segments.split_at_mut(j + 1);
    let prefix = head;
    if prefix.iter().any(|s| s.seg.paint_only || s.is_jump)
        || prefix.windows(2).any(|p| p[0].seg.p2 != p[1].seg.p1)
        || prefix.last().is_none_or(|s| s.seg.p2 != to)
        || to.0 - from.0 < 12. * prefix.len() as f64
    {
        return false;
    }
    let Some(indices) = prefix
        .iter()
        .map(|s| lines.iter().position(|z| *z == (s.seg.p1, s.seg.p2)))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    // When a straight run now turns at the release, meet the
    // interior of its 5px disk. The disk covers the turn, so it
    // needs no new pair of hover bevels. Keep a pre-existing elbow.
    let straight = prefix.iter().all(|s| s.seg.p1.0 == s.seg.p2.0);
    // A same-row failure with a pre-existing elbow must retain
    // that elbow between the same two listeners. Keep it above the
    // transfer, and terminate inside the release instead of painting
    // another bevel at the outgoing stroke.
    let to = if bend || from.1 > to.1 {
        let Some(s) = rest.first_mut() else {
            return false;
        };
        let q = &mut s.seg;
        if q.p1 != to || q.p2.0 != to.0 || q.p2.1 < to.1 + 18. {
            return false;
        }
        let Some(line) = lines.iter_mut().find(|edge| **edge == (q.p1, q.p2)) else {
            return false;
        };
        q.p1.1 = if bend { to.1 + 4. } else { from.1 };
        line.0 = q.p1;
        (if bend { to.0 - 2.5 } else { to.0 }, q.p1.1)
    } else if straight
        && (!r.rap.is_mut()
            || r.rap.is_ref()
                && matches!(
                    determine_owner_line_styles(&r.rap, &prefix[j].seg.state),
                    OwnerLine::Hollow
                ))
    {
        // A reassignable reference binding can still have a hollow
        // rail. Finish both sides under the disk in that case too.
        (to.0 - 2.5, to.1)
    } else {
        to
    };
    let elbow = !straight && prefix.len() >= 2 && to.1 - from.1 >= 12. * (prefix.len() - 1) as f64;
    let count = prefix.len() as f64;
    let mut prev = from;
    for (k, (s, i)) in prefix.iter_mut().zip(indices).enumerate() {
        let part = (k + 1) as f64 / count;
        let at = if bend {
            (from.0 + part * (to.0 - from.0), to.1)
        } else if elbow {
            (to.0, from.1 + (k as f64) * (to.1 - from.1) / (count - 1.))
        } else {
            (
                from.0 + part * (to.0 - from.0),
                from.1 + part * (to.1 - from.1),
            )
        };
        (s.seg.p1, s.seg.p2) = (prev, at);
        lines[i] = (prev, at);
        prev = at;
    }
    true
}

// The caption stage puts the guard's borrow on the commit dot itself
// when the column's own axis is already taken on this row: some arm runs
// down it. Otherwise it gets a dot just above the commit.
fn on_axis(dots: &[SingleDot], strokes: &[PendingStroke], d: &SingleDot) -> bool {
    let y = d.y as f64;
    strokes.iter().any(|s| {
        let PendingStroke::Arm(a) = s else {
            return false;
        };
        a.hash == d.hash
            && a.segments.iter().any(|s| {
                let (p, q) = (s.seg.p1, s.seg.p2);
                p.0 == q.0
                    && p.1 <= y
                    && y <= q.1
                    && dots.iter().any(|o| {
                        o.body == d.body
                            && o.hash == d.hash
                            && o.x as f64 == p.0
                            && matches!(&o.contract_mark, Some(contract::MarkHandle::Dot { leg, .. }) if leg.0.is_empty())
                    })
            })
    })
}

// Only the failed guard leads to the next arm. Its approach leaves the
// attempted arm at the guard's borrow, one dot above the commit, and
// comes down to the release.
fn enter_above(
    r: &mut PendingArm,
    j: usize,
    from: Point,
    to: Point,
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let prefix = &mut r.segments[..=j];
    let corner = (to.0, from.1);
    let (head, down) = prefix.split_first_mut()?;
    let [down] = down else {
        return None;
    };
    if head.is_jump
        || down.is_jump
        || head.seg.paint_only
        || down.seg.paint_only
        || head.seg.p1.0 == head.seg.p2.0
        || head.seg.p2 != down.seg.p1
        || down.seg.p1.0 != to.0
        || down.seg.p2 != to
        || down.seg.p1.1 >= corner.1
    {
        return None;
    }
    let find = |s: &PendingArmSeg| lines.iter().position(|z| *z == (s.seg.p1, s.seg.p2));
    let (a, b) = (find(head)?, find(down)?);
    (head.seg.p1, head.seg.p2) = (from, corner);
    down.seg.p1 = corner;
    lines[a] = (from, corner);
    lines[b].0 = corner;
    Some(())
}

// The arrows of the arm leave from a second disk below the test. The lane
// between the two is the guard's. Returns that piece when it is not drawn
// yet, and the stroke that has to start at the lower disk for it.
#[allow(clippy::type_complexity)]
fn lower_port(
    d: &SingleDot,
    left: &PendingArm,
    pos: usize,
    held: &State,
    lines: &[(Point, Point)],
) -> Option<(Option<PendingArmSeg>, Option<usize>)> {
    let tail = (d.x as f64, (d.y + 12) as f64);
    let piece = || Some(ink(point(d), tail, held.clone(), (d.row, d.row)));
    // (A `break` out of the match starts with a short piece.)
    let below = left.segments[pos + 1..]
        .iter()
        .take_while(|s| {
            s.seg.p1.0 == s.seg.p2.0
                && s.seg.p2.1 < tail.1 + 6.
                && matches!(
                    determine_owner_line_styles(&left.rap, &s.seg.state),
                    OwnerLine::Hollow
                )
                && !layout::state_is_dashed(&s.seg.state)
        })
        .count();
    let Some(s) = left.segments.get(pos + 1 + below) else {
        return (below == 0).then(|| (piece(), None));
    };
    if !(s.seg.p1 == point(d) || below > 0) || s.seg.p2.0 != s.seg.p1.0 || s.seg.p2.1 < tail.1 + 6.
    {
        return None;
    }
    // A dashed move or a restored writable state only
    // starts once the selected binding has committed.
    if !layout::state_is_dashed(&s.seg.state)
        && !matches!(
            determine_owner_line_styles(&left.rap, &s.seg.state),
            OwnerLine::Solid
        )
    {
        return Some((None, None));
    }
    let line = lines
        .iter()
        .position(|edge| *edge == (s.seg.p1, s.seg.p2))
        .filter(|_| below == 0)?;
    Some((piece(), Some(line)))
}

pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    arrows: &mut ModelArrows,
) {
    for d in dots.iter().filter(|d| {
        !d.dead && !d.exit_spur && d.events.as_slice() == ["owner_drop_at_reassign", "acquire"]
    }) {
        if let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == d.body && !b.guard_false_blocks.is_empty())
        {
            guard_store::route(d, b, dots, strokes, lines);
        }
    }
    // (Two tests of a copied value and their fallback are laid out as one.)
    guard_ref::route(dots, strokes, lines, bodies, arrows);
    // The approach to a later test can itself become an inner
    // connection. Work inward so all sibling entrances are still
    // available for the proof when we examine them.
    let mut order: Vec<_> = (0..dots.len())
        .filter(|&i| {
            dots[i].events.contains(&"static_lend") || dots[i].events.contains(&"static_reacquire")
        })
        .collect();
    order.sort_by_key(|&i| std::cmp::Reverse(dots[i].x));
    for i in order {
        let d = &dots[i];
        if d.dead || d.exit_spur || d.drop {
            continue;
        }
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index == d.body && !b.guard_arm.is_empty())
        else {
            continue;
        };
        let Some((k, key, issued, moves)) = one(dots.iter().enumerate().filter_map(|(k, t)| {
            // (A later test can already have its own split.)
            if t.dead
                || t.exit_spur && t.exit_junction != Some((t.x, t.y + 12))
                || t.exit_spur && t.y == d.y
                || t.drop
                || t.body != d.body
                || t.hash != d.hash
                || t.x - d.x < 36
                || t.y < d.y
            {
                return None;
            }
            let (key, issued) = if t.row == d.row
                && t.y == d.y
                && (older(t)
                    || matches!(
                        t.events.as_slice(),
                        ["static_reacquire"] | ["conditional_release"]
                    )) {
                if let Some(answer) = failure(b, d, t).or_else(|| alternatives(b, d, t)) {
                    answer
                } else {
                    let (key, ids) = guard_group::bindings(b, d, t, arrows)
                        .or_else(|| guard_copy::bindings(b, d, t, arrows))?;
                    return Some((k, key, true, Some(ids)));
                }
            } else if t.y > d.y {
                next_test(b, d, t).or_else(|| outer_read(b, d, t))?
            } else {
                return None;
            };
            Some((k, key, issued, None))
        })) else {
            continue;
        };
        let t = &dots[k];
        let next = (key.0, key.1 + 1);
        let bypassed = b
            .guard_bypassed_arms
            .get(&key)
            .is_some_and(|a| a.contains(&next.1));
        let merged = !issued && !bypassed && on_axis(dots, strokes, d);
        let above = !issued && !bypassed && !merged;
        let issued = issued || merged;
        let lends = merged || d.events.contains(&"static_lend");
        let separate = bypassed
            && (t.events.as_slice() == ["guard_fail"]
                || d.y == t.y && (older(t) || t.events.as_slice() == ["static_reacquire"])
                || (issued
                    && d.y == t.y
                    && (d.events.contains(&"move") || d.events.contains(&"duplicate"))
                    && t.events.as_slice() == ["conditional_release"]));
        let interior = !bypassed
            && issued
            && d.y == t.y
            && lends
            && (d.events.contains(&"move") || d.events.contains(&"duplicate"))
            && t.events.as_slice() == ["static_reacquire"];
        let reference = !bypassed && issued && guard_copy::held(d, t);
        let landing = find_lane(strokes, next, t, separate || interior, reference);
        let (Some((l, pos)), Some((r, end))) =
            (find_lane(strokes, key, d, false, reference), landing)
        else {
            continue;
        };
        let (PendingStroke::Arm(left), PendingStroke::Arm(right)) = (&strokes[l], &strokes[r])
        else {
            continue;
        };
        if left.segments.first().map(|s| s.seg.p1) != right.segments.first().map(|s| s.seg.p1) {
            continue;
        }
        let rap = left.rap.clone();
        let link = if bypassed {
            let plan = if older(t) || t.events.as_slice() == ["guard_fail"] {
                // (What `t` states holds for both ways into this arm. It
                // stays there, and the failed guard joins the line above.)
                let x = t.x as f64;
                let y = (if issued { d.y } else { d.y - 12 }) as f64;
                right
                    .segments
                    .iter()
                    .any(|s| {
                        let q = &s.seg;
                        !q.paint_only && q.p1.0 == x && q.p2.0 == x && q.p1.1 <= y && y <= q.p2.1
                    })
                    .then(|| {
                        let state = if older(t) {
                            loan()
                        } else {
                            State::FullPrivilege { s: LineState::Full }
                        };
                        let from = (d.x as f64, y);
                        ((t.x, t.y), vec![ink(from, (x, y), state, (d.row, d.row))])
                    })
            } else if separate {
                join(d, t, issued, &left.segments[pos], right, end)
            } else {
                bypass(d, t, issued, left, pos, right, end)
            };
            let Some(((x, y), parts)) = plan else {
                continue;
            };
            if (x, y) != (t.x, t.y)
                && dots
                    .iter()
                    .any(|p| (x - p.x).abs() < 12 && (y - p.y).abs() < 12)
            {
                continue;
            }
            if !separate || !issued {
                append(d, rap, parts, strokes, lines);
                dots[k].x = x;
                dots[k].y = y;
                continue;
            }
            Some(((x, y), parts))
        } else {
            None
        };
        if above {
            let PendingStroke::Arm(right) = &mut strokes[r] else {
                unreachable!()
            };
            enter_above(right, end, (d.x as f64, (d.y - 12) as f64), point(t), lines);
            continue;
        }
        if issued && lends {
            let transfer = d.events.contains(&"move") || d.events.contains(&"duplicate");
            let tail = (d.x, d.y + 12);
            // (An outer variable is back before the test.)
            let held = if t.events.as_slice() == ["guard_fail"] {
                State::FullPrivilege { s: LineState::Full }
            } else {
                loan()
            };
            let mut extension = None;
            let mut next_stroke = None;
            let keep_release =
                moves.is_some() && d.events.contains(&"move") && guard_group::implicit(d, t);
            let mut ids = moves.unwrap_or_default();
            if transfer {
                if ids.is_empty() {
                    let Some(arrow) = commit(b, d, arrows) else {
                        continue;
                    };
                    ids.insert(arrow);
                }
                if dots
                    .iter()
                    .any(|p| (tail.0 - p.x).abs() < 12 && (tail.1 - p.y).abs() < 12)
                {
                    continue;
                }
                let Some(port) = lower_port(d, left, pos, &held, lines) else {
                    continue;
                };
                (extension, next_stroke) = port;
            }
            let mut landing = None;
            if keep_release {
                if bypassed || end != 1 {
                    continue;
                }
                let PendingStroke::Arm(right) = &mut strokes[r] else {
                    unreachable!()
                };
                if guard_group::restore(right, t, lines).is_none() {
                    continue;
                }
                append(
                    d,
                    rap.clone(),
                    vec![ink(point(d), point(t), loan(), (d.row, t.row))],
                    strokes,
                    lines,
                );
            } else if let Some((mid, parts)) = link {
                append(d, rap.clone(), parts, strokes, lines);
                landing = Some(mid);
            } else {
                let bend = d.y == t.y
                    && end == 1
                    && right.segments[0].seg.p1.0 != right.segments[0].seg.p2.0;
                if bend
                    && (!older(t)
                        && !matches!(
                            t.events.as_slice(),
                            ["conditional_release"] | ["static_reacquire"]
                        )
                        || dots.iter().enumerate().any(|(j, p)| {
                            j != k && (p.x - t.x).abs() < 12 && (p.y - t.y - 4).abs() < 12
                        }))
                {
                    continue;
                }
                // Put the conditional release before a restored solid
                // approach. An explicit reacquisition at the end of a
                // live approach still has the shared restriction on it.
                let mut entrance = point(d);
                let mut release = None;
                if d.y == t.y
                    && !bend
                    && (t.events.as_slice() == ["conditional_release"]
                        || right.segments[..=end]
                            .iter()
                            .all(|s| layout::state_is_dashed(&s.seg.state)))
                    && right.segments[..=end].iter().all(|s| {
                        matches!(
                            determine_owner_line_styles(&rap, &s.seg.state),
                            OwnerLine::Solid
                        )
                    })
                {
                    // Drop below a shallow incoming diagonal before
                    // crossing over to the next pattern. Otherwise the
                    // incoming paint passes through the release disk.
                    let mid = (d.x + 20, d.y + 3);
                    if dots
                        .iter()
                        .any(|p| (mid.0 - p.x).abs() < 12 && (mid.1 - p.y).abs() < 12)
                    {
                        continue;
                    }
                    entrance = (mid.0 as f64, mid.1 as f64);
                    release = Some(mid);
                }
                let PendingStroke::Arm(right) = &mut strokes[r] else {
                    continue;
                };
                if interior && right.segments[end].seg.p2 != point(t) {
                    if bend
                        || release.is_some()
                        || guard_split::inside(b, d, t, right, end, lines).is_none()
                    {
                        continue;
                    }
                    append(
                        d,
                        rap.clone(),
                        vec![ink(point(d), point(t), loan(), (d.row, t.row))],
                        strokes,
                        lines,
                    );
                } else if t.events.as_slice() == ["guard_fail"]
                    || (t.y > d.y
                        && right.segments[..=end]
                            .iter()
                            .all(|s| s.seg.p1.0 == s.seg.p2.0))
                {
                    if !guard_carry::free(right, end, entrance, lines) {
                        continue;
                    }
                    if let Some(part) = guard_carry::corner(right, end, entrance, point(t), lines) {
                        append(d, rap.clone(), vec![part], strokes, lines);
                    }
                } else if !reroot(right, end, entrance, point(t), bend, lines) {
                    continue;
                }
                if bend {
                    landing = Some((t.x, t.y + 4))
                } else if let Some(mid) = release {
                    landing = Some(mid)
                }
                if release.is_some() {
                    append(
                        d,
                        rap.clone(),
                        vec![ink(point(d), entrance, loan(), (d.row, d.row))],
                        strokes,
                        lines,
                    );
                }
            }
            if let Some(line) = next_stroke {
                let PendingStroke::Arm(left) = &mut strokes[l] else {
                    unreachable!()
                };
                let first = &mut left.segments[pos + 1].seg;
                first.p1.1 = tail.1 as f64;
                lines[line].0 = first.p1;
            }
            if let Some(extra) = extension {
                append(d, rap, vec![extra], strokes, lines)
            }
            if !ids.is_empty() {
                for id in ids {
                    arrows.end_ys.insert((id, d.hash), tail.1);
                }
                dots[i].exit_spur = true;
                dots[i].exit_junction = Some(tail);
            }
            if let Some((x, y)) = landing {
                dots[k].x = x;
                dots[k].y = y;
            }
        }
    }
    guard_fall::route(dots, strokes, lines, bodies);
    guard_split::route(dots, strokes, lines, bodies);
    guard_pass::route(dots, strokes, lines, bodies, arrows);
    guard_carry::route(dots, strokes, lines, bodies, arrows);
    guard_rest::route(dots, strokes, lines, bodies, arrows);
}

// Run after condition_attempt. It has already crossed from
// the failing tests and may also have drawn a later crossing.
pub(super) fn separate(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    guard_chain::route(dots, strokes, lines, bodies);
}
