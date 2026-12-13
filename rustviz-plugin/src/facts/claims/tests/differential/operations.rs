//! Name safety is checked against executed switches, including bypasses.
//! A conservative refusal need not name every representable condition.
use super::*;
fn conflict(p: &Path, g: &Graph, i: usize, x: Guard) -> bool {
    if p.matches(g, i, x) {
        return false;
    }
    let (epoch, at) = match x {
        Guard::Edge { epoch, at, .. } => (epoch, at),
        Guard::LatchExit { lp, visit, at, .. } | Guard::LatchAgain { lp, visit, at, .. } => (Epoch::In(lp, visit), at),
        Guard::Skipped { .. } => return false,
        _ => return true,
    };
    !p.matches(g, i, Guard::Skipped { epoch, at })
}
pub(super) fn check_name(g: &Graph, p: &Path, i: usize, hit: bool, guards: &[Guard], prefix: bool, complement: bool) {
    if prefix && !hit {
        assert!(guards.iter().any(|&x| conflict(p, g, i, x)), "false prefix {guards:?}")
    }
    if complement && hit {
        assert!(guards.iter().all(|&x| p.matches(g, i, x)), "false complement")
    }
}
pub(super) fn naming(
    s: &Support,
    g: &Graph,
    paths: &[Path],
    events: &[Location],
    guards: &[Guard],
    prefix: bool,
    complement: bool,
) {
    for p in paths {
        let hit = p.steps.iter().any(|x| events.contains(&x.0));
        verify(g, p, 0, 0, s, hit);
        check_name(g, p, 0, hit, guards, prefix, complement);
    }
}
struct Incoming(Location);
impl Monitor for Incoming {
    type S = ();
    fn init(&self) {}
    fn step(&self, _: Cut, via: Option<(Location, BranchValue)>, ph: Phase, _: &()) -> Step<()> {
        if ph != Phase::Inside {
            Step::Continue(())
        } else if via.is_some_and(|x| x.0 == self.0) {
            Step::Yes
        } else {
            Step::No
        }
    }
    fn at_end(&self, _: &()) -> bool {
        false
    }
}
pub(super) fn shared_cut(actual: bool, expected: bool) {
    assert_eq!(actual, expected, "permission at shared cut")
}
fn joins(f: &BodyFacts, g: &Graph, paths: &[Path], d: &Domain, stats: &mut Stats) {
    if g.view != View::Borrowck {
        return;
    }
    let mut arrivals = BTreeMap::<_, BTreeSet<_>>::new();
    for p in paths {
        for pair in p.steps.windows(2) {
            if pair[1].0.statement_index == 0 {
                arrivals.entry(pair[1].0).or_default().insert(pair[0].0);
            }
        }
    }
    for (to, edges) in arrivals.into_iter().filter(|(_, x)| x.len() > 1) {
        let from = *edges.first().unwrap();
        let w = MarkWitness::Union(edges.iter().map(|&e| MarkWitness::Edge(e, to)).collect());
        let dom = Domain { witness: w, ..d.clone() };
        let s = solve(f, &dom, &Incoming(from), Budget::default());
        shared_cut(s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)), false);
        let mut seen = vec![0; s.atoms.len()];
        for (j, &source) in edges.iter().enumerate() {
            assert!(s.checker_asserts(j as u32, &Predicate::State(fam3::P::Restricted)));
            for p in paths {
                for (i, pair) in p.steps.windows(2).enumerate() {
                    if pair[0].0 == source && pair[1].0 == to {
                        let k = verify(g, p, i + 1, j as u32, &s, source == from);
                        seen[k] |= if source == from { 1 } else { 2 };
                    }
                }
            }
        }
        complete(&s, &seen, stats);
        stats.checker_joins += 1;
    }
}
/// A finite return disproves non-return. A permanently pending path
/// witnesses true, exercising the positive at_end case in selected SCCs.
struct NeverReturns<'a>(&'a Graph);
impl Monitor for NeverReturns<'_> {
    type S = ();
    fn init(&self) {}
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
        let b = &self.0.blocks[cut.at().block.index()];
        if b.returns && cut.at().statement_index + 1 == b.len {
            Step::No
        } else {
            Step::Continue(())
        }
    }
    fn at_end(&self, _: &()) -> bool {
        true
    }
}
pub(super) fn audit(f: &BodyFacts, g: &Graph, paths: &[Path], entry: &Domain, stats: &mut Stats) {
    if paths.is_empty() {
        return;
    }
    joins(f, g, paths, entry, stats);
    mixed(f, g, paths, entry, stats);
    if !g.loops.is_empty() {
        let s = solve(f, entry, &NeverReturns(g), Budget::default());
        let mut seen = vec![0; s.atoms.len()];
        for p in paths {
            let answer = p.cycle.is_some() || !g.blocks[p.steps.last().unwrap().0.block.index()].returns;
            let j = verify(g, p, 0, 0, &s, answer);
            if !s.maybe.contains(&j) || !p.speculative(g) {
                seen[j] |= if answer { 1 } else { 2 };
            }
            stats.cycle_checks += usize::from(p.cycle.is_some());
        }
        complete(&s, &seen, stats);
    }
    // Prefer the first observed header, otherwise an interior cut.
    let head = g.loops.keys().find(|h| paths.iter().any(|p| p.steps.iter().any(|s| s.0.block == h.0))).copied();
    let Some(at) = head.map(|h| h.0.start_location()).or_else(|| paths[0].steps.get(1).map(|s| s.0)) else { return };
    let d = Domain { witness: MarkWitness::Point(Cut::At(at)), ..entry.clone() };
    let Some(a) = paths.iter().find_map(|p| {
        let i = p.steps.iter().position(|x| x.0 == at)?;
        p.steps[i + 1..]
            .iter()
            .map(|s| s.0)
            .find(|l| l.block != at.block && head.is_none_or(|h| g.loops[&h].contains(&l.block)))
            .or_else(|| p.steps.get(i + 1).map(|s| s.0))
    }) else {
        return;
    };
    let b = paths
        .iter()
        .flat_map(|p| &p.steps)
        .map(|s| s.0)
        .find(|l| l.block != a.block && l.block != at.block)
        .unwrap_or(a);
    let solve_hit = |l| solve(f, &d, &Hit(l, Phase::After), Budget::default());
    let x = solve_hit(a);
    let y = solve_hit(b);
    let (u, v) = x.refine(&y);
    assert_eq!(u.atoms, v.atoms);
    let src = Domain { witness: MarkWitness::Point(Cut::At(a)), ..entry.clone() };
    let s = solve(f, &src, &Hit(a, Phase::Inside), Budget::default());
    let event = s.rebase(f, &src, &d, PredKind::EventAtMark);
    let state = s.rebase(f, &src, &d, PredKind::State);
    let supports = [&x, &y, &u, &v, &event, &state];
    let mut seen = supports.map(|s| vec![0; s.atoms.len()]);
    // Include a condition taken directly from the independent CFG,
    // even when the candidate has folded that switch into an aggregate.
    let mut candidates = BTreeSet::new();
    for (bb, block) in g.blocks.iter().enumerate().filter(|(_, b)| b.exits.len() > 1) {
        let l = loc(bb, block.len - 1);
        let epoch = if let Some(h) = head.filter(|h| g.loops[h].contains(&l.block)) {
            Epoch::In(h, Visit::Current)
        } else if !g.loops.values().any(|bs| bs.contains(&l.block)) {
            Epoch::Outside
        } else {
            continue;
        };
        candidates.insert(vec![Guard::Edge { epoch, at: l, value: block.exits[0].0 }]);
        break;
    }
    let names = [&x, &y].map(|s| {
        let mut names = candidates.clone();
        names.insert(vec![]);
        for atom in &s.atoms {
            names.insert(atom.guards.clone());
            names.extend(atom.guards.iter().map(|&x| vec![x]));
        }
        names
            .into_iter()
            .map(|gs| (s.can_name(PredKind::State, &gs, false), s.can_name(PredKind::State, &gs, true), gs))
            .collect::<Vec<_>>()
    });
    stats.name_cuts += 1;
    if at != loc(0, 0) && a != loc(0, 0) && head.is_none() {
        let entry_hit = solve(f, entry, &Hit(a, Phase::After), Budget::default());
        for gs in &candidates {
            naming(
                &entry_hit,
                g,
                paths,
                &[a],
                gs,
                entry_hit.can_name(PredKind::State, gs, false),
                entry_hit.can_name(PredKind::State, gs, true),
            );
            stats.names += paths.len();
        }
        stats.name_cuts += usize::from(!candidates.is_empty());
    }
    for p in paths {
        for i in 0..p.cycle.unwrap_or(p.steps.len()) {
            if p.steps[i].0 != at {
                continue;
            }
            let hit = p.steps[i + 1..].iter().any(|s| s.0 == a);
            let alt = p.steps[i + 1..].iter().any(|s| s.0 == b);
            let passage = if let Some(h) = head {
                p.steps[i..]
                    .iter()
                    .enumerate()
                    .take_while(|(j, s)| *j == 0 || s.0 != at && g.loops[&h].contains(&s.0.block))
                    .any(|(_, s)| s.0 == a)
            } else {
                p.steps.iter().any(|s| s.0 == a)
            };
            for (k, answer) in [hit, alt, hit, alt, passage, at == a].into_iter().enumerate() {
                let j = verify(g, p, i, 0, supports[k], answer);
                seen[k][j] |= if answer { 1 } else { 2 };
            }
            for (answer, gs) in [hit, alt].into_iter().zip(&names) {
                for (prefix, complement, guards) in gs {
                    check_name(g, p, i, answer, guards, *prefix, *complement);
                    stats.names += 1;
                }
            }
            stats.operation_paths += 1;
        }
    }
    for (k, s) in supports.iter().enumerate() {
        if k == 5 && at != a {
            assert!(!s.unknown.is_empty());
            continue;
        }
        complete(s, &seen[k], stats);
    }
    stats.operations += 1;
    stats.loop_ops += usize::from(head.is_some());
}

