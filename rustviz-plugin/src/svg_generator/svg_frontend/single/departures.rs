//! One exit for each residual. Keep a later alternative on the
//! opposite side of an existing fork when its path would otherwise
//! cover another exit or a continuing arm.
use super::*;
use crate::facts::exits::ExitKind;
use crate::facts::draw_model::PlaceModel;

pub(super) fn separate(
    place: &PlaceModel,
    layout: &mut SiteLayout,
    occupied: &BTreeMap<u64, BTreeSet<i64>>,
) {
    let plan = &place.plan.branches;
    let stub = |l: &Leg| l.0.last().is_some_and(|(k, _)| plan.get(k).is_some_and(|b| b.why == crate::facts::draw_model::cells::EDGE_FORK));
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
        let mut crowded = false;
        for (l, a) in &place.plan.lanes {
            if leg == l || a.parent.as_ref() != Some(parent) {
                continue;
            }
            let Some(arm) = a.arm.as_ref() else { continue };
            let Some(&other) = layout.x.get(l) else {
                continue;
            };
            // (A failing part's stub is there down to its end.)
            let along = stub(l) && layout.fork.get(&arm.branch).is_some_and(|f| *f <= y) && layout.bottom.get(l).is_some_and(|b| y < *b);
            let beside = layout.fork.get(&arm.branch) == Some(&y);
            if !beside && !along {
                continue;
            }
            if !exits.contains(l) && a.spans.is_empty() {
                continue;
            }
            taken |= (other - target).abs() < 12.0;
            crowded |= x == other && !beside;
            duplicate |= x == other && (!exits.contains(l) || l < leg);
        }
        if duplicate && !taken {
            layout.x.insert(leg.clone(), target);
        } else if crowded {
            layout.x.insert(leg.clone(), (base + x) / 2.0);
        }
    }
    // An exit further down, `if n == 5 { return; }`: beside a failing
    // part's stub it takes the line's other side, or stays short of it.
    for leg in place.plan.lanes.keys() {
        let Some((key, _)) = leg.0.last() else { continue };
        let Some(b) = plan.get(key).filter(|b| b.why == crate::facts::draw_model::cells::EXIT_FORK) else { continue };
        let (Some(parent), Some(&x), Some(&y)) = (b.lane.as_ref(), layout.x.get(leg), layout.top.get(leg)) else { continue };
        let runs_by = |at: f64| place.plan.lanes.iter().any(|(l, a)| l != leg && a.parent.as_ref() == Some(parent)
            && layout.x.get(l).is_some_and(|other| (other - at).abs() < 12.0)
            && layout.top.get(l).is_some_and(|t| *t <= y) && layout.bottom.get(l).is_some_and(|b| y <= *b));
        let meets = place.plan.lanes.keys().any(|l| stub(l) && plan[&l.0[l.0.len() - 1].0].lane.as_ref() == Some(parent)
            && (layout.x_of(l) - x).abs() < 12.0
            && layout.top.get(l).is_some_and(|t| *t < y) && layout.bottom.get(l).is_some_and(|b| y < *b));
        if !meets { continue; }
        let base = layout.x_of(parent);
        let target = 2.0 * base - x;
        let free = target >= 16.0 && !runs_by(target)
            && !occupied.values().flatten().any(|u| (*u as f64 - target).abs() < 12.0);
        layout.x.insert(leg.clone(), if free { target } else { (base + x) / 2.0 });
    }
    // Exits on both sides of a failing part's fork: its stub leaves below
    // the mark that is on its own side.
    for l in place.plan.lanes.keys().filter(|l| stub(l)) {
        let Some(key) = l.0.last().map(|(k, _)| k) else { continue };
        let Some(fork) = layout.fork.get(key).copied() else { continue };
        let meets = exits.iter().any(|e| {
            let same = e.0.last().is_some_and(|(k, _)| layout.fork.get(k) == Some(&fork));
            same && (layout.x_of(e) - layout.x_of(l)).abs() < 12.0
        });
        if meets && layout.bottom.get(l).is_some_and(|b| fork + 12 + SLANT <= *b) {
            layout.stub_fork.insert(l.clone(), fork + 12);
            layout.top.insert(l.clone(), fork + 12 + SLANT);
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
            provenance: None,
        },
        is_jump: false,
        sites: (None, None),
    })
}
