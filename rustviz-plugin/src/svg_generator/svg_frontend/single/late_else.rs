//! A late binding can share one drawn lane for an entire branch.
//! Its value only arrives along the selected arm: the others leave.
use super::*;
use crate::facts::{draw_model::LaneSpan, table::Init};

pub(super) fn bypass<'a>(
    cc: &'a ColCtx<'_>,
    lane: &Leg,
    span: &LaneSpan,
    rows: std::ops::Range<usize>,
) -> Option<&'a str> {
    if !crate::text_oracle::v2::enabled() {
        return None;
    }
    let (&(inner, chosen), parent) = span.leg.0.split_last()?;
    let is_if = |key: &BranchId| {
        cc.body.branch_hirs.get(key).and_then(|hir| cc.body.branch_keywords.get(hir)) == Some(&"if")
    };
    // Drawn on the branch's own lane. (A loop around it, or any branch
    // the place doesn't divide at, has no lane of its own.)
    if !lane.0.iter().all(|arm| parent.contains(arm))
        || parent.iter().any(|arm| !lane.0.contains(arm) && cc.plan.get(&arm.0).is_some_and(|b| b.forks))
    {
        return None;
    }
    let nested = cc.plan.get(&inner)?;
    let yes = nested.arms.iter().find(|a| a.index == chosen)?;
    // (An `if` without `else` skips nothing.)
    let others: Vec<_> = nested.arms.iter().filter(|a| a.index != chosen).collect();
    let after = yes.rows?.1;
    let later: Vec<_> = others.iter().filter_map(|a| a.rows).filter(|r| r.0 >= after).collect();
    let first = later.iter().map(|r| r.0).min()?;
    let end = later.iter().map(|r| r.1).max()?;
    // (A match closes on a row of its own, below its last arm.)
    let last = if is_if(&inner) { end } else { nested.join.filter(|&j| j == end + 1).unwrap_or(end) };
    // Use the planner's selected leg for the entire stretch. A return
    // inside an arm which also falls through does not make it a bypass.
    if nested.forks
        || nested.parent.0 != parent
        || !others.iter().all(|no| {
            (no.returns || no.goes_to.is_some() || no.breaks_to.is_some())
                && no.leaves_branch()
                && no.entry.as_ref().is_none_or(|e| e.init == Init::Unassigned)
        })
        || yes.leaves_branch()
        || yes.entry.as_ref()?.init != Init::Unassigned
        || yes.exit.as_ref()?.init != Init::Own
        || rows.start < first
        || rows.end > last
        || span
            .pieces
            .iter()
            .any(|(r, leg, ..)| rows.contains(r) && leg != &span.leg)
    {
        return None;
    }
    // An arm can also produce a temporary for a let initializer. The
    // binding then stays out of scope until the whole initializer ends.
    // Require the assignment to this place on the selected leg itself.
    if cc.place.boundaries.iter().any(|b| {
        b.staged
            .is_some_and(|init| b.row <= rows.start && rows.start < init.row)
    }) || !cc.place.boundaries.iter().any(|b| {
        b.leg == span.leg && b.row <= first && b.staged.is_none() && b.effects.contains(&Fx::Init)
    }) {
        return None;
    }
    Some(cc.body.arm_labels.get(&inner)?.get(chosen)?.as_str())
}