/// Take an actual join with different incoming histories. Carry the
/// predecessor event back to entry. The target has to preserve both
/// histories, including any bypass of the join itself.
fn mixed(f: &BodyFacts, g: &Graph, paths: &[Path], entry: &Domain, stats: &mut Stats) {
    if !g.loops.is_empty() {
        return;
    }
    let mut edges = BTreeMap::<_, BTreeSet<_>>::new();
    for p in paths {
        for w in p.steps.windows(2) {
            if w[1].0.statement_index == 0 {
                edges.entry(w[1].0).or_default().insert(w[0].0);
            }
        }
    }
    for (at, incoming) in edges.into_iter().filter(|(_, xs)| xs.len() > 1) {
        let from = *incoming.first().unwrap();
        let src = Domain { witness: MarkWitness::Point(Cut::At(at)), ..entry.clone() };
        let s = solve(f, &src, &Incoming(from), Budget::default());
        if s.yes.is_empty() || s.no.is_empty() {
            continue;
        }
        let r = s.rebase(f, &src, entry, PredKind::EventAtMark);
        let mut seen = vec![0; r.atoms.len()];
        for p in paths {
            let hit = p.steps.windows(2).any(|w| (w[0].0, w[1].0) == (from, at));
            if let Some(i) = p.steps.iter().position(|x| x.0 == at) {
                verify(g, p, i, 0, &s, hit);
            }
            let j = verify(g, p, 0, 0, &r, hit);
            seen[j] |= if hit { 1 } else { 2 };
            stats.mixed_checks += 1;
        }
        complete(&r, &seen, stats);
        stats.mixed_sources += 1;
        break;
    }
}
