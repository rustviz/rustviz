//! Named stages for `lane_plan`: builds per-lane continuous spans from per-leg
//! observations, branches, boundaries, loops, and dead-code sets.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RunKind {
    Step,
    Jump,
    Entry,
    Exit,
    Latch,
    Over,
    Break,
}

struct Run<'a> {
    leg: &'a Leg,
    kind: RunKind,
    from: usize,
    to: usize,
    state: Permission,
    sites: RowSites,
}

type BreakJump = (Leg, usize, usize, Permission, Leg, RowSites);
type RowWinner = (Permission, Leg, RowSites);

/// Shared read-only inputs passed across `lane_plan` stages.
struct LanePlanCtx<'a> {
    per_leg: &'a BTreeMap<Leg, Vec<Observation>>,
    join_sites: &'a BTreeMap<BranchId, BTreeSet<SiteId>>,
    exit_sites: &'a BTreeSet<SiteId>,
    after_loop_sites: &'a BTreeSet<SiteId>,
    dead_sites: &'a BTreeSet<SiteId>,
    dead_rows: &'a BTreeSet<usize>,
    run_rows: &'a BTreeSet<usize>,
    branches: &'a BTreeMap<BranchId, PlaceBranch>,
    boundaries: &'a [ModelBoundary],
    carried: &'a BTreeMap<Leg, Vec<Carried>>,
    loop_body: &'a BTreeMap<BranchId, (usize, usize)>,
    loops: &'a [LoopSpan],
    stops: &'a BTreeSet<usize>,
    merge_sites: &'a BTreeSet<SiteId>,
    site_loans: &'a BTreeMap<SiteId, BTreeSet<(usize, bool)>>,
    lanes_of: &'a [(BranchId, Leg)],
    /// Whether the place outlives the loop or block ending at a row, left
    /// at an observation.
    past: &'a dyn Fn(&Observation, usize) -> bool,
    dropped_at: &'a dyn Fn(&Observation, usize) -> Option<SiteId>,
    while_tests: &'a BTreeSet<BranchId>,
}

/// Output of stage 4 (`resolve_lane_rows`): per-lane winning row states and the
/// run index that won each `(lane, row)`.
struct LaneRowResolution {
    rows: BTreeMap<Leg, BTreeMap<usize, RowWinner>>,
    held_by_run: BTreeMap<(Leg, usize), usize>,
}

/// Whether a `break` or `continue` at `o` out of the loop or block ending
/// at `end` takes the place's value on with it: held in `state` there, by a
/// place that exists past that. (Not the rest of one a part was moved out
/// of: that part goes on, this place's line ends.)
fn goes_on(ctx: &LanePlanCtx<'_>, o: &Observation, end: usize, state: &Permission) -> bool {
    live_value(state) && state.init != Init::Partly && !state.partial && (ctx.past)(o, end)
}

fn extends(l: &Leg, leg: &Leg) -> bool {
    let (mine, theirs) = (leg_arm_list(leg), leg_arm_list(l));
    theirs.len() > mine.len() && mine.iter().all(|a| theirs.contains(a))
}

fn ancestors(leg: &Leg) -> Vec<Leg> {
    let arms = leg_arm_list(leg);
    (0..arms.len()).rev().map(|n| Leg(arms[..n].to_vec())).collect()
}

fn arm_of(branches: &BTreeMap<BranchId, PlaceBranch>, leg: &Leg) -> Option<PlaceArm> {
    leg_arm_list(leg)
        .last()
        .and_then(|(key, index)| branches.get(key)?.arms.iter().find(|a| a.index == *index).cloned())
}

/// The arm a leg's path leaves by, at the exit written on `row`: its last
/// arm. (Else the arm that exit is written in: an arm of an earlier `if`
/// or guard whose other paths all leave stays on the leg, and can be
/// listed after it.)
fn leaving_arm(branches: &BTreeMap<BranchId, PlaceBranch>, leg: &Leg, row: usize) -> Option<PlaceArm> {
    arm_of(branches, leg).filter(PlaceArm::leaves_branch).or_else(|| leg_arm_list(leg).iter()
        .filter(|_| crate::text_oracle::v2::enabled())
        .filter_map(|(key, index)| branches.get(key)?.arms.iter().find(|a| a.index == *index))
        .find(|a| a.leaves_branch() && a.exits.contains(&row)).cloned())
}

/// Stage 1 of `lane_plan`: assigns each dividing branch its parent lane (outer
/// branches first) from `branches` and emits optional `RV3_LANE_DEBUG` traces.
fn assign_branch_lanes(
    per_leg: &BTreeMap<Leg, Vec<Observation>>,
    dead_sites: &BTreeSet<SiteId>,
    dead_rows: &BTreeSet<usize>,
    branches: &mut BTreeMap<BranchId, PlaceBranch>,
    boundaries: &[ModelBoundary],
) -> Vec<(BranchId, Leg)> {
    // Each dividing branch's lane: its parent leg's lane at the fork (the
    // arms of the branches it forks before the join of), outer branches
    // first.
    let mut order: Vec<BranchId> = branches.iter().filter(|(_, b)| b.forks).map(|(key, _)| key.clone()).collect();
    order.sort_by_key(|key| (leg_arm_list(&branches[key].parent).len(), key.clone()));
    let mut lanes_of: Vec<(BranchId, Leg)> = Vec::new();
    for key in order {
        let b = &branches[&key];
        let at = b.fork.unwrap_or(0);
        let mut lane = Leg::default();
        for (c, i) in leg_arm_list(&b.parent) {
            if branches.get(&c).is_some_and(|pc| pc.forks && pc.lane.as_ref() == Some(&lane)
                && pc.fork.is_none_or(|f| f <= at) && pc.join.is_none_or(|j| at < j)
                // (geo7a2: an exit fork's arm that goes on is on the lane
                // the exit fork leaves.)
                && (!cells::stub_fork(pc.why) || pc.arms.iter().any(|a| a.index == i && a.exit_stub))) {
                lane = arm_lane(&lane, &c, i);
            }
        }
        if let Some(b) = branches.get_mut(&key) { b.lane = Some(lane.clone()); }
        lanes_of.push((key, lane));
    }
    if debug().lane {
        let st = |p: &Option<Permission>| p.as_ref().map_or("-".to_string(), |p| format!("{}{}{}{}{}", p.init, if p.partial { "P" } else { "" }, if p.shared { "S" } else { "" }, if p.mutable { "M" } else { "" },
            match p.reference_live { Some(true) => "+", Some(false) => "~", None => "" }));
        for (leg, points) in per_leg {
            eprintln!("RV3_LEG [{leg}] {}", points.iter().map(|o| format!("{}@{}={}", o.site.0, o.row, st(&o.state))).collect::<Vec<_>>().join(" "));
        }
        for b in boundaries {
            eprintln!("RV3_BOUNDARY [{}] row {} {:?} {:?} {} sites {:?} route {:?}", b.leg, b.row, b.selection, b.effects, b.structure, b.sites.iter().map(|s| s.0).collect::<Vec<_>>(),
                b.route.as_ref().map(|r| (r.kind, r.leaves_fn, r.site.map(|s| s.from_expansion()))));
        }
        eprintln!("RV3_DEAD sites {:?} rows {:?}", dead_sites.iter().map(|s| s.0).collect::<Vec<_>>(), dead_rows);
        for (k, b) in branches.iter() {
            eprintln!("RV3_BRANCH {k} forks {} ({}) fork {:?} join {:?} cjoin {:?} lane {:?} arms {:?}", b.forks, b.why, b.fork, b.join, b.compiler_join, b.lane,
                b.arms.iter().map(|a| (a.index, a.rows, a.exit_row(), a.leaves_branch(), a.breaks_to)).collect::<Vec<_>>());
        }
    }
    lanes_of
}

/// Stage 2 of `lane_plan`: normalizes per-leg observations by trimming unmarked
/// reference-dead tails (geoR/D30.2) and bridging transient same-row unassigned
/// temporary gaps (t5b/K03) from `per_leg`, `branches`, and `boundaries`.
fn normalize_leg_observations(
    per_leg: &BTreeMap<Leg, Vec<Observation>>,
    branches: &BTreeMap<BranchId, PlaceBranch>,
    boundaries: &[ModelBoundary],
) -> BTreeMap<Leg, Vec<Observation>> {
    // geoR (M2, D30.2): a reference's line ends at its last use on the path
    // where it is used. Where a leg's reference goes from live to dead on a
    // row with no drawn mark of the leg's (a parameter never used, dead
    // from its first point; an end the renderer says nothing of, D12, is
    // trimmed there, `single.rs`), the path never uses it from
    // its last drawn site on: it is dead there on this path, so no stroke
    // runs past the last use. (rustc's liveness is a may-property: live at
    // the fork because the other arm uses it.)
    // (Not across a branch nested in the leg, whose arms carry the live
    // reference in between: the change is on those arms, drawn there.)
    let nested_between = |leg: &Leg, a: usize, b: usize| {
        let mine = leg_arm_list(leg);
        per_leg.iter().any(|(l, ps)| {
            let theirs = leg_arm_list(l);
            theirs.len() > mine.len() && mine.iter().all(|x| theirs.contains(x))
                && ps.iter().any(|o| o.row >= a && o.row <= b && o.state.as_ref().is_some_and(|s| s.reference_live == Some(true)))
        })
    };
    let mut per_leg_owned = per_leg.clone();
    for (leg, points) in per_leg_owned.iter_mut() {
        let drawn_at = |row: usize| boundaries.iter().any(|b| b.leg == *leg && b.row == row && painted(b, branches));
        for i in 1..points.len() {
            let (Some(was), Some(now)) = (points[i - 1].state.clone(), points[i].state.clone()) else { continue };
            let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
            if was.reference_live != Some(true) || now.reference_live != Some(false) || unlived(&was) != unlived(&now) { continue; }
            let row = points[i].row;
            if drawn_at(row) || nested_between(leg, points[i - 1].row, row) { continue; }
            let mut j = i;
            while j > 0 && points[j - 1].state.as_ref() == Some(&was) && !(points[j - 1].row < row && drawn_at(points[j - 1].row))
                && !(j < i && nested_between(leg, points[j - 1].row, points[j].row)) {
                if let Some(s) = points[j - 1].state.as_mut() { s.reference_live = Some(false); }
                j -= 1;
            }
        }
    }
    // (t5b, K03: a value that vanishes between two points holding the same
    // state, on one row, with no drawn mark of the leg's at the points in
    // between or where it comes back: MIR moving a staged arm value from one temporary
    // to another, `_7 = copy _8; StorageDead(_8); _5 = &(*_7)`. Nothing
    // happens to the place there; the run goes on in that state.)
    for (leg, points) in per_leg_owned.iter_mut() {
        let painted_at = |site: SiteId| boundaries.iter().any(|b| b.leg == *leg && b.sites.contains(&site) && painted(b, branches));
        let mut i = 1;
        while i < points.len() {
            let Some(held) = points[i - 1].state.clone().filter(Permission::has_value) else { i += 1; continue };
            let mut j = i;
            // (Unassigned, a slot not yet holding the value: a move out is
            // the leg's own effect, never filled.)
            while j < points.len() && points[j].state.as_ref().is_some_and(|s| s.init == Init::Unassigned) { j += 1; }
            // (On one row: a value missing over rows is missing there.)
            if j > i && j < points.len() && points[j].state.as_ref() == Some(&held) && points[i..=j].iter().all(|o| o.row == points[j].row)
                && !points[i..=j].iter().any(|o| painted_at(o.site)) {
                for o in &mut points[i..j] { o.state = Some(held.clone()); }
            }
            i = j.max(i + 1);
        }
    }
    per_leg_owned
}

