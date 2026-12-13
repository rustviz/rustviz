//! Interpret real model witnesses in the enumerated traces. Sample the
//! first resolvable representative per shape per model, preferring a
//! store for the dots and a block transition for an arrival.
use super::*;
use MarkWitness::*;

fn starts(w: &MarkWitness, out: &mut Vec<(Cut, Option<Location>, Vec<Cut>)>) {
    match w {
        Route { at, .. } => out.push((*at, None, vec![])),
        Point(c) => out.push((*c, None, vec![])),
        Edge(a, b) => out.push((Cut::Before(*b), Some(*a), vec![])),
        Span { from, to } => out.extend(from.iter().map(|c| (*c, None, to.clone()))),
        Union(ws) => {
            for w in ws {
                starts(w, out)
            }
        }
    }
}

// Is this the requested boundary, and (for a span) does its interior
// include an assignment statement? At is the only step that executes an effect.
struct Probe<'a>(&'a Accesses, Vec<Cut>, bool);
impl Monitor for Probe<'_> {
    type S = bool;
    fn init(&self) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, started: &bool) -> Step<bool> {
        if ph != Phase::Inside {
            return Step::Continue(*started);
        }
        if !started && !self.1.contains(&cut) {
            return Step::No;
        }
        if !self.2 || matches!(cut,Cut::At(at) if !self.0[&at].call && self.0[&at].write.is_some()) {
            return Step::Yes;
        }
        Step::Continue(true)
    }
    fn at_end(&self, _: &bool) -> bool {
        false
    }
}
fn normal(g: &Graph, p: &Path, i: usize) -> bool {
    if g.blocks[p.steps[i].0.block.index()].returns {
        return true;
    }
    i + 1 < p.steps.len() && !matches!(p.steps[i].1, Imaginary | Unwind | CoroutineDrop)
}
fn writes(g: &Graph, p: &Path, i: usize, start: Cut, stops: &[Cut]) -> bool {
    let first = i + usize::from(matches!(start, Cut::AfterNormal(_)));
    for j in first..p.steps.len() {
        let at = p.steps[j].0;
        if stops.contains(&Cut::Before(at)) && (j != i || matches!(start, Cut::Before(_))) {
            break;
        }
        if at.statement_index + 1 < g.blocks[at.block.index()].len && g.actions[&at].write.is_some() {
            return true;
        }
        if stops.contains(&Cut::At(at)) || normal(g, p, j) && stops.contains(&Cut::AfterNormal(at)) {
            break;
        }
    }
    false
}
pub(super) fn check(g: &Graph, paths: &[Path], d: &Domain, s: &Support, stats: &mut Stats, kind: usize) {
    let mut obs = vec![];
    starts(&d.witness, &mut obs);
    let mut seen = vec![0; s.atoms.len()];
    for p in paths {
        for (id, (cut, via, stops)) in obs.iter().enumerate() {
            for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                if p.steps[i].0 != cut.at()
                    || via.is_some_and(|a| i == 0 || p.steps[i - 1].0 != a)
                    || matches!(cut, Cut::AfterNormal(_)) && !normal(g, p, i)
                {
                    continue;
                }
                if let Route { from, avoid, .. } = &d.witness {
                    if !on_route(p, i, *from, avoid) {
                        continue;
                    }
                }
                let truth = stops.is_empty() || writes(g, p, i, *cut, stops);
                let j = verify(g, p, i, id as u32, s, truth);

                seen[j] |= if truth { 1 } else { 2 };
                stats.observations[kind] += 1;
            }
        }
    }
    complete(s, &seen, stats);
}

/// Derive expected boundaries directly from the arena. A stand-alone
/// sample already carries a side; an effect has a separate successful exit.
fn site(m: &BodyModel, s: SiteId) -> Option<[MarkWitness; 3]> {
    let origin = &m.sites.get(s).origin;
    let instruction = |l, output| [Point(Cut::Before(l)), Point(Cut::At(l)), output];
    let p = match *origin {
        SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
            let o = &m.effect_ids[effect.0 as usize].0.occurrence;
            if o.exit.is_some() {
                return None;
            }
            return Some(instruction(o.at, o.successor.map_or(Point(Cut::AfterNormal(o.at)), |to| Edge(o.at, to))));
        }
        SiteOrigin::Mir { point, .. }
        | SiteOrigin::Point { point, .. }
        | SiteOrigin::Terminal { point, .. }
        | SiteOrigin::Control { point: Some(point), .. } => point,
        _ => return None,
    };
    Some(match p {
        SegmentPoint::Before(l) => instruction(l, Point(Cut::AfterNormal(l))),
        SegmentPoint::After(l) => std::array::from_fn(|_| Point(Cut::AfterNormal(l))),
        SegmentPoint::Edge { from, to } => std::array::from_fn(|_| Edge(from, to)),
    })
}
pub(super) fn arrow(r: &crate::facts::draw_model::ArrowRecord, w: &MarkWitness) {
    use crate::facts::draw_model::{Arrow, EffectSlot};
    let edge = r.edge.filter(|_| {
        matches!(r.arrow, Arrow::Release { .. })
            || r.call_result.is_some()
            || r.from_call.is_some()
            || matches!(r.effect.as_ref().map(|e| &e.slot), Some(EffectSlot::Result))
    });
    if let Some(e) = edge {
        assert_eq!(w, &Edge(e.from, e.to), "arrow edge")
    } else if let Some(at) = r.at {
        assert_eq!(w, &Point(Cut::At(at)), "arrow instruction")
    }
}
fn on_route(p: &Path, i: usize, from: SegmentPoint, avoid: &BTreeSet<Location>) -> bool {
    for j in (0..i).rev() {
        let (l, v) = p.steps[j];
        if match from {
            SegmentPoint::Before(a) => a == l,
            SegmentPoint::After(a) => a == l && !matches!(v, Imaginary | Unwind | CoroutineDrop),
            SegmentPoint::Edge { from, to } => from == l && p.steps[j + 1].0 == to,
        } {
            return true;
        }
        if l == p.steps[i].0 || avoid.contains(&l) {
            return false;
        }
    }
    false
}

