//! A conditional break can be a single line, with the other break
//! on the fallthrough path. A fork collapsed onto its own join then
//! projects the loan from one edge onto the other. When the two MIR
//! edges disagree, use the enclosing loop exit as the display join.
use super::*;

pub(super) fn divide(
    i: &PlaceInput<'_>,
    key: BranchId,
    b: &mut PlaceBranch,
    lanes: &mut BTreeMap<Leg, Vec<Observation>>,
    boundaries: &mut [ModelBoundary],
) -> Option<SiteId> {
    let [early, later] = b.arms.as_slice() else {
        return None;
    };
    let fork = b.fork?;
    let stop = early.breaks_to?;
    if b.forks
        || b.join != Some(fork)
        || !b.parent.0.is_empty()
        || !later.observed
        || later.rows.is_some()
        || early.rows != Some((fork, fork))
        || stop <= fork + 1
        || !i
            .routes
            .loops
            .iter()
            .any(|l| l.ends && !l.goes_round && l.head <= fork && l.end == stop)
        || !boundaries.iter().any(|v| {
            v.row == fork
                && v.leg.0.contains(&(key, early.index))
                && v.effects.contains(&EffectKind::Borrow)
        })
    {
        return None;
    }

    let [leg] = early.legs.as_slice() else {
        return None;
    };
    let taken = lanes.get(leg)?.last()?.state.as_ref()?;
    let clear = later.exit.as_ref()?;
    if !taken.mutable
        || taken.reference_live != Some(true)
        || clear.mutable
        || b.fork_cell.as_ref() != Some(clear)
        || taken.init != clear.init
        || taken.partial != clear.partial
    {
        return None;
    }
    let parent = lanes.get(&b.parent)?;
    let pos = parent
        .iter()
        .position(|o| o.row > fork && o.row < stop && o.state.as_ref() == Some(taken))?;
    let at = parent[pos].at?;
    if parent.get(pos + 1).is_some_and(|o| o.row < stop) {
        return None;
    }
    let (_, _, _, edges) = i.targets.iter().find(|(to, _, _, _)| *to == at)?;
    // Demand a single arrival from each arm and the same permissions
    // on the actual break edges as on the two outgoing lanes.
    let edge = |arm: &PlaceArm, expected: &Permission| {
        edges.iter().any(|&point| {
            matches!(point, SegmentPoint::Edge{to,..} if to==at)
                && i.samples.iter().any(|s| {
                    s.output == point
                        && s.leg
                            .iter()
                            .any(|a| branch_key(a.branch) == key && a.index == arm.index)
                })
                && i.table
                    .row_plan_cell(i.function, i.column, point)
                    .is_some_and(|c| &Drawn::of(c.cell).permission() == expected)
        })
    };
    if edges.len() != 2 || !edge(early, taken) || !edge(later, clear) {
        return None;
    }
    let cell = taken.clone();
    let join = boundaries
        .iter_mut()
        .find(|v| v.structure == "join" && v.branch == Some(key))?;
    let merged = &mut lanes.get_mut(&b.parent)?[pos];
    // Keep the target's actual MIR site. Only its display row changes.
    join.row = stop;
    merged.row = stop;
    b.forks = true;
    b.why = "distinct loans on break edges";
    b.join = Some(stop);
    b.join_cell = merged.state.clone();
    b.arms[0].exit = Some(cell);
    for arm in &mut b.arms {
        arm.rejoins = true;
        arm.rows = Some((fork, stop));
    }
    Some(merged.site)
}