/// Whether the value a path takes from row `a` to the end of its loop on row
/// `end` is its alone: `loop { if c { t = ..; break; } .. }`. The rows between
/// run without it. (An initializer's value waits on the binding's own line.)
fn only_here(ctx: &LanePlanCtx<'_>, leg: &Leg, a: usize, end: usize) -> bool {
    crate::text_oracle::v2::enabled()
        && !ctx.per_leg.iter().any(|(l, ps)| l != leg && ps.iter()
            .any(|o| a < o.row && o.row < end && o.state.as_ref().is_some_and(live_value)))
        && !ctx.boundaries.iter().any(|x| x.staged.is_some_and(|init| x.row <= a && init.row == end))
}

/// Stage 3a of `lane_plan`: collects consecutive-observation `Step` and `Over`
/// runs (and loop-exit `break_jumps`) along a single `leg` from `points` and `ctx`.
fn collect_leg_step_runs<'a>(
    ctx: &LanePlanCtx<'a>,
    leg: &'a Leg,
    points: &[Observation],
    forked_at: usize,
    runs: &mut Vec<Run<'a>>,
    break_jumps: &mut Vec<BreakJump>,
) {
    let per_leg = ctx.per_leg;
    let branches = ctx.branches;
    let boundaries = ctx.boundaries;
    let loops = ctx.loops;
    for (index, pair) in points.windows(2).enumerate() {
        let (o, p) = (&pair[0], &pair[1]);
        let (a, b) = (o.row, p.row);
        let (Some(state), Some(arrives)) = (o.state.as_ref(), p.state.as_ref()) else { continue };
        if a >= b { continue; }
        // (D15: an edge between the path that runs and a row that never
        // runs is no edge either path takes: the runtime path's is its
        // jump below, the checked path's runs between its own rows.)
        let (dead_from, dead_to) = (ctx.dead_sites.contains(&o.site), ctx.dead_sites.contains(&p.site));
        if dead_from != dead_to { continue; }
        // (A reference dead at one point and live at the next is dead
        // only on a path that ends: see the live-again rule below.)
        let live_again = state.reference_live == Some(false) && arrives.reference_live == Some(true)
            && Permission { reference_live: None, ..state.clone() } == Permission { reference_live: None, ..arrives.clone() };
        // (A loan that ends on the row, a `ref` binding never used, has
        // its end on the leg's boundary there (the place's own, or a
        // field's whose loan restricts it) while the leg's next point
        // is the first to show it: the change is that end's, and the
        // leg goes on from the row in the state it arrives with. Only
        // a loan's end: the place holds the same value, unlent.)
        let unlent = |p: &Permission| Permission { shared: false, mutable: false, ..p.clone() };
        // (rowplan: or the end of a loan on the edge into this arm, on
        // its branch's fork row, which the leg the branch leaves carries
        // (`BorrowEnd@bb20[0]~bb21[0]`, the switch edge into a `match`
        // arm whose holder isn't used there): the fork's mark states it.)
        let arm_fork = leg_arm_list(leg).last().and_then(|(k, _)| branches.get(k)?.split);
        let parent = ancestors(leg).into_iter().next();
        let ended_here = arrives != state && unlent(state) == unlent(arrives) && !arrives.shared && !arrives.mutable
            && boundaries.iter().any(|x| x.row == a && (x.leg == *leg && (x.selection.is_dot()
                || x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd)))
                || parent.as_ref() == Some(&x.leg) && arm_fork == Some(a)
                    && x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd))));
        // (rowplan: a branch nested in the leg that forks on the
        // arriving point's own row, after the merge: its arms' points
        // there come after the merge, which is this edge's.)
        let forks_at = |l: &Leg, row: usize| leg_arm_list(l).get(leg_arm_list(leg).len())
            .and_then(|(k, _)| branches.get(k)?.split) == Some(row);
        // (A state that arrives possibly without its value from one that
        // surely had it, or surely hadn't, with nothing of the leg's own
        // between: only a CFG merge makes a place "maybe" initialized (a
        // path that moved or never assigned it meets one that has it, a
        // checked-only one included), and the merge is the next thing
        // this leg reaches.
        // Usability follows the borrow checker (Q5): from the leg's last
        // point on, the run shows the merged state, and its first site
        // is the merge (`merge` rule; the merge's mark states it).)
        let merges = arrives != state && arrives.init == Init::Maybe && state.init != Init::Maybe
            && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b && !(o.row == b && forks_at(l, b))))
            && !boundaries.iter().any(|x| matches!(x.structure, "fork" | "join") && x.row >= a && x.row < b)
            && !loops.iter().any(|lp| lp.head <= b && lp.end >= a)
            // (geoM: a break target that is a join site of its own: the
            // merged state starts at its mark, not before it.)
            && !ctx.merge_sites.contains(&p.site);
        // (geoM: the edge into a break target that is a join of its own
        // carries the arriving route's state up to the join's mark.)
        let into_merge = ctx.merge_sites.contains(&p.site);
        // (geoX: a `break`'s edge to its target's row, the leg's next
        // point, where the paths that leave meet: it carries the state
        // the `break` leaves with up to the merge's mark, the loop's
        // exit row of one whose every path leaves before its latch.)
        // (Not an arm that rejoins a `while` test's join: its edge into
        // that join is its `Exit`.)
        let into_target = arm_of(branches, leg).is_some_and(|arm| arm.exits.contains(&a) && arm.breaks_to == Some(b) && !arm.rejoins);
        // (geoX: a join on the leg's own row the state changes after, to
        // one that may have no value, the borrow checker's merge with a
        // path that never runs: its mark states it, and the run from it
        // holds the merged state.)
        let joined_here = arrives.init == Init::Maybe && state.init != Init::Maybe
            && boundaries.iter().any(|x| x.leg == *leg && x.row == a && x.structure == "join")
            && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b));
        // (t5b, K41: a loan that arrives on the leg's next point with
        // nothing of the leg's own between, one that only borrowck's
        // imaginary edges make: an or-pattern's alternative that never
        // runs, `(ref x, _) | (_, ref x)`, borrows t.1 as the borrow
        // checker sees it (E0502 on `t.1.push_str` while x is live).)
        let none = BTreeSet::new();
        let (had, has) = (ctx.site_loans.get(&o.site).unwrap_or(&none), ctx.site_loans.get(&p.site).unwrap_or(&none));
        let mine = leg_arm_list(leg);
        let met = |l: &Leg, ps: &[Observation]| l != leg && !leg_arm_list(l).iter().all(|x| mine.contains(x))
            && !ps.iter().any(|o2| o2.row > a && o2.row <= b);
        let keeps = |o2: &Observation, loan: usize| ctx.site_loans.get(&o2.site).is_some_and(|ls| ls.iter().any(|(l2, _)| *l2 == loan));
        let ended_between = |from: usize| boundaries.iter().any(|x| x.leg == *leg
            && x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd))
            && x.sites.iter().any(|site| points[from..=index].iter().any(|o2| o2.site == *site)));
        let made_before = |loan: usize| per_leg.iter().filter(|(l, ps)| met(l, ps)).flat_map(|(_, ps)| ps)
            .filter(|o2| keeps(o2, loan)).map(|o2| o2.row).min().is_some_and(|r| r <= a)
            || points[..index].iter().rposition(|o2| o2.row == a && keeps(o2, loan)).is_some_and(|j| !ended_between(j));
        let before_o: BTreeSet<SiteId> = points[..=index].iter().map(|o2| o2.site).collect();
        let new_loans: Vec<&(usize, bool)> = has.iter().filter(|x| !had.contains(x)).collect();
        let checked_loan = arrives != state && !new_loans.is_empty() && new_loans.iter().all(|&&(loan, runs)| !runs || made_before(loan))
            && unlent(state) == unlent(arrives)
            && !boundaries.iter().any(|x| matches!(x.structure, "fork" | "join") && x.row > a && x.row < b)
            && !loops.iter().any(|lp| lp.head <= b && lp.end >= a)
            && !ctx.merge_sites.contains(&p.site)
            && !boundaries.iter().any(|x| x.leg == *leg && x.row >= a && x.row <= b && x.effects.contains(&EffectKind::Borrow)
                && !x.sites.iter().any(|site| before_o.contains(site)))
            && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b));
        if arrives != state && !live_again && !ended_here && !merges && !into_merge && !into_target && !joined_here && !checked_loan { continue; }
        // (The reference ends on another way out of the row, `!r.is_empty()
        // || { s.push('x'); true }`: this way goes on with it. One nothing
        // uses has no such end. One that gets a new value on the way is live
        // again by that: the old value's line stops at its last use.)
        let has = |x: &ModelBoundary, kinds: &[EffectKind]| x.effects.iter().any(|e| kinds.contains(e));
        let goes_on_live = live_again && crate::text_oracle::v2::enabled()
            && boundaries.iter().any(|x| has(x, &[EffectKind::Borrow, EffectKind::Copy, EffectKind::Move, EffectKind::ValueTransfer]))
            && !boundaries.iter().any(|x| x.row > a && x.row <= b && has(x, &[EffectKind::Init, EffectKind::Repoint]));
        let state = if ended_here || merges || joined_here || checked_loan || goes_on_live { arrives } else { state };
        // (Across a branch the leg's path enters from here: one whose
        // fork is at or after this site's row and whose arms the leg's
        // own paths nest in. Not an edge that starts inside one, a
        // `break`'s path going on past the loop.)
        let over = branches.values().any(|br| (br.parent == *leg || extends(&br.parent, leg))
            && br.split.is_some_and(|f| a <= f && f < b) && br.join.is_none_or(|j| j > a))
            && per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row < b));
        let rule = if dead_from { "checked" } else if ended_here { "loan_end" } else if merges { "merge" } else if over { "over" } else { "observed" };
        // geoM (M1): a route that leaves a loop from inside its body (a
        // `break`'s path, past the loop to its next observation), on a
        // lane whose rows in the loop another route's pass is drawn on:
        // drawn beside the code it skips, from where it leaves to the
        // loop's exit row (a jump), where the exits meet (the join's
        // mark), and on from there.
        // (Or right on that row, for a value only this path has.)
        let exit_of = loops.iter().filter(|lp| lp.ends && lp.goes_round && lp.head <= a && a < lp.end && (b > lp.end || b == lp.end && only_here(ctx, leg, a, b)))
            .min_by_key(|lp| lp.end - lp.head).copied();
        let lane_here = lane_of(branches, leg, a, true);
        let shared_rows = exit_of.is_some_and(|lp| per_leg.iter().any(|(l, ps)| l != leg && ps.iter()
            .any(|o2| o2.row > a && o2.row < lp.end && lane_of(branches, l, o2.row, true) == lane_here)));
        let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
        let differs = exit_of.is_some_and(|lp| per_leg.iter().filter(|(l, _)| *l != leg)
            .flat_map(|(l, ps)| { let lane_here = &lane_here; ps.iter().filter(move |o2| o2.row > a && o2.row <= lp.end && lane_of(branches, l, o2.row, true) == *lane_here) })
            .max_by_key(|o2| o2.row).is_some_and(|o2| o2.state.as_ref().is_none_or(|s2| unlived(s2) != unlived(state))));
        let for_head = |lp: &LoopSpan| ctx.loop_body.keys().any(|k| branches.get(k).and_then(|b| b.fork) == Some(lp.head));
        let leaves_here = exit_of.is_some_and(|lp| a == lp.head && !for_head(&lp) || a != lp.head && branches.values().any(|b| b.arms.iter().any(|arm| arm.exits.contains(&a))));
        if let Some(lp) = exit_of.filter(|_| shared_rows && differs && leaves_here && !dead_from && live_value(state) && live_value(arrives)) {
            break_jumps.push((lane_here, a, lp.end, state.clone(), leg.clone(), RowSites { from: Some(o.site), to: Some(p.site), rule: "loop_exit" }));
            if lp.end < b {
                runs.push(Run { leg, kind: RunKind::Step, from: lp.end, to: b, state: state.clone(),
                    sites: RowSites { from: Some(o.site), to: Some(p.site), rule: "loop_exit" } });
            }
            continue;
        }
        // (A `break` whose arm is the only way past its target, the other
        // paths returning: its leg goes on there. The rows in between are
        // the other paths'. Where the last of them holds nothing any more,
        // the lane is free again and the leg's own line takes it.)
        let out_to = leaving_arm(branches, leg, a).filter(|arm| crate::text_oracle::v2::enabled() && arm.exits.contains(&a))
            .and_then(|arm| arm.breaks_to).filter(|&end| a < end && end <= b && lane_here != lane_of(branches, leg, end, true)
                && per_leg.iter().filter(|(l, _)| !extends(l, leg) && *l != leg)
                    .flat_map(|(l, ps)| ps.iter().filter(move |o2| o2.row > a && o2.row < end
                        && lane_of(branches, l, o2.row, true) == lane_of(branches, leg, end, true)))
                    .max_by_key(|o2| o2.row).is_none_or(|o2| o2.state.as_ref().is_some_and(live_value)));
        // (What is left of a value a part was moved out of has a line past the
        // target all the same: this path is the one that leads to it.)
        let rest = |end: usize| state == arrives && end < b && live_value(state) && (ctx.past)(o, end);
        if let Some(end) = out_to.filter(|&end| !dead_from && (goes_on(ctx, o, end, state) || rest(end)) && live_value(arrives)) {
            break_jumps.push((lane_here, a, end, state.clone(), leg.clone(), RowSites { from: Some(o.site), to: Some(p.site), rule: "break_port" }));
            if end < b {
                runs.push(Run { leg, kind: RunKind::Step, from: end, to: b, state: state.clone(),
                    sites: RowSites { from: Some(o.site), to: Some(p.site), rule: "break" } });
            }
            continue;
        }
        // (No path runs beside a fork every arm of which leaves: the leg
        // goes on where the first `break` among them lands, and those
        // arms' own lines reach it there.)
        let parted = branches.values().filter(|br| crate::text_oracle::v2::enabled() && arrives == state
            && br.parent == *leg && br.divides() && br.arms.iter().all(PlaceArm::leaves_branch))
            .filter_map(|br| Some((br.split.filter(|&f| a <= f)?, br.arms.iter().filter_map(|arm| arm.breaks_to).min()?)))
            .find(|&(f, end)| f < end && end <= b && goes_on(ctx, o, end, state));
        if let Some((fork, end)) = parted {
            for (from, to) in [(a.max(forked_at), fork), (end, b)] {
                if from < to {
                    runs.push(Run { leg, kind: if over { RunKind::Over } else { RunKind::Step }, from, to, state: state.clone(),
                        sites: RowSites { from: Some(o.site), to: Some(p.site), rule } });
                }
            }
            continue;
        }
        runs.push(Run { leg, kind: if over { RunKind::Over } else { RunKind::Step }, from: a.max(forked_at), to: b, state: state.clone(),
            sites: RowSites { from: Some(if merges || checked_loan { p.site } else { o.site }), to: Some(p.site), rule } });
    }
}

