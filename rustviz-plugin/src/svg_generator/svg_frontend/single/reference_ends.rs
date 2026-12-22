//! A reference trunk can represent several arms. A use on one of
//! them must not prolong another arm's stroke past a conflicting
//! operation. The reference bracket follows the same active runs.
use super::*;
use crate::facts::draw_model::{LaneSpan, Observation};

fn live(o: &Observation) -> Option<bool> {
    o.state.as_ref()?.reference_live
}

// Use adjacent observations of the same leg. Include the interval
// leading into a replacement, but not the replacement itself.
fn ended(points: &[Observation]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    let mut last = None;
    for o in points {
        match live(o) {
            Some(false) => {
                start.get_or_insert(o.row);
                last = Some(o.row);
            }
            Some(true) => {
                if let Some(lo) = start.take() {
                    runs.push((lo, o.row));
                }
                last = None;
            }
            None => {}
        }
    }
    if let (Some(lo), Some(hi)) = (start, last) {
        runs.push((lo, hi));
    }
    runs
}

/// The stretches of the span an arm leaves without the reference, and
/// those of them another path still crosses with it.
#[derive(Default)]
pub(super) struct Inactive {
    pub rows: Vec<(usize, usize)>,
    pub passed: Vec<(usize, usize)>,
}

pub(super) fn inactive(
    cc: &ColCtx<'_>,
    lane: &Leg,
    span: &LaneSpan,
    dots: &BTreeMap<(Leg, usize), DotEntry>,
) -> Inactive {
    if !lane.is_empty()
        || !cc.rap.is_ref()
        || span.state.reference_live != Some(true)
        || cc.place.plan.lanes.len() != 1
        || cc.place.locals.len() != 1
        || !crate::text_oracle::v2::enabled()
    {
        return Inactive::default();
    }
    let Some(&local) = cc.place.locals.first() else {
        return Inactive::default();
    };
    let nll = &cc.body.model.nll_rows;
    let Some(candidates) = nll.invalidations.get(&local) else {
        return Inactive::default();
    };
    let obs = &cc.place.observations;
    let mut gaps = Vec::new();
    let mut passed: Vec<(usize, usize)> = Vec::new();
    for (leg, points) in obs.iter().filter(|(l, _)| !l.is_empty()) {
        let writes: BTreeSet<_> = points
            .iter()
            .filter(|o| {
                o.row >= span.from
                    && o.row < span.to
                    && o.at.is_some_and(|at| candidates.contains(&at))
                    && live(o) == Some(false)
            })
            .map(|o| o.row)
            .collect();
        if writes.is_empty() {
            continue;
        }
        let mut arm = leg.clone();
        while !arm.is_empty() {
            let Some(data) = obs.get(&arm) else { break };
            for (mut lo, hi) in ended(data) {
                if lo >= hi {
                    continue;
                }
                if arm == *leg {
                    let Some(&cut) = writes.range(lo..hi).next() else {
                        continue;
                    };
                    // Two arms can share the switch's source row.
                    // Leave the other arm intact through its own
                    // receipt and continue, then resume on this leg.
                    let previous = obs
                        .values()
                        .flatten()
                        .filter(|o| o.row < cut && live(o) == Some(true))
                        .map(|o| o.row)
                        .max()
                        .unwrap_or(span.from);
                    if lo < previous {
                        lo = data
                            .iter()
                            .find(|o| previous <= o.row && o.row <= cut && live(o) == Some(false))
                            .map_or(cut, |o| o.row);
                    }
                } else if writes.range(..lo).next().is_none() {
                    // At an enclosing merge, only an interval after
                    // the invalidation can inherit that restriction.
                    continue;
                }
                if !obs
                    .values()
                    .flatten()
                    .any(|o| lo < o.row && o.row < hi && live(o) == Some(true))
                {
                    // A diverging arm ends at its terminator. The
                    // surviving arm starts at its own first live
                    // observation, which can be on the closing brace.
                    let resume = obs
                        .values()
                        .flatten()
                        .filter(|o| hi <= o.row && o.row <= span.to && live(o) == Some(true))
                        .map(|o| o.row)
                        .min()
                        .unwrap_or(hi);
                    gaps.push((lo, resume));
                    // The path into another arm that uses it from there.
                    // It leaves where the branch parts the two.
                    let parts = obs
                        .iter()
                        .filter(|(l, ps)| {
                            !l.0.starts_with(&arm.0)
                                && ps.iter().any(|o| o.row == resume && live(o) == Some(true))
                        })
                        .filter_map(|(l, _)| arm.0.iter().find(|a| !l.0.contains(a)))
                        .map(|(key, _)| cc.place.plan.branches.get(key).and_then(|b| b.fork))
                        .map(|fork| fork.map_or(lo, |f| f.max(span.from).min(lo)))
                        .min();
                    if let Some(from) = parts {
                        passed.push((from, resume));
                    }
                }
            }
            arm.0.pop();
        }
    }
    if gaps.is_empty() {
        return Inactive::default();
    }
    // (One inside the other are two paths: each has its own way around.)
    passed.sort_unstable_by_key(|&(from, to)| (from, std::cmp::Reverse(to)));
    passed.dedup_by(|b, a| {
        let same = b == a || a.0 < b.0 && b.0 < a.1 && a.1 < b.1;
        if same {
            a.1 = a.1.max(b.1);
        }
        same
    });
    // An unused sibling's conditional end can be displayed later
    // than the last direct use. Leave that dot and its words alone.
    let in_run = |l: &Leg, r: usize| l == lane && span.from <= r && r <= span.to;
    let last = dots
        .iter()
        .filter(|((l, r), d)| in_run(l, *r) && d.at.iter().any(|&at| nll.reads(at, local)))
        .map(|((_, r), _)| *r)
        .max();
    if let Some(cut) = last.filter(|cut| span.from < *cut && *cut < span.to) {
        let receipt = dots.iter().any(|((l, r), d)| {
            in_run(l, *r)
                && *r > cut
                && d.events
                    .iter()
                    .any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))
        });
        let later_use = obs.values().flatten().any(|o| {
            o.row > cut && o.row <= span.to && o.at.is_some_and(|at| nll.reads(at, local))
        });
        if !receipt && !later_use {
            gaps.push((cut, span.to));
        }
    }
    Inactive { rows: gaps, passed }
}

/// How far out the way around `(from, to)` runs: past those inside it.
pub(super) fn level(spans: &[LaneSpan], from: usize, to: usize) -> usize {
    spans
        .iter()
        .filter(|s| s.sites.rules == ["other_arm"] && (s.from, s.to) != (from, to))
        .filter(|s| from <= s.from && s.to <= to)
        .map(|s| 1 + level(spans, s.from, s.to))
        .max()
        .unwrap_or(0)
}
