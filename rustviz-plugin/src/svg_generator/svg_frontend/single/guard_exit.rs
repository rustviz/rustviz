//! A guard can leave through `?` before the attempted pattern commits.
//! The exit and the commit have distinct legs on the same display row.
//! The nested release identifies the guard arm the residual leaves.
use super::*;
use crate::facts::exits::ExitKind;
use crate::facts::draw_model::PlaceModel;

pub(super) struct Port {
    branch: BranchId,
    start: f64,
    pub(super) guard: Leg,
    exit: Leg,
    path: Leg,
    release: Location,
}

fn one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let v = values.next()?;
    values.next().is_none().then_some(v)
}

impl Port {
    pub(super) fn fork_x(&self, key: &BranchId) -> Option<f64> {
        (*key == self.branch).then_some(self.start)
    }
    pub(super) fn release_on(&self, b: &ModelBoundary) -> Option<Leg> {
        (b.at == Some(self.release) && b.leg == self.path && b.effects.contains(&Fx::BorrowEnd))
            .then(|| self.exit.clone())
    }
}

// Match both projections of the same written exit. The short leg
// identifies the final cleanup, the longer leg retains the guard that
// led into the attempt. Neither the line number nor a dot collision
// is evidence for the direction in which ownership flows.
pub(super) fn place(
    body: &SingleBody,
    place: &PlaceModel,
    layout: &mut SiteLayout,
    occupied: &BTreeMap<u64, BTreeSet<i64>>,
) -> Option<Port> {
    if !crate::text_oracle::v2::enabled() || body.guard_arm.is_empty() {
        return None;
    }
    let bs = &place.boundaries;
    let plan = &place.plan.branches;
    let scoped = one(bs.iter().filter(|b| {
        b.effects.contains(&Fx::ScopeEnd)
            && b.leg.0.len() == 2
            && b.route
                .as_ref()
                .is_some_and(|r| r.leaves_fn && r.kind == Some(ExitKind::Try))
    }))?;
    let route = scoped.route.as_ref()?;
    let row = scoped.row;
    let [(outer, which), (branch, index)] = scoped.leg.0.as_slice() else {
        return None;
    };
    let guard = Leg(vec![(*outer, *which)]);
    let exit = Leg(vec![(*branch, *index)]);
    let from = plan.get(outer)?;
    let child = plan.get(branch)?;
    if !from.divides()
        || !child.divides()
        || child.join.is_some()
        || child.fork != Some(row)
        || !from.lane.as_ref()?.is_empty()
        || !child.lane.as_ref()?.is_empty()
        || !from.fork.is_some_and(|r| r < row)
        || !from.join.is_some_and(|r| r > row)
    {
        return None;
    }
    let arm = child.arms.iter().find(|a| a.index == *index)?;
    if !arm.legs.contains(&exit)
        || !arm.legs.contains(&scoped.leg)
        || arm.exit_row() != Some(row)
        || !arm.leaves_branch()
        || !arm.nested.is_empty()
        || !place.plan.lanes.get(&exit)?.spans.is_empty()
    {
        return None;
    }
    let site = route.site?;
    if site.from_expansion() || site.is_dummy() || route.written.is_none() {
        return None;
    }
    one(bs
        .iter()
        .filter(|b| b.row == row && b.leg == exit && b.route.as_ref() == Some(route)))?;
    one(bs
        .iter()
        .filter(|b| b.row == row && b.leg == exit && b.effects.contains(&Fx::Drop)))?;
    let release = one(bs
        .iter()
        .filter(|b| b.row == row && b.leg == scoped.leg && b.effects.contains(&Fx::BorrowEnd)))?;
    if release.effects.len() != 1 || release.loans.len() != 1 {
        return None;
    }
    // Require an ordinary guard with exactly one rejection edge.
    // An explicit borrow dot, or a short circuit within the guard,
    // needs its own placement before the guard can be split.
    if bs
        .iter()
        .any(|b| b.effects.contains(&Fx::Borrow) && !b.loans.is_disjoint(&release.loans))
    {
        return None;
    }
    let other = one(bs.iter().filter(|b| {
        b.effects.contains(&Fx::BorrowEnd)
            && !b.loans.is_disjoint(&release.loans)
            && b.leg != guard
            && b.leg != scoped.leg
    }))?;
    let [(rejected, _)] = other.leg.0.as_slice() else {
        return None;
    };
    if rejected != outer || other.row != row || body.condition_parts.contains_key(&other.at?) {
        return None;
    }
    let end = release.at?;
    let success = one(bs.iter().filter(|b| {
        b.row == row
            && b.leg == guard
            && b.effects.contains(&Fx::BorrowEnd)
            && b.loans == release.loans
    }))?;
    let take = one(bs
        .iter()
        .filter(|b| b.row == row && b.leg == guard && b.effects.contains(&Fx::Move)))?;
    if [end, other.at?, success.at?, take.at?]
        .iter()
        .any(|p| body.guard_arm.get(p) != Some(&(*outer, *which)))
    {
        return None;
    }

    // Start at the attempted arm above the move. The residual ends
    // beside the commit, one lane farther out. Leave a gap between
    // the two radius-five dots on the continuing arm.
    let y = *layout.fork.get(branch)?;
    let x = *layout.x.get(&guard)?;
    let dx = x - layout.x_of(&Leg::default());
    let target = x + dx.signum() * layout::BRANCH_WEIGHT as f64;
    let fork = y - 12;
    if dx == 0.
        || layout.x.get(&exit) != Some(&x)
        || target < 16.
        || *layout.top.get(&guard)? > fork - 6
        || *layout.bottom.get(&guard)? < y
        || *layout.top.get(&exit)? != y + SLANT
        || layout.x.values().any(|u| (*u - target).abs() < 12.)
        || occupied
            .values()
            .flatten()
            .any(|u| (*u as f64 - target).abs() < 12.)
    {
        return None;
    }
    layout.x.insert(exit.clone(), target);
    layout.top.insert(exit.clone(), y);
    layout.fork.insert(*branch, fork);
    Some(Port {
        branch: *branch,
        start: x,
        guard,
        exit,
        path: scoped.leg.clone(),
        release: end,
    })
}
