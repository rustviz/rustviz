//! One exit for each residual. Keep a later alternative on the
//! opposite side of an existing fork when its path would otherwise
//! cover another exit or a continuing arm.
use super::*;
use crate::facts::draw_model::{ExitKind, PlaceModel};

pub(super) fn separate(
    place: &PlaceModel,
    layout: &mut SiteLayout,
    occupied: &BTreeMap<u64, BTreeSet<i64>>,
) {
    let plan = &place.plan.branches;
    let mut exits = BTreeSet::new();
    for b in &place.boundaries {
        if !b
            .route
            .as_ref()
            .is_some_and(|r| r.leaves_fn && r.kind == Some(ExitKind::Try))
        {
            continue;
        }
        let leg = lane_of(plan, &b.leg, b.row, true);
        let Some(&(id, _)) = leg.0.last() else {
            continue;
        };
        if plan
            .get(&id)
            .is_some_and(|a| a.divides() && a.join.is_none() && a.fork == Some(b.row))
            && layout.open.contains(&leg)
            && place
                .plan
                .lanes
                .get(&leg)
                .is_some_and(|l| l.spans.is_empty())
        {
            exits.insert(leg);
        }
    }
    for leg in &exits {
        let Some(&(key, _)) = leg.0.last() else {
            continue;
        };
        let Some(&x) = layout.x.get(leg) else {
            continue;
        };
        let Some(&y) = layout.fork.get(&key) else {
            continue;
        };
        let Some(parent) = plan[&key].lane.as_ref() else {
            continue;
        };
        let base = layout.x_of(parent);
        let target = 2.0 * base - x;
        if target < 16.0
            || target == x
            || occupied
                .values()
                .flatten()
                .any(|u| (*u as f64 - target).abs() < 12.0)
        {
            continue;
        }
        let mut taken = false;
        let mut duplicate = false;
        for (l, a) in &place.plan.lanes {
            if leg == l || a.parent.as_ref() != Some(parent) {
                continue;
            }
            let Some(arm) = a.arm.as_ref() else { continue };
            let Some(&other) = layout.x.get(l) else {
                continue;
            };
            if layout.fork.get(&arm.branch) != Some(&y) {
                continue;
            }
            if !exits.contains(l) && a.spans.is_empty() {
                continue;
            }
            taken |= (other - target).abs() < 12.0;
            duplicate |= x == other && (!exits.contains(l) || l < leg);
        }
        if duplicate && !taken {
            layout.x.insert(leg.clone(), target);
        }
    }
}

/// A while-let test can drop its temporary on failure, with a
/// second fork on the same trunk handling return, break or another
/// iteration. Only failure skips the entire body. Follow the true
/// edge to that next fork, stopping before any of its effects.
pub(super) fn entered_body(
    cc: &ColCtx<'_>,
    anchors: &SiteLayout,
    at: &BTreeMap<(Leg, usize), DotEntry>,
    key: &BranchId,
    state: &Permission,
    row: &impl Fn(usize) -> Option<(usize, i64)>,
) -> Option<PendingArmSeg> {
    if !cc.body.model.while_tests.contains(key) {
        return None;
    }
    let branch = cc.plan.get(key)?;
    let (fork, join) = (branch.fork?, branch.join?);
    let parent = branch.lane.as_ref()?;
    let lane = arm_lane(parent, key, 0);
    let skip = arm_lane(parent, key, 1);
    let place = cc.place;
    if branch.arms.len() != 2
        || !branch
            .arms
            .iter()
            .all(|a| a.rows.is_none() && a.entry.as_ref() == Some(state))
        || at
            .range((lane.clone(), fork)..=(lane, join))
            .next()
            .is_some()
        || !place
            .boundaries
            .iter()
            .any(|b| b.row == join && b.leg == skip && b.effects.contains(&Fx::TempDrop))
    {
        return None;
    }
    let (start, k) = cc
        .forked
        .iter()
        .filter_map(|k| {
            let other = &cc.plan[*k];
            let start = other.fork?;
            (other.lane == branch.lane
                && other.join == Some(join)
                && fork < start
                && start < join
                && other.arms.iter().all(|t| t.entry.as_ref() == Some(state))
                && at
                    .get(&(parent.clone(), start))
                    .is_some_and(|e| e.marks.contains(&(false, **k))))
            .then_some((start, *k))
        })
        .min()?;
    let x = anchors.x_of(parent);
    let start_y = *anchors.fork.get(key)?;
    let end = *anchors.fork.get(k)?;
    if end <= start_y
        || place
            .boundaries
            .iter()
            .any(|b| b.row > fork && b.row < start && !b.effects.is_empty())
    {
        return None;
    }
    Some(PendingArmSeg {
        seg: layout::BranchSeg {
            p1: (x, start_y as f64),
            p2: (x, end as f64),
            paint_only: true,
            state: state_of(cc.rap, state),
            title: String::new(),
            inactive_arm: None,
            own_row: true,
            rows: (row(fork)?.0, row(start)?.0),
            provenance: String::new(),
        },
        is_jump: false,
        sites: (None, None),
    })
}