pub(super) fn audit(f: &BodyFacts, m: &BodyModel, a: &Accesses, g: &Graph, paths: &[Path], stats: &mut Stats) {
    use MarkRef::*;
    let get = |mark| {
        let window = if matches!(mark, Stroke { .. }) { Window::Throughout } else { Window::At };
        let d = domain(f, m, mark, g.view, window);
        if g.view == View::Runtime {
            assert_eq!((d.body.clone(), d.witness.clone()), witness(m, mark));
        }
        d
    };
    let mut queries = vec![];
    let mut after = false;
    let mut call = false;
    for s in &m.sites.sites {
        let Some([a, b, c]) = site(m, s.id) else { continue };
        let ds = [get(DotInput(s.id)), get(DotEffect(s.id)), get(DotOutput(s.id))];
        assert_eq!(ds.each_ref().map(|d| d.witness.clone()), [a, b, c], "site {:?}", s.origin);
        let extra = match (&ds[0].witness, &ds[2].witness) {
            (Point(Cut::AfterNormal(_)), _) if !after => {
                after = true;
                true
            }
            (Point(Cut::Before(_)), Edge(..)) if !call => {
                call = true;
                true
            }
            _ => false,
        };
        if extra {
            queries
                .extend(ds.map(|d| (if after && matches!(d.witness, Point(Cut::AfterNormal(_))) { 8 } else { 9 }, d)))
        }
    }
    let dot = m
        .sites
        .sites
        .iter()
        .filter_map(|s| {
            let Point(Cut::At(l)) = site(m, s.id)?[1] else { return None };
            Some((s.id, l))
        })
        .min_by_key(|(_, l)| g.actions[l].write.is_none());
    if let Some((id, _)) = dot {
        let input = get(DotInput(id));
        let output = get(DotOutput(id));
        let union = Domain { witness: Union(vec![input.witness.clone(), output.witness.clone()]), ..input.clone() };
        queries.extend([(0, input), (1, get(DotEffect(id))), (2, output), (5, union)]);
    }
    let mut within = false;
    for e in &m.sites.edges {
        if e.role != crate::facts::draw_model::sites::FlowRole::Within {
            continue;
        }
        let Some([input, effect, output]) = site(m, e.to) else { continue };
        let d = get(Arrival { site: e.to, incoming: e.id });
        let expected = if matches!(m.sites.get(e.to).origin, SiteOrigin::Effect { .. }) {
            if matches!(output, Edge(..)) {
                output
            } else {
                effect
            }
        } else {
            input
        };
        assert_eq!(d.witness, expected, "within");
        if !within {
            queries.push((7, d));
            within = true
        }
    }
    let mut arrival = None;
    for e in &m.sites.edges {
        if e.role == crate::facts::draw_model::sites::FlowRole::Within {
            continue;
        }
        let d = get(Arrival { site: e.to, incoming: e.id });
        match &d.witness {
            Route { .. } => {
                arrival = Some(d);
                break;
            }
            Edge(a, b) if a.block != b.block => {
                arrival = Some(d);
                break;
            }
            Edge(..) => arrival = Some(d),
            Union(ws) if !ws.is_empty() => {
                queries.push((5, d));
                break;
            }
            _ => {}
        }
    }
    if let Some(d) = arrival {
        // Check sequences against the last intervening occurrence on
        // the place, independently of the producer's CFG traversal.
        if let Arrival { site: dst, incoming } = d.mark {
            let src = m.sites.get(m.sites.edges[incoming.0 as usize].from);
            if let (Some([_, _, out]), Some([Point(Cut::Before(target)), _, _])) = (site(m, src.id), site(m, dst)) {
                let from = match src.origin {
                    SiteOrigin::Mir { point, .. }
                    | SiteOrigin::Point { point, .. }
                    | SiteOrigin::Terminal { point, .. } => Some(point),
                    _ => match out {
                        Edge(from, to) => Some(SegmentPoint::Edge { from, to }),
                        _ => None,
                    },
                };
                if let Some(from) = from {
                    let blocked = m
                        .sites
                        .sites
                        .iter()
                        .filter(|s| s.place == src.place)
                        .filter_map(|s| {
                            if let SiteOrigin::Effect { effect, .. } = s.origin {
                                Some(m.effect_ids[effect.0 as usize].0.occurrence.at)
                            } else {
                                None
                            }
                        })
                        .collect();
                    for p in paths {
                        for i in 1..p.cycle.unwrap_or(p.steps.len()) {
                            if p.steps[i].0 != target {
                                continue;
                            }
                            let expected = on_route(p, i, from, &blocked);
                            let actual = match &d.witness {
                                Edge(a, b) => (*a, *b) == (p.steps[i - 1].0, target),
                                Route { from, avoid, at } => *at == Cut::Before(target) && on_route(p, i, *from, avoid),
                                _ => continue,
                            };
                            assert_eq!(actual, expected, "sequence {from:?} {target:?}");
                        }
                    }
                }
            }
        }
        queries.push((3, d))
    }
    let mut lanes = m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate();
    if let Some(d) = lanes.find_map(|(i, l)| {
        l.spans.iter().find_map(|s| {
            let d = get(Stroke { lane: LaneId(i as u32), from: s.sites.from?, to: s.sites.to? });
            if let Span { from, to } = &d.witness {
                let left = s.sites.from?;
                let idx = usize::from(matches!(
                    m.sites.get(left).origin,
                    SiteOrigin::Effect { .. } | SiteOrigin::Structural { .. }
                )) * 2;
                assert_eq!(site(m, left)?[idx], Point(from[0]));
                assert_eq!(site(m, s.sites.to?)?[0], Point(to[0]));
                Some(d)
            } else {
                None
            }
        })
    }) {
        queries.push((4, d))
    }
    let mut kinds = BTreeSet::new();
    for (i, r) in m.arrow_records.iter().enumerate() {
        let d = get(Arrow(ArrowId(i as u32)));
        arrow(r, &d.witness);
        if r.at.is_some() && kinds.insert(matches!(d.witness, Edge(..))) {
            queries.push((6, d))
        }
    }
    for (kind, d) in queries {
        let mut obs = vec![];
        starts(&d.witness, &mut obs);
        stats.shapes[match d.witness {
            Point(_) => 0,
            Edge(..) => 1,
            Span { .. } => 2,
            Union(_) => 3,
            Route { .. } => 4,
        }] += 1;
        for (c, _, _) in &obs {
            stats.cuts[match c {
                Cut::Before(_) => 0,
                Cut::At(_) => 1,
                Cut::AfterNormal(_) => 2,
            }] += 1
        }
        let probe = Probe(a, obs.iter().map(|x| x.0).collect(), d.window == Window::Throughout);
        let s = solve(f, &d, &probe, Budget::default());
        stats.marks[kind] += 1;
        stats.mark_unknown += usize::from(!s.unknown.is_empty());
        stats.mark_cutoffs += s.cutoffs;
        stats.mark_maybe += s.maybe.len();
        check(g, paths, &d, &s, stats, kind);
        if kind < 3 {
            let at = obs[0].0.at();
            if let Some(dst) = g.actions[&at].write {
                let r = solve(f, &d, &Assigned(a, dst, vec![at]), Budget::default());
                let mut seen = vec![0; r.atoms.len()];
                for p in paths {
                    for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                        if p.steps[i].0 != at
                            || obs[0].1.is_some_and(|v| i == 0 || p.steps[i - 1].0 != v)
                            || matches!(obs[0].0, Cut::AfterNormal(_)) && !normal(g, p, i)
                        {
                            continue;
                        }
                        let truth = matches!(obs[0].0, Cut::AfterNormal(_))
                            || p.steps[..i]
                                .iter()
                                .rev()
                                .find(|(l, branch)| {
                                    let e = &g.actions[l];
                                    *branch != Unwind && e.write.or(e.dead) == Some(dst)
                                })
                                .is_some_and(|(l, _)| *l == at);
                        let j = verify(g, p, i, 0, &r, truth);
                        seen[j] |= if truth { 1 } else { 2 };
                        stats.store_checks += 1;
                    }
                }
                complete(&r, &seen, stats);
                stats.stores += 1;
                stats.mark_unknown += usize::from(!r.unknown.is_empty());
                stats.mark_cutoffs += r.cutoffs;
                stats.mark_maybe += r.maybe.len();
            }
        }
    }
}
