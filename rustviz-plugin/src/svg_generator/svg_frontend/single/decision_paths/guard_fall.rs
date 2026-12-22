//! A match can reach the next arm in two ways. A mismatch never
//! evaluates the guard. If the guard runs and fails, keep the effects
//! of the test, bypassing a release unique to an earlier mismatch.
use super::*;
use rustc_middle::mir::BasicBlock;

#[path = "guard_read.rs"]
mod guard_read;

#[path = "guard_lenders.rs"]
mod guard_lenders;

fn leg(d: &SingleDot) -> Option<&[Key]> {
    let contract::MarkHandle::Dot { leg, .. } = d.contract_mark.as_ref()? else {
        return None;
    };
    Some(&leg.0)
}

struct Decision {
    test: Location,
    pass: BasicBlock,
    fail: BasicBlock,
}

// Both arms have an exclusive entry from this very switch. Never
// follow an imaginary edge to the user-visible fallback.
fn decision(b: &SingleBody, key: Key, next: Key, d: &SingleDot) -> Option<Decision> {
    let cfg = &b.model.exec_order;
    let entry = |at: Location, k: Key| {
        one(b
            .committed
            .iter()
            .filter_map(|&(br, a, to)| ((br, a) == k && cfg.preds(to) == [at.block]).then_some(to)))
    };
    let outcome = one(b.switch_terminators.iter().copied().filter_map(|test| {
        if cfg.block_reaches(test.block, test.block) {
            return None;
        }
        let (pass, fail) = (entry(test, key)?, entry(test, next)?);
        if pass == fail || !b.before_arm.get(&next)?.contains(&test.block) {
            return None;
        }
        if b.match_branches.contains(&key.0) {
            if b.guard_arm.get(&test) != Some(&key) {
                return None;
            }
        } else if !b.chain_parts.contains_key(&test) || !d.events.contains(&"move") {
            return None;
        }
        Some(Decision { test, pass, fail })
    }))?;
    let fx = &d.identity.effects;
    let reached = |at: Location| cfg.acyclic_reaches(at, outcome.test);
    if !fx.iter().any(|e| {
        e.role == Fx::BorrowEnd && reached(e.occurrence.successor.unwrap_or(e.occurrence.at))
    }) {
        return None;
    }
    let later: Vec<_> = fx
        .iter()
        .filter(|e| !reached(e.occurrence.successor.unwrap_or(e.occurrence.at)))
        .collect();
    // A single line may also describe a read on success. The only
    // extra operation allowed on this conditional marker is a complete
    // shared loan, confined to the successful arm. It cannot change
    // the state carried away from the test.
    if !later.is_empty() {
        if later.len() != 2 || !d.events.contains(&"conditional_release") {
            return None;
        }
        let loan = one(later.iter().filter(|e| e.role == Fx::Borrow))?;
        let end = one(later.iter().filter(|e| e.role == Fx::BorrowEnd))?;
        let EffectSlot::Loan(id) = &loan.slot else {
            return None;
        };
        if id.origin != "borrowck"
            || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
            || loan.slot != end.slot
            || !cfg.acyclic_reaches(loan.occurrence.at, end.occurrence.at)
            || later.iter().any(|e| {
                let at = e.occurrence.at.block;
                !(at == outcome.pass || cfg.block_dag_reaches(outcome.pass, at))
                    || at == outcome.fail
                    || cfg.block_reaches(outcome.fail, at)
            })
        {
            return None;
        }
    }
    if fx.iter().any(|e| e.role == Fx::Move) {
        // The incoming transfer and the earlier move may share a
        // source row. The new store must dominate the later test.
        let init = one(fx.iter().filter(|e| e.role == Fx::Init))?;
        let EffectSlot::Place(place) = &init.slot else {
            return None;
        };
        let at = init.occurrence.at;
        if !place.projection.is_empty()
            || !d.locals.contains(&place.local)
            || !guard_store::required(b, at, outcome.test)
            || !fx
                .iter()
                .filter(|e| e.role == Fx::Move)
                .all(|e| cfg.strictly_acyclic_reaches(e.occurrence.at, at))
            || b.model.effect_ids.iter().any(|(e, edge)| {
                *edge == EdgeKind::Runtime
                    && matches!(e.role, Fx::Move | Fx::Drop)
                    && e.slot == init.slot
                    && cfg.strictly_acyclic_reaches(at, e.occurrence.at)
                    && cfg.acyclic_reaches(e.occurrence.at, outcome.test)
            })
        {
            return None;
        }
    }
    Some(outcome)
}

// The other release precedes this test on a disjoint arm. Check the
// exact loan, even when two mutually exclusive calls can end it here.
fn prior_release(
    b: &SingleBody,
    key: Key,
    verdict: &Decision,
    d: &SingleDot,
    t: &SingleDot,
) -> bool {
    let cfg = &b.model.exec_order;
    let Some((failed, _)) = b.guard_false_blocks.get(&key) else {
        return false;
    };
    failed.contains(&verdict.fail)
        && !failed.contains(&verdict.pass)
        && !t.identity.effects.is_empty()
        && t.identity.effects.iter().all(|e| {
            let EffectSlot::Loan(id) = &e.slot else {
                return false;
            };
            e.role == Fx::BorrowEnd
                && id.origin == "borrowck"
                && e.occurrence.successor.is_some_and(|to| {
                    failed.contains(&to.block)
                        && !cfg.can_reach(to, verdict.test)
                        && cfg.block_dag_reaches(verdict.fail, to.block)
                        && !cfg.block_reaches(verdict.pass, to.block)
                })
                && d.identity
                    .effects
                    .iter()
                    .any(|a| a.role == Fx::BorrowEnd && a.slot == e.slot)
        })
}

