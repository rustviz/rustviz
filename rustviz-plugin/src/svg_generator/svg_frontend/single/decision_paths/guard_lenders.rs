//! The two owners involved in replacing a reference during a guard.
use super::*;

// A failed guard that stores a new reference also has two lenders.
// Rust can count the incoming loan again on the fallback, even after
// the guard replaced the reference. Match the precise loan ends on
// the reference and on each owner before moving an entrance.
struct Replacement<'a> {
    b: &'a SingleBody,
    dots: &'a [SingleDot],
    guard: &'a SingleDot,
    target: &'a SingleDot,
    verdict: &'a Decision,
    store: Location,
}

impl Replacement<'_> {
    fn lender(
        &self,
        d: &SingleDot,
        strokes: &mut [PendingStroke],
        lines: &mut [(Point, Point)],
    ) -> Option<()> {
        let b = self.b;
        let cfg = &b.model.exec_order;
        let v = self.verdict;
        let key = *leg(self.guard)?.last()?;
        let source = one(d.identity.effects.iter())?;
        let EffectSlot::Loan(id) = &source.slot else {
            return None;
        };
        let at = source.occurrence.at;
        if id.origin != "borrowck"
            || !matches!(b.loan_kinds.get(&id.loan), Some(LoanKind::Shared))
            || !guard_store::required(b, at, self.store)
        {
            return None;
        }
        let new = match source.role {
            Fx::Borrow
                if b.guard_arm.get(&at) == Some(&key) && d.events.as_slice() == ["static_lend"] =>
            {
                true
            }
            Fx::BorrowEnd
                if d.events.as_slice() == ["static_reacquire"]
                    && self.guard.identity.effects.contains(source) =>
            {
                false
            }
            _ => return None,
        };
        let among = |p: &&SingleDot| {
            p.hash == d.hash
                && p.body == d.body
                && !p.dead
                && !p.exit_spur
                && p.locals == d.locals
                && leg(p) == leg(self.target)
        };
        let end = one(self
            .dots
            .iter()
            .filter(among)
            .filter(|p| p.events.as_slice() == ["static_reacquire"]))?;
        let cut = one(end
            .identity
            .effects
            .iter()
            .filter(|e| e.role == Fx::BorrowEnd && e.slot == source.slot))?;
        let stop = cut.occurrence.at.block;
        if !cfg.block_dag_reaches(v.fail, stop)
            || cfg.block_reaches(v.pass, stop)
            || !self.dots.iter().any(|p| {
                p.hash == self.guard.hash
                    && p.body == d.body
                    && !p.dead
                    && leg(p) == leg(self.target)
                    && p.identity.effects.contains(cut)
            })
        {
            return None;
        }
        let target = if new {
            // The new loan also ends on success. Split before that end.
            end
        } else {
            one(self.dots.iter().filter(among).filter(|p| {
                p.events.as_slice() == ["branch_join"]
                    && p.identity.effects.is_empty()
                    && p.x == end.x
                    && p.y < end.y
            }))?
        };
        if target.y <= d.y || self.dots.iter().filter(among).any(|p| p.y < target.y) {
            return None;
        }
        let (i, j) = lane(strokes, key, d, false)?;
        let PendingStroke::Arm(a) = &strokes[i] else {
            return None;
        };
        let s = &a.segments.get(j + 1)?.seg;
        if s.p1 != point(d) || s.p2.0 != s.p1.0 || s.paint_only || a.segments[j + 1].is_jump {
            return None;
        }
        let from = if new {
            if !matches!(s.state, State::PartialPrivilege { s: LineState::Full })
                || s.p2.1 - s.p1.1 < 44.
                || !self.dots.iter().any(|p| {
                    p.body == d.body
                        && p.hash == d.hash
                        && leg(p) == leg(d)
                        && point(p) == s.p2
                        && p.identity.effects.iter().any(|e| {
                            e.role == Fx::BorrowEnd
                                && e.slot == source.slot
                                && cfg.block_dag_reaches(v.pass, e.occurrence.at.block)
                                && !cfg.block_reaches(v.fail, e.occurrence.at.block)
                        })
                })
            {
                return None;
            }
            (s.p2.0, s.p2.1 - 24.)
        } else {
            if !matches!(s.state, State::FullPrivilege { s: LineState::Full }) {
                return None;
            }
            point(d)
        };
        entrance(strokes, lines, target, from, new)
    }
}

// Redirect a straight approach, keeping the active borrowed state
// and its listeners. A skipped stretch may be gray.
fn entrance(
    strokes: &mut [PendingStroke],
    lines: &mut [(Point, Point)],
    t: &SingleDot,
    from: Point,
    skip_before_issue: bool,
) -> Option<()> {
    let next = *leg(t)?.last()?;
    let end = point(t);
    let (index, j) = one(strokes.iter().enumerate().filter_map(|(i, p)| {
        let PendingStroke::Arm(r) = p else {
            return None;
        };
        if r.hash != t.hash || r.decorative || (BranchId(r.branch as u32), r.arm) != next {
            return None;
        }
        let j = one(r
            .segments
            .iter()
            .enumerate()
            .filter_map(|(j, q)| (q.seg.p2 == end).then_some(j)))?;
        if !r.segments[..=j].iter().all(|q| {
            q.seg.p1.0 == end.0
                && q.seg.p2.0 == end.0
                && (matches!(
                    q.seg.state,
                    State::PartialPrivilege {
                        s: LineState::Full | LineState::Gray
                    }
                ) || skip_before_issue
                    && matches!(q.seg.state, State::FullPrivilege { s: LineState::Gray }))
        }) || !matches!(
            r.segments[j].seg.state,
            State::PartialPrivilege { s: LineState::Full }
        ) {
            return None;
        }
        Some((i, j))
    }))?;
    let PendingStroke::Arm(right) = &mut strokes[index] else {
        return None;
    };
    reroot(right, j, from, end, false, lines).then_some(())
}

pub(super) fn route(
    b: &SingleBody,
    dots: &[SingleDot],
    pair: (&SingleDot, &SingleDot),
    verdict: &Decision,
    store: Location,
    at: Point,
    strokes: &mut [PendingStroke],
    lines: &mut [(Point, Point)],
) -> Option<()> {
    let (d, t) = pair;
    entrance(strokes, lines, t, at, false)?;
    let replacement = Replacement {
        b,
        dots,
        guard: d,
        target: t,
        verdict,
        store,
    };
    for owner in dots.iter().filter(|p| {
        p.body == d.body
            && !p.dead
            && !p.exit_spur
            && p.hash != d.hash
            && leg(p) == leg(d)
            && p.row == d.row
    }) {
        replacement.lender(owner, strokes, lines);
    }
    Some(())
}
