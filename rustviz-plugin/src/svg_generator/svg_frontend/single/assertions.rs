//! The message of a multi-line assertion can be the only drawn arm.
//! MIR on that arm cannot return. Skip it on the continuing route.
use super::*;

pub(super) fn returning(cc: &ColCtx<'_>, key: &BranchId) -> Option<(usize, usize, usize)> {
    if !crate::text_oracle::v2::enabled() || !cc.body.macro_branches.contains(key) {
        return None;
    }
    let b = cc.plan.get(key)?;
    if b.join.is_some() || !b.parent.0.is_empty() || !b.forks {
        return None;
    }
    let [fail, pass] = b.arms.as_slice() else {
        return None;
    };
    let (top, last) = fail.rows?;
    if top > last
        || b.fork? != top
        || pass.observed
        || pass.rows.is_some()
        || !fail.observed
        || !fail.nested.is_empty()
        || fail.rejoins
        || pass.rejoins
    {
        return None;
    }
    let mut failed = false;
    let mut after = None;
    for v in &cc.place.boundaries {
        let Some(at) = v.at else { continue };
        if (v.row > top || top == last && v.row == top)
            && v.row <= last
            && v.leg.0.contains(&(*key, fail.index))
            && (v.effects.contains(&Fx::Move) || v.effects.contains(&Fx::Borrow))
        {
            if !cc.body.never_returns.contains(&at.block) {
                return None;
            }
            failed = true
        }
        if v.row > last
            && v.leg.0.is_empty()
            && v.effects.contains(&Fx::Move)
            && !cc.body.never_returns.contains(&at.block)
        {
            after = Some(after.map_or(v.row, |x: usize| x.min(v.row)));
        }
    }
    let next = after?;
    (failed && next == last + 1).then_some((top, last, next))
}