fn connect(
    b: &SingleBody,
    t: &SingleDot,
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
) -> Option<()> {
    let (&next, outer) = leg(t)?.split_last()?;
    let key = (next.0, next.1.checked_sub(1)?);
    let same = |d: &SingleDot| {
        d.hash == t.hash && d.body == t.body && d.locals == t.locals && !d.dead && !d.exit_spur
    };
    let (d, verdict) = one(dots.iter().filter_map(|d| {
        if !same(d) || t.x - d.x < 36 || d.y > t.y || leg(d)?.split_last() != Some((&key, outer)) {
            return None;
        }
        Some((d, decision(b, key, next, d)?))
    }))?;
    let bypass = b
        .guard_bypassed_arms
        .get(&key)
        .is_some_and(|s| s.contains(&next.1));
    let cond = t.events.as_slice() == ["conditional_release"];
    if cond {
        if !bypass || d.y != t.y || !prior_release(b, key, &verdict, d, t) {
            return None;
        }
    } else if !t.identity.effects.is_empty()
        || d.y >= t.y
        || (!b.match_branches.contains(&key.0) && !d.events.contains(&"acquire"))
    {
        return None;
    }
    let arm = |k| {
        one(strokes.iter().filter_map(|p| {
            let PendingStroke::Arm(a) = p else {
                return None;
            };
            (!a.decorative && a.hash == t.hash && (BranchId(a.branch as u32), a.arm) == k)
                .then_some(a)
        }))
    };
    let left = arm(key)?;
    let right = arm(next)?;
    let start = point(d);
    let part = one(left.segments.iter().filter_map(|s| {
        let q = &s.seg;
        (!s.is_jump
            && !q.paint_only
            && q.p1 == start
            && q.p2.0 == start.0
            && q.p2.1 - start.1 >= 24.
            && matches!(
                q.state,
                State::FullPrivilege { s: LineState::Full }
                    | State::PartialPrivilege { s: LineState::Full }
            ))
        .then_some(q)
    }))?;
    let end = if cond {
        (t.x as f64, t.y as f64 + 32.)
    } else {
        point(t)
    };
    if !right.segments.iter().any(|s| {
        !s.is_jump
            && !s.seg.paint_only
            && s.seg.p1.0 == end.0
            && s.seg.p2.0 == end.0
            && s.seg.p1.1 <= end.1
            && s.seg.p2.1 >= end.1
    }) || dots.iter().any(|p| {
        same(p) && p.x == t.x && p.y >= d.y && (p.y as f64) <= end.1 && !std::ptr::eq(t, p)
    }) || lines.iter().any(|&(p, q)| {
        p.0 == start.0 && q.0 == end.0 && p.1 >= start.1 && p.1 <= part.p2.1 && q.1 >= t.y as f64
    }) {
        return None;
    }
    let from = if cond {
        (start.0, start.1 + 16.)
    } else {
        (start.0, part.p2.1.min(end.1) - 16.)
    };
    if b.match_branches.contains(&key.0) && !bypass {
        // No direct entrance. A guard store is compulsory on the way
        // to this arm, unlike a direct pattern-mismatch route. Keep
        // all existing listeners but start the arm at that decision.
        if !b.guard_bypassed_arms.contains_key(&key) {
            return None;
        }
        let init = one(d.identity.effects.iter().filter(|e| e.role == Fx::Init))?;
        if !guard_store::required(b, init.occurrence.at, verdict.test) {
            return None;
        }
        if right.rap.is_ref() {
            if !d.identity.effects.iter().any(|e| e.role == Fx::Repoint)
                || dots
                    .iter()
                    .any(|p| same(p) && p.y < t.y && leg(p) == leg(t))
                || part.p2.1 - start.1 < 44.
                || !matches!(part.state, State::PartialPrivilege { s: LineState::Full })
            {
                return None;
            }
            let at = (start.0, part.p2.1 - 24.);
            return guard_lenders::route(
                b,
                dots,
                (d, t),
                &verdict,
                init.occurrence.at,
                at,
                strokes,
                lines,
            );
        }
        if !d.events.contains(&"conditional_release")
            || !right
                .segments
                .first()
                .is_some_and(|s| s.seg.p1 == end && layout::state_is_dashed(&s.seg.state))
        {
            return None;
        }
    }
    let seg = ink(from, end, part.state.clone(), (d.row, t.row));
    append(d, left.rap.clone(), vec![seg], strokes, lines);
    Some(())
}

pub(super) fn route(
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    for read in dots.iter().filter(|d| {
        !d.dead
            && !d.exit_spur
            && d.events.contains(&"static_lend")
            && d.events.contains(&"loan_end")
            && d.events.contains(&"static_die")
    }) {
        if let Some(b) = bodies.iter().find(|b| b.function.body.index == read.body) {
            guard_read::route(b, dots, read, strokes, lines);
        }
    }
    for t in dots.iter().filter(|d| {
        !d.dead
            && !d.exit_spur
            && matches!(
                d.events.as_slice(),
                ["guard_fail"] | ["branch_join"] | ["conditional_release"]
            )
    }) {
        if let Some(b) = bodies.iter().find(|b| b.function.body.index == t.body) {
            connect(b, t, dots, strokes, lines);
        }
    }
}
