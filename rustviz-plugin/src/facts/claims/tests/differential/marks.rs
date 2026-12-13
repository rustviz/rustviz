//! Interpret real model witnesses in the enumerated traces. Sample the
//! first resolvable representative per shape per model, preferring a
//! store for the dots and a block transition for an arrival.
use super::*;
use MarkWitness::*;

fn starts(w: &MarkWitness, out: &mut Vec<(Cut, Option<Location>, Vec<Cut>)>) {
    match w {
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
fn normal(p: &Path, i: usize) -> bool {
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
        if stops.contains(&Cut::At(at)) || normal(p, j) && stops.contains(&Cut::AfterNormal(at)) {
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
                    || matches!(cut, Cut::AfterNormal(_)) && !normal(p, i)
                {
                    continue;
                }
                let truth = stops.is_empty() || writes(g, p, i, *cut, stops);
                let j = verify(g, p, i, id as u32, s, truth);
                assert!(!s.unknown.contains(&j), "unresolved {d:?}");
                seen[j] |= if truth { 1 } else { 2 };
                stats.observations[kind] += 1;
            }
        }
    }
    for &j in &s.maybe {
        assert_eq!(seen[j], 3, "mixed {d:?}")
    }
    if g.loops.is_empty() {
        assert!(seen.iter().all(|v| *v != 0), "infeasible atom {d:?} {:?}", s.atoms);
    }
}

pub(super) fn audit(f: &BodyFacts, m: &BodyModel, a: &Accesses, g: &Graph, paths: &[Path], stats: &mut Stats) {
    use MarkRef::*;
    let get = |mark| {
        let window = if matches!(mark, Stroke { .. }) { Window::Throughout } else { Window::At };
        let d = domain(f, m, mark, g.view, window);
        assert_eq!((d.body.clone(), d.witness.clone()), witness(m, mark));
        d
    };
    let mut queries = vec![];
    let dot = m
        .sites
        .sites
        .iter()
        .filter_map(|s| {
            let Point(Cut::At(l)) = witness(m, DotEffect(s.id)).1 else { return None };
            Some((s.id, l))
        })
        .min_by_key(|(_, l)| g.actions[l].write.is_none());
    if let Some((id, _)) = dot {
        let input = get(DotInput(id));
        let output = get(DotOutput(id));
        let union = Domain { witness: Union(vec![input.witness.clone(), output.witness.clone()]), ..input.clone() };
        queries.extend([(0, input), (1, get(DotEffect(id))), (2, output), (5, union)]);
    }
    let mut arrival = None;
    for e in &m.sites.edges {
        if e.role == crate::facts::draw_model::sites::FlowRole::Within {
            continue;
        }
        let d = get(Arrival { site: e.to, incoming: e.id });
        match &d.witness {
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
        queries.push((3, d))
    }
    let mut lanes = m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate();
    if let Some(d) = lanes.find_map(|(i, l)| {
        l.spans.iter().find_map(|s| {
            let d = get(Stroke { lane: LaneId(i as u32), from: s.sites.from?, to: s.sites.to? });
            matches!(d.witness, Span { .. }).then_some(d)
        })
    }) {
        queries.push((4, d))
    }
    if let Some(i) = m.arrow_records.iter().position(|r| r.at.is_some()) {
        queries.push((6, get(Arrow(ArrowId(i as u32)))))
    }
    for (kind, d) in queries {
        let mut obs = vec![];
        starts(&d.witness, &mut obs);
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
                        if p.steps[i].0 != at || kind == 2 && !normal(p, i) {
                            continue;
                        }
                        let truth = kind == 2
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
                for &j in &r.maybe {
                    assert_eq!(seen[j], 3, "store {d:?}")
                }
                stats.stores += 1;
                stats.mark_unknown += usize::from(!r.unknown.is_empty());
                stats.mark_cutoffs += r.cutoffs;
                stats.mark_maybe += r.maybe.len();
            }
        }
    }
}