/// Stage 3b of `lane_plan`: collects dead-row `Jump`, switch `Entry`, `Break`
/// (and cross-lane break-port jumps), and join `Exit` runs for one `leg`.
fn collect_leg_edge_runs<'a>(
    ctx: &LanePlanCtx<'a>,
    leg: &'a Leg,
    points: &[Observation],
    forked_at: usize,
    runs: &mut Vec<Run<'a>>,
    break_jumps: &mut Vec<BreakJump>,
) {
    let per_leg = ctx.per_leg;
    let branches = ctx.branches;
    let boundaries = ctx.boundaries;
    // D15: a path that jumps over rows that never run (the dead code's
    // observations are the checked path's, `never_runs`): from its last
    // observation before them to its first after, in the state it
    // leaves them with; where it arrives in another, the merge is that
    // site's (its mark states it).
    let live_points: Vec<&Observation> = points.iter().filter(|o| !ctx.dead_sites.contains(&o.site)).collect();
    for pair in live_points.windows(2) {
        let (o, p) = (pair[0], pair[1]);
        if o.row >= p.row || !points.iter().any(|d| ctx.dead_sites.contains(&d.site) && d.row > o.row && d.row < p.row) { continue; }
        // (geoX: a value stored on the row it leaves from, a `break 'blk
        // c()`'s, which lands when the call returns: the jump carries the
        // value its target receives, the staged value.)
        let staged = || p.state.as_ref().filter(|s| s.has_value() && boundaries.iter()
            .any(|b| b.leg == *leg && b.row == o.row && b.effects.contains(&EffectKind::Init)));
        let Some(state) = o.state.as_ref().filter(|s| s.has_value()).or_else(staged) else { continue };
        runs.push(Run { leg, kind: RunKind::Jump, from: o.row.max(forked_at), to: p.row, state: state.clone(),
            sites: RowSites { from: Some(o.site), to: Some(p.site), rule: "jump" } });
    }
    // (rowplan: a path whose first points are the checked-only code it
    // jumps (an irrefutable `if let`'s dead `else`, reached past the
    // `if c { return; }` arm the path took inside the `if let` body):
    // its jump starts from the nearest leg it leaves, at that leg's last
    // point before the dead rows, and carries the state the path leaves
    // them with.)
    if let (Some(dead), Some(back)) = (points.first().filter(|o| ctx.dead_sites.contains(&o.site)),
        points.iter().find(|o| !ctx.dead_sites.contains(&o.site))) {
        let from = ancestors(leg).iter().find_map(|anc| per_leg.get(anc)?.iter()
            .rfind(|o| o.row < dead.row && !ctx.dead_sites.contains(&o.site)));
        if let Some(o) = from.filter(|o| o.row < back.row && points.iter().take_while(|p| ctx.dead_sites.contains(&p.site)).all(|p| p.row > o.row && p.row < back.row)) {
            if let Some(state) = o.state.as_ref().filter(|s| s.has_value()) {
                runs.push(Run { leg, kind: RunKind::Jump, from: o.row, to: back.row, state: state.clone(),
                    sites: RowSites { from: Some(o.site), to: Some(back.site), rule: "jump" } });
            }
        }
    }
    if leg.is_empty() { return; }
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    let ancs = ancestors(leg);
    // The switch edge into the arm: from the observation of the nearest
    // leg it leaves at the arm's fork (its last there, else before it),
    // to the arm's first. (Not for a guarded arm's attempt reached
    // through a sibling of the same branch, `k.0/k.1`: its edge leaves
    // that sibling's test, not the sibling's rows.)
    let Some((key, _)) = leg_arm_list(leg).last().cloned() else { return };
    let through_sibling = leg_arm_list(leg).iter().filter(|(b, _)| *b == key).count() > 1;
    let fork = branches.get(&key).and_then(|b| b.split).filter(|f| *f <= first.row).unwrap_or(first.row.saturating_sub(1));
    if let Some(prev) = ancs.iter().filter(|_| !through_sibling).find_map(|anc| per_leg.get(anc)?.iter().rfind(|o| o.row <= fork && o.row < first.row.max(1))) {
        // (From one arm's rows into a later arm's: a guard with a `?` in it
        // failed. The way to the next arm isn't the `?`'s arm's own line.)
        let past_guard = crate::text_oracle::v2::enabled() && branches.values().any(|b| {
            let at = |row: usize| b.arms.iter().find(|a| a.rows.is_some_and(|(lo, hi)| lo <= row && row <= hi)).map(|a| a.index);
            matches!((at(prev.row), at(first.row)), (Some(x), Some(y)) if x != y)
        });
        if past_guard {
        } else if let (Some(state), true) = (prev.state.as_ref(), prev.state == first.state) {
            runs.push(Run { leg, kind: RunKind::Entry, from: prev.row.max(forked_at), to: first.row, state: state.clone(),
                sites: RowSites { from: Some(prev.site), to: Some(first.site), rule: "entry" } });
        } else if let (Some(state), Some(arrives)) = (prev.state.as_ref(), first.state.as_ref()) {
            // (rowplan: an arm entered by paths in different states,
            // with nothing of the arm's own before its first point: an
            // or-pattern's alternatives, `(x, _) | (_, x)`, the one that
            // can't run moving `u.1` as the borrow checker sees it.)
            if arrives.init == Init::Maybe && state.init != Init::Maybe && prev.row < first.row
                && branches.get(&key).is_some_and(|b| !b.divides())
                && !boundaries.iter().any(|x| x.leg == *leg && x.row < first.row) {
                runs.push(Run { leg, kind: RunKind::Entry, from: prev.row.max(forked_at), to: first.row, state: arrives.clone(),
                    sites: RowSites { from: Some(first.site), to: Some(first.site), rule: "merge" } });
            }
        }
    }
    // A `break`'s edge: from the arm's last observation to the first of
    // the nearest leg it leaves past the loop or block it breaks out
    // of, the target where its path goes on.
    let leaving = leaving_arm(branches, leg, last.row);
    if let Some(end) = leaving.as_ref().and_then(|arm| arm.breaks_to) {
        let mut join_row = end;
        if let Some((anc, next)) = ancs.iter().find_map(|anc| at_target(per_leg.get(anc)?, end, last.row, ctx.merge_sites).map(|o| (anc, o))) {
            let lane = lane_of(branches, leg, last.row, true);
            let at_break = leaving.as_ref().is_some_and(|a| a.exits.contains(&last.row));
            // (On the lane the place goes on in: only for the leg's own last arm.)
            let own_last = arm_of(branches, leg).is_some_and(|a| a.leaves_branch());
            if let Some(state) = last.state.as_ref().filter(|s| at_break && own_last && live_value(s) && ctx.merge_sites.contains(&next.site)
                && lane == lane_of(branches, anc, next.row, true)) {
                break_jumps.push((lane, last.row, next.row, state.clone(), leg.clone(),
                    RowSites { from: Some(last.site), to: Some(next.site), rule: "break" }));
            } else if let Some((lp, state)) = ctx.loops.iter().find(|lp| lp.end == end && lp.ends && lp.head <= last.row && last.row < lp.end)
                .zip(last.state.as_ref()).filter(|(lp, s)| at_break && own_last && live_value(s) && next.state.as_ref() != Some(*s)
                    // (A place that exists past the loop: not one of its body's.)
                    && next.state.as_ref().is_some_and(|n| n.init != Init::Unassigned && live_value(n))
                    && lane == lane_of(branches, anc, lp.end, true)) {
                // (A `break` out of a loop whose exits meet in different
                // states: beside the code it skips, to the loop's exit row.)
                break_jumps.push((lane, last.row, lp.end, state.clone(), leg.clone(),
                    RowSites { from: Some(last.site), to: Some(next.site), rule: "loop_exit" }));
                // (From there on, what the exits leave together.)
                if let Some(merged) = next.state.as_ref().filter(|_| crate::text_oracle::v2::enabled() && lp.end < next.row) {
                    runs.push(Run { leg, kind: RunKind::Break, from: lp.end, to: next.row, state: merged.clone(),
                        sites: RowSites { from: Some(next.site), to: Some(next.site), rule: "merge" } });
                }
            } else if let Some((state, join_site)) = last.state.as_ref().filter(|s| at_break && live_value(s)).and_then(|s| {
                // geoR (D35 a): a cross-lane break port. A `break` from an
                // arm nested in a loop test's arm (a `while` body's `if`)
                // whose lane isn't the one the test's join is on: its
                // jump goes beside the code it skips, from the `break` on
                // its own lane, and slants into that join's port.
                let arms = leg_arm_list(leg);
                arms[..arms.len().saturating_sub(1)].iter().rev().find_map(|(k, _)| {
                    let b = branches.get(k).filter(|b| b.divides())?;
                    let j = b.join.filter(|&j| j == end && ctx.loops.iter().any(|lp| Some(lp.head) == b.fork && lp.end == j))?;
                    let ps = per_leg.get(&b.parent)?;
                    let jo = ps.iter().find(|o| o.row == j && ctx.join_sites.get(k).is_some_and(|js| js.contains(&o.site))).or_else(|| ps.iter().find(|o| o.row == j))?;
                    (lane != lane_of(branches, &b.parent, j, true)).then(|| (s.clone(), j, jo.site))
                }).or_else(|| {
                    // Any other `break` whose arm has a lane of its own: out
                    // of a `for` or `loop` body, a labeled loop or a labeled
                    // block. The value goes on where the target ends, on the
                    // lane drawn there. On that lane's rows in between the
                    // path that stays holds the column (or no path does), so
                    // this one needs a line beside the code it skips.
                    // (The place must exist past the target, and a value
                    // must reach it: not a place of the loop's body.)
                    let kept = next.state.as_ref().is_some_and(|n| n.init != Init::Unassigned && live_value(n));
                    // (Not where the lane goes on without the break: a fork
                    // the place doesn't divide at, whose other path keeps
                    // the same line.)
                    let own = arm_of(branches, &lane).is_some_and(|a| a.leaves_branch());
                    (crate::text_oracle::v2::enabled() && kept && own && goes_on(ctx, last, end, s) && last.row < end
                        && lane != lane_of(branches, anc, end, true)).then(|| (s.clone(), end, next.site))
                })
            }).map(|(s, j, site)| ((s, site), j)).map(|(x, j)| { join_row = j; x }) {
                // (Where nothing is observed on the target's own row, the
                // path goes on from there to its next observation.)
                if join_row < next.row && next.state.as_ref() == Some(&state) {
                    runs.push(Run { leg, kind: RunKind::Break, from: join_row, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "break" } });
                }
                break_jumps.push((lane, last.row, join_row, state, leg.clone(),
                    RowSites { from: Some(last.site), to: Some(join_site), rule: "break_port" }));
            } else if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s)) {
                // (sp4, D3a: from where the `break` lands, its target's row:
                // the rows between are the other paths', `let t; loop { if
                // c { t = ..; break; } }` leaving t unassigned on the row
                // after the `break`. Not a `break` on the row just above that:
                // no row is between, and its run is its path.)
                // (A value the arm gave it goes beside the code it skips, to the
                // loop's end. One it had before is on the line already.)
                let given = !ancs.iter().find_map(|anc| per_leg.get(anc)?.iter().rfind(|o| o.row <= first.row))
                    .and_then(|o| o.state.as_ref()).is_some_and(live_value) && !first.state.as_ref().is_some_and(live_value);
                let beside = crate::text_oracle::v2::enabled() && last.row + 1 < end && at_break && given && live_value(state)
                    && ctx.loops.iter().any(|lp| lp.end == end && lp.head <= last.row) && lane == lane_of(branches, anc, end, true)
                    && (end < next.row || only_here(ctx, leg, last.row, end));
                let from = if last.row + 1 < end && (end < next.row || beside && end == next.row) { end } else { last.row };
                if beside {
                    break_jumps.push((lane, last.row, end, state.clone(), leg.clone(),
                        RowSites { from: Some(last.site), to: Some(next.site), rule: "break" }));
                }
                if from < next.row {
                    runs.push(Run { leg, kind: RunKind::Break, from, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "break" } });
                }
            }
        }
    }
    // A `continue`'s: its pass is over and goes round where every other
    // pass does, at the loop's closing brace. A value the arm still holds
    // runs on there, beside the code the `continue` skips, onto the lane
    // the pass that goes on is drawn on. (A value of the loop's own body
    // runs to its drop, where that is drawn on the brace for every pass.)
    // (What the pass does at the brace on its way round can be on this leg.)
    let gone = leaving.as_ref().filter(|_| crate::text_oracle::v2::enabled())
        // (An arm that is only its `continue` was last seen where it begins.)
        .and_then(|arm| Some((arm.goes_to?, points.iter().rfind(|o| arm.exits.contains(&o.row))
            .map(|o| (o, o.row)).or_else(|| points.last().zip(arm.exits.first().copied()).filter(|(o, exit)| o.row < *exit))?)));
    if let Some((end, (last, exit))) = gone.filter(|(end, (_, exit))| exit < end && points.iter().all(|o| o.row <= *exit || o.row == *end)) {
        let lane = lane_of(branches, leg, exit, true);
        // (On the brace where the arms meet too, the lane they meet on.)
        let meets = lane.0.last().and_then(|(k, _)| branches.get(k)).is_some_and(|b| b.join == Some(end));
        let onto = if meets { lane.parent() } else { lane_of(branches, leg, end, true) };
        let own = arm_of(branches, &lane).is_some_and(|a| a.leaves_branch());
        // (What that lane holds there: its last observation in the pass,
        // else its first past the loop.)
        let there = per_leg.iter().filter(|(l, _)| *l != leg).flat_map(|(l, ps)| ps.iter().map(move |o| (l, o)))
            .filter(|(l, o)| o.row > exit && !ctx.dead_sites.contains(&o.site) && lane_of(branches, l, o.row, true) == onto)
            .min_by_key(|(_, o)| if o.row <= end { (false, end - o.row) } else { (true, o.row - end) }).map(|(_, o)| o);
        let held = last.state.as_ref().filter(|s| own && lane != onto && live_value(s));
        let there = held.and_then(|s| if goes_on(ctx, last, end, s) { there.filter(|o| o.state.as_ref().is_some_and(live_value)).map(|o| o.site) }
            // (Other paths share that end, and hold something else there.)
            else { (ctx.dropped_at)(last, end).map(|_| last.site) });
        // (Where the pass that goes on holds nothing any more, `continue`
        // still leads to the loop's own end: the mark there.)
        let tested = held.is_some_and(|s| goes_on(ctx, last, end, s)) && branches.iter().any(|(key, b)| b.divides()
            && b.join == Some(end) && leg_arm_list(&lane).iter().any(|(k, _)| k == key));
        if let Some(state) = held.filter(|_| there.is_some() || tested) {
            if last.row < exit {
                runs.push(Run { leg, kind: RunKind::Step, from: last.row, to: exit, state: state.clone(),
                    sites: RowSites { from: Some(last.site), to: Some(last.site), rule: "observed" } });
            }
            break_jumps.push((lane, exit, end, state.clone(), leg.clone(),
                RowSites { from: Some(last.site), to: there, rule: "break_port" }));
        }
    }
    // (A failed guard's way into a later arm, `k.0/k.1`, goes on as that
    // arm's own path where that one is still observed.)
    let taken_over = through_sibling && crate::text_oracle::v2::enabled() && {
        let mut own = leg_arm_list(leg);
        let arm = own.pop();
        own.retain(|(b, _)| *b != key);
        own.extend(arm);
        per_leg.get(&Leg(own)).is_some_and(|ps| ps.iter().any(|o| o.row > last.row))
    };
    if !taken_over && arm_of(branches, leg).is_some_and(|arm| !arm.leaves_branch()) {
        let joins = ctx.join_sites.get(&key);
        let comes_back = per_leg.iter().any(|(l, ps)| leg_arm_list(l).last().is_some_and(|(k, _)| *k == key)
            && arm_of(branches, l).is_some_and(|a| a.leaves_branch() && a.exit_row().is_some_and(|e| ps.iter().any(|o| o.row > e))));
        let only_arm = branches.get(&key).is_some_and(|b| b.arms.iter().filter(|a| !a.leaves_branch()).count() == 1)
            && last.state.as_ref().is_some_and(|s| !s.partial && s.init == Init::Own);
        let unjoined = (comes_back || only_arm) && branches.get(&key).is_some_and(|b| b.join.is_none() && b.compiler_join.is_none());
        let arrivals: Vec<Option<&Permission>> = per_leg.iter()
            .filter(|(l, _)| leg_arm_list(l).last().is_some_and(|(k, _)| *k == key) && arm_of(branches, l).is_some_and(|a| !a.leaves_branch()))
            .filter_map(|(_, ps)| ps.last()).map(|o| o.state.as_ref()).collect();
        if joins.is_none() && unjoined {
            if let Some(next) = ancs.iter().find_map(|anc| per_leg.get(anc)?.iter().find(|o| o.row > last.row)) {
                if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s) && live_value(s)
                    && arrivals.iter().all(|a| *a == Some(*s))) {
                    runs.push(Run { leg, kind: RunKind::Exit, from: last.row, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "exit" } });
                }
            }
        }
        if let Some(next) = ancs.iter().find_map(|anc| per_leg.get(anc)?.iter().find(|o| joins.is_some_and(|j| j.contains(&o.site)))) {
            let exit = arm_of(branches, leg).and_then(|a| a.exit);
            let rejoins = arm_of(branches, leg).is_some_and(|a| a.rejoins);
            if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s) || exit.as_ref() == Some(*s) || rejoins) {
                if next.row > last.row {
                    runs.push(Run { leg, kind: RunKind::Exit, from: last.row, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "exit" } });
                }
            }
        }
    }
}

