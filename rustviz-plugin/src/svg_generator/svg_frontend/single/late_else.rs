//! A late binding can share one drawn lane for an entire else-if.
//! Its value only arrives along the selected inner arm.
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
    let &(outer, 1) = lane.0.last()? else {
        return None;
    };
    let (&(inner, 0), parent) = span.leg.0.split_last()? else {
        return None;
    };
    // (A loop around them has no lane of its own.)
    if parent.last() != Some(&(outer, 1)) || !lane.0.iter().all(|arm| parent.contains(arm)) {
        return None;
    }
    for key in [outer, inner] {
        let hir = cc.body.branch_hirs.get(&key)?;
        if cc.body.branch_keywords.get(hir) != Some(&"if") {
            return None;
        }
    }
    let nested = cc.plan.get(&inner)?;
    let [yes, no] = nested.arms.as_slice() else {
        return None;
    };
    let (first, last) = no.rows?;
    // Use the planner's selected leg for the entire stretch. A return
    // inside an arm which also falls through does not make it a bypass.
    if nested.forks
        || nested.parent.0 != parent
        || !(no.returns || no.goes_to.is_some() || no.breaks_to.is_some())
        || !no.leaves_branch()
        || yes.entry.as_ref()?.init != Init::Unassigned
        || yes.exit.as_ref()?.init != Init::Own
        || no.entry.as_ref()?.init != Init::Unassigned
        || yes.rows?.1 != first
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
    Some(cc.body.arm_labels.get(&inner)?.first()?.as_str())
}
