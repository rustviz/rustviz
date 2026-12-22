//! `loop { match s { Done(t) => break t, .. } }`: the arm that takes the
//! value ends the loop. Past the move its path runs beside the join the other
//! arms go round from, and lands where the line goes on after the loop.
use super::*;
use crate::facts::table::Init;

pub(super) fn land(
    cc: &ColCtx<'_>,
    cs: &mut ColState<'_>,
    a: &SiteLayout,
    strokes: &mut Vec<((f64, f64), (f64, f64))>,
    row: &impl Fn(usize) -> Option<(usize, i64)>,
) {
    for key in &cc.forked {
        let branch = &cc.plan[*key];
        let Some(join) = branch.join else { continue };
        let parent = branch.lane.clone().unwrap_or_default();
        let px = a.x_of(&parent);
        for arm in &branch.arms {
            let lane = arm_lane(&parent, key, arm.index);
            let (Some(latch), [exit], Some((first, _))) =
                (arm.breaks_to, arm.exits.as_slice(), arm.rows)
            else {
                continue;
            };
            let x = a.x_of(&lane);
            // The last thing on this lane is the move its pattern makes.
            let Some((&(_, q), dot)) = cs.at.iter().rfind(|((l, r), _)| *l == lane && *r <= latch) else {
                continue;
            };
            let binds = dot.events.contains(&"move")
                && dot.at.iter().any(|loc| cc.body.model.committed_arms.get(loc) == Some(&(**key, arm.index)));
            if !binds || first != q || *exit < q || q == join || x == px {
                continue;
            }
            // Only the part of the line past the loop, and only where every
            // other arm goes round: its paint knows if a part is left.
            let Some(after) = cc.place.plan.lanes.get(&parent).and_then(|l| {
                l.spans.iter().find(|s| {
                    s.from == join && s.before_latch.as_ref().is_some_and(|pass| pass.0 == latch)
                })
            }) else {
                continue;
            };
            if after.state.init != Init::Partly
                || branch.arms.iter().any(|o| o.index != arm.index && o.latch_row != Some(latch))
            {
                continue;
            }
            let (Some((r0, _)), Some((r1, base)), Some(&low)) =
                (row(q), row(latch), a.dots.get(&(lane.clone(), q)))
            else {
                continue;
            };
            let Some(moved) = cs.trunk_lines.iter().find_map(|(state, line, (from, _), _, _, sites)| {
                (*from == latch && line.x1 == px && line.y1 == base
                    && *sites == (after.sites.from, after.sites.to))
                    .then(|| state.clone())
            }) else {
                continue;
            };
            let corner = base - SLANT;
            if low >= corner {
                continue;
            }
            let sites = (dot.identity.sites.first().copied(), after.sites.to);
            for (from, to) in [((x, low), (x, corner)), ((x, corner), (px, base))] {
                let (p1, p2) = ((from.0, from.1 as f64), (to.0, to.1 as f64));
                strokes.push((p1, p2));
                cs.arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                    seg: layout::BranchSeg {
                        paint_only: true,
                        p1,
                        p2,
                        state: moved.clone(),
                        title: String::new(),
                        inactive_arm: None,
                        own_row: false,
                        rows: (r0, r1),
                        provenance: Some(rv_attrs::Provenance::lane(&lane)),
                    },
                    is_jump: true,
                    sites,
                });
            }
        }
    }
}