/// Stage 3c of `lane_plan`: appends `Init` receipt entry runs, loop `Latch`
/// runs (D13), and D29 scope-end tail runs from `ctx` into `runs`.
fn collect_receipt_latch_and_tail_runs<'a>(ctx: &LanePlanCtx<'a>, runs: &mut Vec<Run<'a>>) {
    let per_leg = ctx.per_leg;
    let branches = ctx.branches;
    let boundaries = ctx.boundaries;
    let loops = ctx.loops;
    // A boundary that gives the place a value with no observation of its
    // own (a parameter's on the signature row, a binding's receipt): its
    // site runs to the next observation its path reaches, on its leg or,
    // where the leg goes on into an arm first, the arm's, in the state the
    // value arrives there with (the receipt's arrival).
    for b in boundaries.iter().filter(|b| b.effects.contains(&EffectKind::Init)) {
        let Some(points) = per_leg.get(&b.leg) else { continue };
        let into_arm = per_leg.iter().filter(|(l, _)| extends(l, &b.leg))
            .filter_map(|(l, ps)| ps.iter().find(|o| o.row > b.row && o.state.is_some()).map(|o| (l, o)))
            .filter(|(_, o)| per_leg.iter().filter(|(l, _)| extends(l, &b.leg)).all(|(_, ps)| ps.iter().all(|p| p.row <= b.row || p.row >= o.row || p.state.is_none())))
            .min_by_key(|(_, o)| o.row);
        let own = points.iter().find(|o| o.row > b.row).map(|o| (&b.leg, o));
        // (An arm with no rows in the source, `.await`'s that stores what
        // the future gave: nothing of its own follows, and its path goes on
        // on the leg the branch left.)
        let unwritten = leg_arm_list(&b.leg).last().and_then(|(key, _)| branches.get(key)).is_some_and(|br|
            crate::text_oracle::v2::enabled() && br.fork.is_none() && br.join.is_none() && br.compiler_join.is_none());
        if let (None, None, true) = (&own, &into_arm, unwritten) {
            let stored = points.iter().find(|o| b.sites.contains(&o.site) && o.state.as_ref().is_some_and(live_value));
            let next = ancestors(&b.leg).iter().find_map(|anc| per_leg.get(anc)?.iter().find(|o| o.row > b.row));
            if let Some((from, next)) = stored.zip(next).filter(|(from, next)| from.state == next.state) {
                if let Some(state) = next.state.as_ref() {
                    runs.push(Run { leg: &b.leg, kind: RunKind::Entry, from: b.row, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(from.site), to: Some(next.site), rule: "receipt" } });
                }
            }
            continue;
        }
        let Some((leg, next)) = (match (own, into_arm) { (Some(own), Some(arm)) if arm.1.row < own.1.row => Some(arm), (own, arm) => own.or(arm) }) else { continue };
        let left = points.iter().rfind(|o| o.row == b.row).map(|o| &o.state);
        if left.is_some_and(|left| *left != next.state) { continue; }
        let Some(state) = next.state.as_ref().filter(|s| live_value(s)) else { continue };
        runs.push(Run { leg, kind: RunKind::Entry, from: b.row, to: next.row, state: state.clone(),
            sites: RowSites { from: b.sites.last().copied(), to: Some(next.site), rule: "receipt" } });
    }
    // A loop is drawn as one pass of its body (D13): a route whose last
    // observation in the body holds a value goes round from there, its
    // back edge drawn to the loop's closing brace.
    let left_by = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(k, i)| branches.get(k)
        .and_then(|b| b.arms.iter().find(|a| a.index == *i)).and_then(PlaceArm::exit_row).is_some_and(|e| e <= row));
    // (An arm whose other arm leaves has the rest of the body to itself: its
    // path goes on past the join it comes to.)
    let rejoins = |leg: &Leg, last: usize| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
        .and_then(|b| b.arms.iter().find(|a| a.index == *index)).is_some_and(|a| !a.leaves_branch())
        && ctx.join_sites.get(key).is_some_and(|sites| ancestors(leg).iter().any(|anc| per_leg.get(anc).is_some_and(|ps| ps.iter().any(|o| sites.contains(&o.site)
            && (o.row >= last || !crate::text_oracle::v2::enabled()))))));
    let inner_pass = |leg: &Leg, lp: &LoopSpan| leg_arm_list(leg).iter().any(|(k, i)|
        ctx.loop_body.get(k).is_some_and(|(end, body)| body == i && *end < lp.end)
            || branches.get(k).is_some_and(|b| b.arms.iter().any(|a| a.index == *i && (a.latch_row.is_some_and(|r| r < lp.end)
                || a.breaks_to.is_none() && loops.iter().any(|inner| inner.ends && inner.goes_round && Some(inner.head) == b.fork
                    && b.join == Some(inner.end) && inner.end < lp.end && lp.head <= inner.head)))));
    // Whether some arm brings the value to the join `o` is: one that stays
    // or goes round, and doesn't end the place on its own rows.
    let brought = |o: &Observation| ctx.join_sites.iter().filter(|(_, sites)| sites.contains(&o.site)).all(|(key, _)| {
        let Some(branch) = branches.get(key) else { return true };
        branch.arms.iter().filter(|a| !a.leaves_branch() || a.goes_round || a.latch_row.is_some()).any(|arm| {
            let mut ends = per_leg.iter().filter(|(l, _)| {
                let mut taken = leg_arm_list(l).into_iter().filter(|(k, _)| k == key);
                taken.next().is_some_and(|(_, i)| i == arm.index) && taken.next().is_none()
            }).filter_map(|(_, ps)| ps.iter().rfind(|p| p.row <= o.row)).peekable();
            ends.peek().is_none() || ends.any(|p| p.state.as_ref().is_some_and(live_value))
        })
    });
    for lp in loops.iter().filter(|lp| lp.goes_round) {
        for (leg, points) in per_leg.iter().filter(|(leg, _)| !inner_pass(leg, lp)) {
            let Some(last) = points.iter().rfind(|o| o.row >= lp.head && o.row < lp.end) else { continue };
            if rejoins(leg, last.row) { continue; }
            let Some(state) = last.state.as_ref().filter(|s| live_value(s)) else { continue };
            // (A join on the row the `match` ends that no arm brings it to.)
            if crate::text_oracle::v2::enabled() && state.init != Init::Maybe && !brought(last) { continue; }
            let maybe_join = state.init == Init::Maybe && ctx.join_sites.values().any(|sites| sites.contains(&last.site))
                && !runs.iter().any(|r| r.leg == leg && r.from <= last.row && r.to > last.row);
            if left_by(leg, last.row) || points.iter().any(|o| o.row > last.row && o.row <= lp.end) && !maybe_join { continue; }
            if per_leg.values().flatten().any(|o| o.row > last.row && o.row < lp.end && o.state.as_ref() != Some(state)) { continue; }
            runs.push(Run { leg, kind: RunKind::Latch, from: last.row, to: lp.end, state: state.clone(),
                sites: RowSites { from: Some(last.site), to: None, rule: "latch" } });
        }
    }
    // D29: a route's last observation that holds a value, with no edge on
    // from it, runs on to the place's scope end on its path.
    let ends_place = |b: &ModelBoundary| b.structure == "fn_exit" && b.route.as_ref().is_some_and(|r| r.leaves_fn)
        || b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead))
        || b.effects.contains(&EffectKind::Drop) && !boundaries.iter().any(|x| x.row == b.row && x.leg == b.leg && x.effects.contains(&EffectKind::Init));
    for (leg, points) in per_leg {
        let Some(last) = points.last() else { continue };
        let Some(state) = last.state.as_ref().filter(|s| live_value(s)) else { continue };
        if ctx.stops.contains(&last.row) || left_by(leg, last.row) || ctx.dead_sites.contains(&last.site) || ctx.dead_rows.contains(&last.row) { continue; }
        if per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > last.row)) { continue; }
        if runs.iter().any(|r| r.leg == leg && r.from >= last.row && r.to > last.row) { continue; }
        let lineage: Vec<Leg> = std::iter::once(leg.clone()).chain(ancestors(leg)).collect();
        let Some(end) = boundaries.iter().filter(|b| lineage.contains(&b.leg) && b.row >= last.row && ends_place(b)).min_by_key(|b| b.row) else { continue };
        if end.row == last.row || (last.row..end.row).any(|r| ctx.dead_rows.contains(&r)) { continue; }
        if boundaries.iter().any(|b| lineage.contains(&b.leg) && b.row == last.row && !b.effects.is_empty()) { continue; }
        if loops.iter().any(|lp| lp.head <= last.row && last.row <= lp.end && end.row > lp.end) { continue; }
        if ancestors(leg).iter().any(|l| per_leg.get(l).is_some_and(|ps| ps.iter().any(|o| o.row >= last.row && o.row < end.row))) { continue; }
        runs.push(Run { leg, kind: RunKind::Step, from: last.row, to: end.row, state: state.clone(),
            sites: RowSites { from: Some(last.site), to: end.sites.last().copied(), rule: "to_end" } });
    }
}

