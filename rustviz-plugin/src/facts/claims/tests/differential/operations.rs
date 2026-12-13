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
            seen[j] |= if answer { 1 } else { 2 };
            stats.cycle_checks += usize::from(p.cycle.is_some());
        }
        complete(&s, &seen, stats);
    }
    // Prefer the first observed header, otherwise an interior cut.
    let head = g.loops.keys().find(|h| paths.iter().any(|p| p.steps.iter().any(|s| s.0.block == h.0))).copied();
    let Some(at) = head.map(|h| h.0.start_location()).or_else(|| paths[0].steps.get(1).map(|s| s.0)) else {
        return;
    };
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
    let kinds = [
        Predicate::Borrow(fam1::P::LastUse),
        Predicate::State(fam3::P::Owns),
        Predicate::State(fam3::P::Restricted),
        Predicate::State(fam3::P::Permitted),
    ];
    let transported = kinds.each_ref().map(|pred| {
        let same = s.rebase(f, &src, &src, pred);
        assert_eq!((&same.atoms, &same.yes), (&s.atoms, &s.yes));
        s.rebase(f, &src, &d, pred)
    });
    let [event, state, restriction, permission] = &transported;
    let supports = [&x, &y, &u, &v, event, state, restriction, permission];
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
            .flat_map(|gs| {
                kinds.iter().enumerate().map(move |(index, pred)| {
                    let prefix = s.can_name(pred, &gs, false);
                    let complement = s.can_name(pred, &gs, true);
                    if index >= 2 && g.view == View::Borrowck {
                        assert!(!prefix && !complement)
                    }
                    (prefix, complement, gs.clone())
                })
            })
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
                entry_hit.can_name(&Predicate::State(fam3::P::Owns), gs, false),
                entry_hit.can_name(&Predicate::State(fam3::P::Owns), gs, true),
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
            for (k, answer) in [hit, alt, hit, alt, passage, at == a, at == a, at == a].into_iter().enumerate() {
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
        if k >= 5 && at != a {
            assert_eq!((s.unknown.len(), s.atoms.len()), (1, 1));
            continue;
        }
        complete(s, &seen[k], stats);
    }
    for count in &mut stats.kind_checks {
        *count += 1
    }
    stats.operations += 1;
    stats.loop_ops += usize::from(head.is_some());
}

/// Check a mixed event against the actual predecessor at each visit.
/// In a loop the destination is the start of the same header visit,
/// including visits that bypass this join. Prefer a non-header join.
fn mixed(f: &BodyFacts, g: &Graph, paths: &[Path], entry: &Domain, stats: &mut Stats) {
    let mut edges = BTreeMap::<_, BTreeSet<_>>::new();
    for p in paths {
        for w in p.steps.windows(2) {
            if w[1].0.statement_index == 0 {
                edges.entry(w[1].0).or_default().insert(w[0].0);
            }
        }
    }
    let mut joins = vec![];
    for (at, incoming) in edges.into_iter().filter(|(_, xs)| xs.len() > 1) {
        let lp =
            g.loops.iter().filter(|(_, bs)| bs.contains(&at.block)).min_by_key(|(_, bs)| bs.len()).map(|(&h, _)| h);
        if lp.is_some() || g.loops.is_empty() {
            joins.push((at, incoming, lp))
        }
    }
    joins.sort_by_key(|(at, _, lp)| lp.is_some_and(|h| h.0 == at.block));
    for (at, incoming, lp) in joins {
        let from = *incoming.first().unwrap();
        let src = Domain { witness: MarkWitness::Point(Cut::At(at)), ..entry.clone() };
        let s = solve(f, &src, &Incoming(from), Budget::default());
        if s.yes.is_empty() || s.no.is_empty() {
            continue;
        }
        let start = lp.map_or(loc(0, 0), |h| h.0.start_location());
        let dst = Domain { witness: MarkWitness::Point(Cut::Before(start)), ..entry.clone() };
        let r = s.rebase(f, &src, &dst, &Predicate::Borrow(fam1::P::LastUse));
        let mut seen = vec![0; r.atoms.len()];
        let mut source = vec![0; s.atoms.len()];
        for p in paths {
            let enters = |i: usize| i > 0 && p.steps[i - 1].0 == from;
            for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                if p.steps[i].0 == at {
                    let hit = enters(i);
                    let j = verify(g, p, i, 0, &s, hit);
                    source[j] |= if hit { 1 } else { 2 };
                }
                if p.steps[i].0 != start {
                    continue;
                }
                let hit = (i..p.steps.len())
                    .take_while(|&j| {
                        j == i || lp.is_none_or(|h| p.steps[j].0 != start && g.loops[&h].contains(&p.steps[j].0.block))
                    })
                    .any(|j| p.steps[j].0 == at && enters(j));
                let j = verify(g, p, i, 0, &r, hit);
                seen[j] |= if hit { 1 } else { 2 };
                stats.mixed_checks += 1;
            }
        }
        complete(&s, &source, stats);
        complete(&r, &seen, stats);
        stats.mixed_sources += 1;
        stats.mixed_loops += usize::from(lp.is_some());
        break;
    }
}