/// Stage 4 of `lane_plan`: collects per-`(lane, row)` claims from `runs`, ranks
/// competing routes by structure (continuing > left, assigned > unborn, own-code
/// > foreign, route > over > break, deepest, kind, latest site), resolves winners,
/// and restores reference liveness where a lane is live again later without a new value.
fn resolve_lane_rows(
    ctx: &LanePlanCtx<'_>,
    runs: &[Run<'_>],
    out: &BTreeMap<Leg, PlaceLane>,
) -> LaneRowResolution {
    let per_leg = ctx.per_leg;
    let branches = ctx.branches;
    let boundaries = ctx.boundaries;
    let loops = ctx.loops;
    let owned_by_arms = |lane: &Leg, row: usize| ctx.lanes_of.iter().any(|(key, l)| l == lane && {
        let b = &branches[key];
        !cells::stub_fork(b.why) && match (b.fork, b.join) {
            (Some(f), Some(j)) => f <= row && row < j,
            (Some(f), None) => f <= row && b.compiler_join.is_none()
                && b.arms.iter().any(|a| !a.leaves_branch() && a.observed && a.exit.is_none()),
            _ => false,
        }
    });
    // (Unless the path that reaches the arms is still on the lane itself: a
    // `match` on strings compares one arm's pattern after the other, each on
    // its arm's row. Between two such tests the lane is that path's.)
    let tested_at = |leg: &Leg, row: usize| boundaries.iter().any(|b| b.leg == *leg && b.row == row && b.selection.is_dot()
        && !b.effects.is_empty() && b.effects.iter().all(|e| matches!(e, EffectKind::Borrow | EffectKind::BorrowEnd)));
    let still_deciding = |lane: &Leg, run: &Run<'_>| crate::text_oracle::v2::enabled() && matches!(run.kind, RunKind::Step | RunKind::Over)
        && !leg_arm_list(run.leg).iter().any(|(k, _)| ctx.lanes_of.iter().any(|(b, l)| b == k && *l == *lane) && branches[k].divides())
        && run.from < run.to && tested_at(run.leg, run.from) && tested_at(run.leg, run.to) && ctx.lanes_of.iter().filter(|(_, l)| *l == *lane).map(|(key, _)| &branches[key])
            .filter(|b| b.divides() && b.fork.is_some_and(|f| f < run.to) && b.join.is_some_and(|j| run.from < j))
            .all(|b| b.fork.is_some_and(|f| f <= run.from) && b.join.is_some_and(|j| run.to < j));
    let sibling_row = |lane: &Leg, row: usize| leg_arm_list(lane).iter().any(|(key, index)| {
        let Some(branch) = branches.get(key) else { return false };
        let own = |arm: &PlaceArm| arm.rows.is_some_and(|(lo, hi)| if lo == hi { lo <= row + 1 && row <= lo } else { lo <= row && row < hi });
        branch.arms.iter().any(|a| a.index != *index && own(a)) && !branch.arms.iter().any(|a| a.index == *index && own(a))
    });
    // The way past a `while` loop, taken when its test is false, runs none
    // of the body's rows: the lane is grey beside them, as a `for`'s is.
    let skips_body = |lane: &Leg, row: usize| crate::text_oracle::v2::enabled() && leg_arm_list(lane).iter().any(|(key, index)|
        *index == 1 && ctx.while_tests.contains(key) && branches.get(key)
            .is_some_and(|b| b.fork.zip(b.join).is_some_and(|(fork, join)| fork <= row && row < join)));
    let depth = |leg: &Leg| leg_arm_list(leg).len();
    let foreign = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| {
        let Some(branch) = branches.get(key).filter(|b| !b.divides()) else { return false };
        let own = |arm: &PlaceArm| arm.rows.is_some_and(|(lo, hi)| if lo == hi { lo <= row + 1 && row <= lo } else { lo <= row && row < hi });
        branch.arms.iter().any(|a| a.index != *index && own(a)) && !branch.arms.iter().any(|a| a.index == *index && own(a))
    });
    let comes_back = |e: usize, row: usize| loops.iter().any(|lp| lp.head <= e && e < lp.end && lp.end <= row)
        || branches.values().flat_map(|b| &b.arms).filter_map(|a| a.breaks_to).any(|end| e < end && end <= row);
    let leaves_fn_at = |x: &ModelBoundary| x.structure == "fn_exit"
        && x.route.as_ref().is_some_and(|r| r.leaves_fn && r.kind == Some(ExitKind::Return));
    let returns_at = |l: &Leg| boundaries.iter().filter(|x| x.leg == *l && leaves_fn_at(x)).map(|x| x.row).min();
    let branch_returns_uncached = |key: &BranchId, b: &PlaceBranch| -> Option<usize> {
        // (geo9: an exit's own arm, `cells::exit_arm_key`, is its one path:
        // the paths that go on past it never ran it.)
        if cells::exit_of_arm_key(key).is_some() { return None; }
        // (`return if c { s } else { t };`: the arms meet, and the `return`
        // comes after that. What is left goes on to the function's end.)
        if crate::text_oracle::v2::enabled() && b.arms.iter().all(|a| !a.leaves_branch()) && b.compiler_join.is_some_and(|j| boundaries.iter()
            .any(|x| x.leg == b.parent && x.row > j && x.effects.contains(&EffectKind::Drop))) { return None; }
        let arms: Vec<&PlaceArm> = b.arms.iter().filter(|a| b.live_arm.is_none_or(|i| a.index == i)).collect();
        let mut last: Option<usize> = None;
        for a in arms {
            let paths: Vec<&Leg> = per_leg.keys().filter(|l| leg_arm_list(l).contains(&(key.to_owned(), a.index))
                && !per_leg.keys().any(|m| extends(m, l))).collect();
            if paths.is_empty() { return None; }
            for l in paths { last = Some(last.unwrap_or(0).max(returns_at(l)?)); }
        }
        last
    };
    let returns_memo: std::cell::RefCell<BTreeMap<BranchId, Option<usize>>> = Default::default();
    let branch_returns = |key: &BranchId, b: &PlaceBranch| -> Option<usize> {
        if let Some(known) = returns_memo.borrow().get(key) { return *known; }
        let result = branch_returns_uncached(key, b);
        returns_memo.borrow_mut().insert(key.to_owned(), result);
        result
    };
    let returned = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
            .and_then(|b| b.arms.iter().find(|a| a.index == *index))
            .filter(|a| a.returns && a.leaves_branch() && a.latch_row.is_none())
            .and_then(|a| a.exits.iter().max().copied()).is_some_and(|e| e <= row && !comes_back(e, row)))
        || boundaries.iter().any(|b| b.row <= row && b.leg == *leg && leaves_fn_at(b) && !comes_back(b.row, row))
        || branches.iter().any(|(key, b)| b.parent == *leg && branch_returns(key, b).is_some_and(|e| e <= row && !comes_back(e, row)));
    let mut claims: BTreeMap<(Leg, usize), Vec<usize>> = BTreeMap::new();
    for (i, run) in runs.iter().enumerate() {
        for row in run.from..run.to {
            let lane = lane_of(branches, run.leg, row, false);
            if skips_body(&lane, row) || owned_by_arms(&lane, row) && !still_deciding(&lane, run) || sibling_row(&lane, row) && run.kind != RunKind::Latch || !out.contains_key(&lane) || returned(run.leg, row) { continue; }
            claims.entry((lane, row)).or_default().push(i);
        }
    }
    let leaving = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
        .and_then(|b| b.arms.iter().find(|a| a.index == *index)).filter(|a| a.leaves_branch() && !a.goes_round)
        .is_some_and(|a| a.exit_row().is_some_and(|e| row >= e && a.breaks_to.is_none_or(|end| row < end)
            && !loops.iter().any(|lp| lp.head <= e && e < lp.end && row >= lp.end))));
    let in_loop_of = |from: usize, row: usize| loops.iter().any(|lp| lp.head <= from && from < lp.end && lp.head <= row && row < lp.end);
    let exits_loop = |r: &Run, row: usize| (r.sites.from.is_some_and(|s| ctx.exit_sites.contains(&s))
            || r.sites.to.is_some_and(|s| ctx.after_loop_sites.contains(&s))
            || loops.iter().any(|lp| lp.head <= r.from && r.from < lp.end && r.to > lp.end)) && in_loop_of(r.from, row)
        || leg_arm_list(r.leg).iter().any(|(key, index)| ctx.loop_body.get(key).is_some_and(|(end, body)| body != index
            && branches.get(key).and_then(|b| b.fork).is_some_and(|head| head <= row && row < *end)));
    let gone = |i: usize, row: usize| leaving(runs[i].leg, row) || exits_loop(&runs[i], row);
    // A loop's bypass and its exhaustion edge can both geometrically
    // cross the body. Neither executes the gap between two observations
    // *inside* that iteration. An enclosing loop's bypass has the same
    // problem. Compare the innermost witnessed loop before considering
    // the other lane preferences. This uses the HIR for-loop match arm
    // and the two sites of a real MIR step, never the resource state.
    let iteration = |r:&Run<'_>| {
        if r.kind != RunKind::Step || r.sites.from.is_none() || r.sites.to.is_none() {
            return None;
        }
        leg_arm_list(r.leg).iter().filter_map(|(key,index)| {
            let &(end,body)=ctx.loop_body.get(key)?;
            let lp=loops.iter().find(|lp| lp.end==end && lp.head<=r.from && r.to<=lp.end)?;
            (*index==body).then_some(lp.end-lp.head)
        }).min()
    };
    let iterations:Vec<_>=runs.iter().map(iteration).collect();
    let rank = |i: usize, row: usize, held_by: &[usize]| {
        let r = &runs[i];
        // Once a nested break lands, its earlier moved state cannot
        // truncate a still-initialized sibling stroke approaching the join.
        let landed = r.state.init == Init::Moved && leg_arm_list(r.leg).iter().any(|(key, index)| branches.get(key)
            .and_then(|b| b.arms.iter().find(|a| a.index == *index)).is_some_and(|a| a.breaks_to == Some(row)))
            && held_by.iter().any(|&j| runs[j].from > r.from && runs[j].state.has_value() && runs[j].to == r.to);
        let yields = landed || gone(i, row) && held_by.iter().any(|&j| !gone(j, row) && runs[j].state.init != Init::Unassigned);
        let unborn = r.state.init == Init::Unassigned && held_by.iter().any(|&j| runs[j].state.has_value());
        let across = match r.kind { RunKind::Over => 1, RunKind::Break => 2, _ => 0 };
        let outside_iteration=held_by.iter().filter_map(|&j|iterations[j]).min()
            .is_some_and(|width| iterations[i]!=Some(width) && (r.kind==RunKind::Over ||
                leg_arm_list(r.leg).iter().any(|(key,index)| ctx.loop_body.get(key)
                    .is_some_and(|&(end,body)| *index!=body && row<end))));
        (outside_iteration, yields, unborn, foreign(r.leg, row), across, std::cmp::Reverse(depth(r.leg)), r.kind, std::cmp::Reverse(r.from))
    };
    let mut rows: BTreeMap<Leg, BTreeMap<usize, RowWinner>> = BTreeMap::new();
    let mut held: BTreeMap<Leg, usize> = BTreeMap::new();
    let mut held_by_run: BTreeMap<(Leg, usize), usize> = BTreeMap::new();
    for ((lane, row), held_by) in &claims {
        let mut best = held_by.iter().map(|&i| rank(i, *row, held_by)).min().expect("a claim");
        let dead = |i: usize| runs[i].state.reference_live == Some(false);
        let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
        if held_by.iter().any(|&i| rank(i, *row, held_by) == best && dead(i)) {
            let lives = held_by.iter().copied().filter(|&i| runs[i].state.reference_live == Some(true)
                && held_by.iter().any(|&d| rank(d, *row, held_by) == best && dead(d) && unlived(&runs[d].state) == unlived(&runs[i].state)));
            if let Some(r) = lives.map(|i| rank(i, *row, held_by)).min() { best = r; }
        }
        let tied: Vec<usize> = held_by.iter().copied().filter(|&i| rank(i, *row, held_by) == best).collect();
        let chosen = tied.iter().copied().find(|&i| held.get(lane).is_some_and(|&h| runs[h].leg == runs[i].leg)).unwrap_or(tied[0]);
        if debug().lane {
            let st = |p: &Permission| format!("{}{}{}{}{}", p.init, if p.partial { "P" } else { "" }, if p.shared { "S" } else { "" }, if p.mutable { "M" } else { "" },
                match p.reference_live { Some(true) => "+", Some(false) => "~", None => "" });
            let r = &runs[chosen];
            eprintln!("RV3_LANE_HELD lane {lane:?} row {row} {:?} {:?} {}..{} {} claims {:?} next {:?}", r.leg, r.kind, r.from, r.to, st(&r.state),
                held_by.iter().map(|&i| format!("{}:{:?}:{}:{}", runs[i].leg, runs[i].kind, st(&runs[i].state), runs[i].from)).collect::<Vec<_>>(),
                claims.get(&(lane.clone(), row + 1)).map(|c| c.iter().map(|&i| format!("{}:{:?}:{}", runs[i].leg, runs[i].kind, st(&runs[i].state))).collect::<Vec<_>>()));
        }
        held.insert(lane.clone(), chosen);
        held_by_run.insert((lane.clone(), *row), chosen);
        let run = &runs[chosen];
        rows.entry(lane.clone()).or_default().insert(*row, (run.state.clone(), run.leg.to_owned(), run.sites));
    }
    // A reference drawn dead on a lane and live again later on it, with no
    // new value for it on the lane in between, is dead there only on a
    // path that ends (a `return` the lane outlives): liveness doesn't come
    // back on one path. On the lane, the path that goes on, it is live.
    let nested_in = |lane: &Leg, l: &Leg| l.starts_with(lane);
    for (lane, by_row) in rows.iter_mut() {
        let new_values: Vec<usize> = boundaries.iter().filter(|b| b.effects.iter().any(|e| matches!(e, EffectKind::Init | EffectKind::Repoint))
            && nested_in(lane, &lane_of(branches, &b.leg, b.row, true))).map(|b| b.row).collect();
        let live_rows_later: Vec<usize> = by_row.iter().filter(|(_, (s, _, _))| s.reference_live == Some(true)).map(|(r, _)| *r).collect();
        for (row, (state, _, _)) in by_row.iter_mut() {
            if state.reference_live == Some(false) && state.has_value()
                && live_rows_later.iter().any(|&r| r > *row && !new_values.iter().any(|&n| n > *row && n <= r)) {
                state.reference_live = Some(true);
            }
        }
    }
    LaneRowResolution { rows, held_by_run }
}

/// Stage 5 of `lane_plan`: carves out D15 dead-row jump blocks, merges
/// `break_jumps`, coalesces per-row winners into `LaneSpan`s with `Arrival`
/// tags, and populates geo7a2 exit-fork stub spans on `out`.
fn build_lane_spans(
    ctx: &LanePlanCtx<'_>,
    runs: &[Run<'_>],
    resolution: LaneRowResolution,
    break_jumps: Vec<BreakJump>,
    out: &mut BTreeMap<Leg, PlaceLane>,
) {
    let LaneRowResolution { mut rows, held_by_run } = resolution;
    let branches = ctx.branches;
    let boundaries = ctx.boundaries;
    // D15: rows that never run (`dead_rows`) show only what the checked
    // path does there (runs between its own observations, `checked`): no
    // runtime state is painted on them. A path that runs on past them jumps
    // over them, from the row before to the row after, in the state it
    // leaves with: a jump span, drawn beside them.
    let mut jumps: BTreeMap<Leg, Vec<(usize, usize, Permission, Leg, RowSites)>> = BTreeMap::new();
    let observed_rows: BTreeSet<usize> = ctx.per_leg.values().flatten().map(|o| o.row).collect();
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for &row in ctx.dead_rows {
        match blocks.last_mut() {
            Some((_, b)) if (*b..row).all(|r| r == *b || !observed_rows.contains(&r) && !ctx.dead_rows.contains(&r)) || *b == row => *b = row + 1,
            _ => blocks.push((row, row + 1)),
        }
    }
    let last_row = observed_rows.iter().next_back().copied().unwrap_or(0);
    for (_, b) in blocks.iter_mut() {
        while *b < last_row && !observed_rows.contains(b) && !ctx.run_rows.contains(b) { *b += 1; }
    }
    for (lane, by_row) in rows.iter_mut() {
        for &(a, b) in &blocks {
            let runtime = |row: usize| held_by_run.get(&(lane.clone(), row)).copied().filter(|&i| runs[i].sites.rule != "checked");
            if let Some(i) = a.checked_sub(1).and_then(runtime).filter(|&i| runs[i].to >= b) {
                let run = &runs[i];
                jumps.entry(lane.clone()).or_default().push((a - 1, b, run.state.clone(), run.leg.to_owned(), RowSites { rule: "jump", ..run.sites }));
                by_row.remove(&(a - 1));
            }
            for row in a..b {
                if runtime(row).is_some() { by_row.remove(&row); }
            }
        }
    }
    // (`break 'out Some(if b { x } else { y })`: the inner arms meet again
    // before the `break`. What it carries on is the state they meet in.)
    let met: Vec<(Leg, usize, usize)> = break_jumps.iter().filter(|j| crate::text_oracle::v2::enabled() && j.5.rule == "break_port")
        .map(|j| (j.4.clone(), j.1, j.2)).collect();
    let break_jumps: Vec<BreakJump> = break_jumps.into_iter().filter(|j| j.5.rule != "break_port"
        || !arm_of(branches, &j.4).is_some_and(|a| !a.leaves_branch())
        || !met.iter().any(|(l, a, b)| (*a, *b) == (j.1, j.2) && extends(&j.4, l))).collect();
    // (One line for one `break`: the route from the arm's own lane also
    // stands for the arms' common leg going on past the loop.)
    let own_route: Vec<(Leg, usize, usize)> = break_jumps.iter().filter(|j| crate::text_oracle::v2::enabled() && j.5.rule == "break_port")
        .map(|j| (j.4.clone(), j.1, j.2)).collect();
    for (lane, from, to, state, leg, sites) in break_jumps {
        // (Two legs that part at a fork the place isn't divided at take
        // the same way out.)
        if sites.rule == "break_port" && crate::text_oracle::v2::enabled() && jumps.get(&lane).is_some_and(|js| js.iter()
            .any(|(a, b, s, _, r)| r.rule == "break_port" && (*a, *b) == (from, to) && *s == state)) { continue; }
        // (Nor twice where the arm's path is read both by itself and as
        // nested in the arms before it.)
        if sites.rule == "break_port" && own_route.iter().any(|(l, a, b)| *a == from && *b == to && extends(l, &leg)) { continue; }
        if sites.rule == "loop_exit" && own_route.iter().any(|(l, a, b)| *a == from && *b == to && extends(l, &leg)) { continue; }
        jumps.entry(lane).or_default().push((from, to, state, leg, sites));
    }
    for (lane, by_row) in rows {
        let Some(entry) = out.get_mut(&lane) else { continue };
        // (t5b, K51: a reference no longer used that is itself borrowed,
        // `v.extend([&s.0])`: the place stays lent until that loan ends,
        // and its line reaches the release.)
        let by_row = by_row.into_iter().filter(|(_, (s, _, _))| live_value(s) || s.has_value() && (s.shared || s.mutable));
        let fork_row = entry.arm.as_ref().and_then(|a| branches.get(&a.branch)).and_then(|b| b.fork);
        let mut spans: Vec<LaneSpan> = Vec::new();
        for (row, (state, leg, sites)) in by_row {
            // (A `break`'s edge is a span of its own: where it passes its
            // loop's end, the loop's exit is marked.)
            if let Some(last) = spans.last_mut().filter(|s| s.to == row && s.state == state && s.sites.rules.contains(&"break") == (sites.rule == "break")) {
                last.to = row + 1;
                last.pieces.push((row, leg.clone(), sites.from, sites.to));
                last.sites.absorb(sites);
                if let Some(site) = sites.from { last.row_sites.push((row, site)); }
                continue;
            }
            let continues = spans.last().is_some_and(|s| s.to == row);
            let dot = boundaries.iter().any(|b| b.row == row && (b.selection.is_dot() || !b.effects.is_empty())
                && lane_of(branches, &b.leg, row, true) == lane);
            let joined = ctx.lanes_of.iter().any(|(key, l)| *l == lane && branches[key].join == Some(row));
            let arrival = if dot { Arrival::Boundary }
                else if fork_row == Some(row) { Arrival::Fork }
                else if joined { Arrival::Join }
                else if !continues && ctx.carried.get(&leg).is_some_and(|c| c.iter().any(|c| c.row == row)) { Arrival::Carried }
                else { Arrival::Seam };
            spans.push(LaneSpan { before_latch: None, from: row, to: row + 1, state, pieces: vec![(row, leg.clone(), sites.from, sites.to)], leg, arrival, jump: false, sites: SpanSites::of(sites),
                row_sites: sites.from.map(|s| vec![(row, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        for (from, to, state, leg, sites) in jumps.remove(&lane).unwrap_or_default().into_iter().filter(|(_, _, s, _, _)| live_value(s)) {
            spans.push(LaneSpan { before_latch: None, from, to, state, leg, arrival: Arrival::Boundary, jump: true, sites: SpanSites::of(sites),
                pieces: vec![], row_sites: sites.from.map(|s| vec![(from, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        spans.sort_by_key(|sp| (sp.from, sp.to));
        entry.spans = spans;
    }
    // (A lane none of whose rows is held, only jumped beside.)
    for (lane, list) in jumps {
        let Some(entry) = out.get_mut(&lane) else { continue };
        for (from, to, state, leg, sites) in list.into_iter().filter(|(_, _, s, _, _)| live_value(s)) {
            entry.spans.push(LaneSpan { before_latch: None, from, to, state, leg, arrival: Arrival::Boundary, jump: true, sites: SpanSites::of(sites),
                pieces: vec![], row_sites: sites.from.map(|s| vec![(from, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        entry.spans.sort_by_key(|sp| (sp.from, sp.to));
    }
    // geo7a2 (D48): an exit fork's stub leaves the lane the fork leaves on
    // the exit's row and ends at the exit's mark there.
    for (key, parent) in ctx.lanes_of {
        let b = &branches[key];
        let Some(first) = b.fork.filter(|_| cells::stub_fork(b.why)) else { continue };
        for arm in b.arms.iter().filter(|a| a.exit_stub) {
            // (geo9: each exit's stub from its own row, `PlaceArm::stub_row`.)
            let fork = arm.stub_row.unwrap_or(first);
            let held = out.get(parent).and_then(|l| l.spans.iter().find(|sp| !sp.jump && sp.from <= fork && fork <= sp.to))
                .filter(|sp| live_value(&sp.state)).map(|sp| (sp.state.clone(), sp.sites.from, sp.sites.to));
            let label = parent.child(*key, arm.index);
            let Some(entry) = out.get_mut(&label) else { continue };
            let end_row = arm.rows.map_or(b.join.unwrap_or(fork), |(first, _)| first).max(fork);
            if entry.spans.iter().any(|sp| sp.from <= fork && fork <= sp.to) {
                // (An edge fork's stub goes on to its end's mark, over the
                // rows of the body its path never runs.)
                if let Some(last) = entry.spans.iter_mut().filter(|sp| b.why == cells::EDGE_FORK && !sp.jump && sp.from <= end_row && live_value(&sp.state)).max_by_key(|sp| sp.to) {
                    last.to = last.to.max(end_row);
                }
                continue;
            }
            let Some((state, origin, end)) = held else { continue };
            let leg = arm.legs.first().cloned().unwrap_or_else(|| label.clone());
            let to = if b.why == cells::EDGE_FORK { end_row } else { fork };
            entry.spans.push(LaneSpan { before_latch: None, from: fork, to, state, leg, arrival: Arrival::Fork, jump: false,
                sites: SpanSites { from: origin, to: end, rules: vec!["exit_stub"], ..SpanSites::default() }, pieces: vec![], row_sites: Vec::new(), cells: Vec::new() });
            entry.spans.sort_by_key(|sp| (sp.from, sp.to));
        }
    }
}

/// Builds the per-lane continuous spans for one place from its per-leg
/// observations, branches, boundaries, loops, and dead-code sets.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lane_plan(
    per_leg: &BTreeMap<Leg, Vec<Observation>>, join_sites: &BTreeMap<BranchId, BTreeSet<SiteId>>, exit_sites: &BTreeSet<SiteId>,
    after_loop_sites: &BTreeSet<SiteId>,
    dead_sites: &BTreeSet<SiteId>, dead_rows: &BTreeSet<usize>, run_rows: &BTreeSet<usize>, branches: &mut BTreeMap<BranchId, PlaceBranch>,
    boundaries: &[ModelBoundary], carried: &BTreeMap<Leg, Vec<Carried>>, loop_body: &BTreeMap<BranchId, (usize, usize)>, loops: &[LoopSpan],
    stops: &BTreeSet<usize>, merge_sites: &BTreeSet<SiteId>, site_loans: &BTreeMap<SiteId, BTreeSet<(usize, bool)>>,
    past: &dyn Fn(&Observation, usize) -> bool, dropped_at: &dyn Fn(&Observation, usize) -> Option<SiteId>, while_tests: &BTreeSet<BranchId>,
) -> BTreeMap<Leg, PlaceLane> {
    let lanes_of = assign_branch_lanes(per_leg, dead_sites, dead_rows, branches, boundaries);
    let branches: &BTreeMap<BranchId, PlaceBranch> = branches;
    let per_leg_owned = normalize_leg_observations(per_leg, branches, boundaries);

    let mut out: BTreeMap<Leg, PlaceLane> = BTreeMap::new();
    out.insert(Leg::default(), PlaceLane { parent: None, arm: None, spans: Vec::new() });
    for (key, parent) in &lanes_of {
        let exit_fork = cells::stub_fork(branches[key].why);
        for arm in branches[key].arms.iter().filter(|a| !exit_fork || a.exit_stub) {
            let label = parent.child(*key, arm.index);
            out.insert(label, PlaceLane { parent: Some(parent.clone()), arm: Some(ArmId { branch: key.clone(), index: arm.index }), spans: Vec::new() });
        }
    }

    let ctx = LanePlanCtx {
        per_leg: &per_leg_owned,
        join_sites,
        exit_sites,
        after_loop_sites,
        dead_sites,
        dead_rows,
        run_rows,
        branches,
        boundaries,
        carried,
        loop_body,
        loops,
        stops,
        merge_sites,
        site_loans,
        lanes_of: &lanes_of,
        past,
        dropped_at,
        while_tests,
    };

    let mut runs: Vec<Run<'_>> = Vec::new();
    let mut break_jumps: Vec<BreakJump> = Vec::new();
    for (leg, points) in ctx.per_leg {
        let forked_at = leg_arm_list(leg).iter().filter_map(|(c, _)| branches.get(c)?.split).max().unwrap_or(0);
        collect_leg_step_runs(&ctx, leg, points, forked_at, &mut runs, &mut break_jumps);
        collect_leg_edge_runs(&ctx, leg, points, forked_at, &mut runs, &mut break_jumps);
    }
    collect_receipt_latch_and_tail_runs(&ctx, &mut runs);

    let resolution = resolve_lane_rows(&ctx, &runs, &out);
    build_lane_spans(&ctx, &runs, resolution, break_jumps, &mut out);
    out
}
