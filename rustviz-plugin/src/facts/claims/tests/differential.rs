//! Bounded independent path oracle. Use the same frozen MIR and runtime
//! feasibility policy. Do not use solve's monitor, product or label walk
//! to derive expected answers or to decide whether a guard holds.
use super::*;
use cfg::Graph;
use solver::Feasibility;
use std::time::{Duration, Instant};
#[derive(Default, Debug)]
struct Stats {
    files: usize,
    bodies: usize,
    skipped: usize,
    paths: usize,
    uses: usize,
    assigned: usize,
    unknown: usize,
    cutoffs: usize,
    checked: usize,
    maybe: usize,
    time: Duration,
    entry_time: Duration,
    no_queries: usize,
}
#[derive(Clone, Default)]
struct Path {
    steps: Vec<(Location, BranchValue)>,
    // Start of a suffix that can repeat forever.
    cycle: Option<usize>,
    headers: BTreeMap<LoopId, Vec<(usize, Feasibility)>>,
}
fn enumerate(g: &Graph) -> Option<Vec<Path>> {
    let mut out = vec![];
    let mut stack = vec![(mir::START_BLOCK, Path::default(), Feasibility::default())];
    while let Some((bb, mut p, known)) = stack.pop() {
        let b = &g.blocks[bb.index()];
        let l = LoopId(bb);
        if let Some(members) = g.loops.get(&l) {
            let h = p.headers.entry(l).or_default();
            if p.steps.last().is_none_or(|(at, _)| !members.contains(&at.block)) {
                h.clear()
            }
            if let Some((i, _)) = h.iter().rev().find(|(_, state)| *state == known) {
                let mut infinite = p.steps.clone();
                // One repeated period suffices for a read within that period.
                let start = infinite.len();
                infinite.extend_from_slice(&p.steps[*i..]);
                out.push(Path { steps: infinite, cycle: Some(start), ..Path::default() });
            }
            if h.len() >= 3 {
                continue;
            }
            h.push((p.steps.len(), known.clone()));
        }
        if out.len() > 10_000 {
            return None;
        }
        for i in 0..b.steps.len() {
            p.steps.push((loc(bb.index(), i), Normal))
        }
        if b.exits.is_empty() {
            out.push(p)
        } else {
            for &(v, to) in &b.exits {
                if let Some(next) = known.block(g, bb, v) {
                    p.steps.last_mut().unwrap().1 = v;
                    stack.push((to, p.clone(), next))
                }
            }
        }
    }
    (out.len() <= 10_000).then_some(out)
}
impl Path {
    /// Determine the selected visit by cutting the trace at header entries.
    fn matches(&self, g: &Graph, at: usize, guard: Guard) -> bool {
        let steps = &self.steps;
        let range = |lp: LoopId, v: Visit| {
            let m = &g.loops[&lp];
            let start = (0..=at).rev().find(|&i| !m.contains(&steps[i].0.block)).map_or(0, |i| i + 1);
            let end = (at..steps.len()).find(|&i| !m.contains(&steps[i].0.block)).unwrap_or(steps.len());
            let headers: Vec<_> = (start..end).filter(|&i| steps[i].0 == lp.0.start_location()).chain([end]).collect();
            let current = headers.partition_point(|&i| i <= at).checked_sub(1)?;
            let i = match v {
                Visit::Prev => current.checked_sub(1)?,
                Visit::Current => current,
                Visit::Next => current + 1,
            };
            Some(headers[i]..*headers.get(i + 1)?)
        };
        match guard {
            Guard::EnteredInitial(l) => range(l, Visit::Prev).is_none(),
            Guard::EnteredBackedge(l) => range(l, Visit::Prev).is_some(),
            Guard::Edge { epoch: Epoch::Outside, at, value } => steps.contains(&(at, value)),
            Guard::Edge { epoch: Epoch::In(lp, visit), at, value } | Guard::LatchExit { lp, visit, at, value } => {
                range(lp, visit).is_some_and(|r| steps[r].contains(&(at, value)))
            }
            Guard::LatchAgain { lp, visit } => range(lp, visit).is_some_and(|r| {
                steps.get(r.end).is_some_and(|x| x.0.block == lp.0)
                    || (r.end == steps.len() && self.cycle.is_some_and(|i| steps[i].0.block == lp.0))
            }),
        }
    }
}
struct Query {
    local: Local,
    seed: Option<Location>,
    support: Support,
    seen: Vec<u8>,
}
impl Query {
    fn check(&mut self, g: &Graph, path: &Path, i: usize, answer: bool, stats: &mut Stats) {
        let s = &self.support;
        let mut matched = None;
        for (j, a) in s.atoms.iter().enumerate() {
            if a.guards.iter().all(|&guard| path.matches(g, i, guard)) {
                assert!(matched.replace(j).is_none(), "overlap {:?}", s.atoms);
            }
        }
        let j = matched.unwrap_or_else(|| panic!("gap at {:?} {:?} {:?}", path.steps[i], s.atoms, path.steps));
        assert_eq!(1, [&s.yes, &s.no, &s.maybe, &s.unknown].iter().filter(|set| set.contains(&j)).count());
        assert!(
            !(if answer { &s.no } else { &s.yes }).contains(&j),
            "contradiction at {:?} {:?} seed {:?} expected {answer} {:?} {:?}",
            path.steps[i],
            self.local,
            self.seed,
            s.atoms[j],
            path.steps
        );
        self.seen[j] |= if answer { 1 } else { 2 };
        stats.checked += 1;
    }
}
/// Reaching definition candidates at a join, including return place and
/// call destinations. Walk predecessors up to the first write/kill.
fn candidates(g: &Graph, a: &Accesses) -> BTreeMap<Location, Vec<(Local, Location)>> {
    let mut prev = vec![vec![]; g.blocks.len()];
    for (i, b) in g.blocks.iter().enumerate() {
        for &(_, to) in &b.exits {
            prev[to.index()].push(i)
        }
    }
    let mut out = BTreeMap::new();
    for (i, incoming) in prev.iter().enumerate() {
        if incoming.len() < 2 {
            continue;
        }
        let mut stack = incoming.iter().map(|&j| (j, BTreeSet::new())).collect::<Vec<_>>();
        let mut seen = BTreeMap::<usize, BTreeSet<Local>>::new();
        let mut seeds = BTreeSet::new();
        while let Some((j, mut killed)) = stack.pop() {
            if let Some(prev) = seen.get(&j) {
                if prev.is_subset(&killed) {
                    continue;
                }
                killed.retain(|k| prev.contains(k));
            }
            seen.insert(j, killed.clone());
            for n in (0..g.blocks[j].steps.len()).rev() {
                let at = loc(j, n);
                let e = &a[&at];
                if let Some(l) = e.write.or(e.dead) {
                    if killed.insert(l) && e.write.is_some() {
                        seeds.insert((l, at));
                    }
                }
            }
            for &p in &prev[j] {
                stack.push((p, killed.clone()))
            }
        }
        out.insert(loc(i, 0), seeds.into_iter().collect());
    }
    out
}
fn audit(f: &BodyFacts, a: &Accesses, stats: &mut Stats) {
    let g = &f.cfgs[0].as_ref().unwrap().0;
    // Separately time a fixed entry query even for empty functions
    // without any reads or joins. Keep it out of reference-monitor counts.
    let entry = point_at(f, mir::START_BLOCK.start_location());
    let start = Instant::now();
    let entry_answer = solve(f, &entry, &Hit(mir::START_BLOCK.start_location(), Phase::Inside), Budget::default());
    stats.entry_time += start.elapsed();
    assert_eq!(entry_answer.yes.len(), 1);
    let paths = enumerate(g);
    stats.bodies += 1;
    if paths.is_none() {
        stats.skipped += 1
    }

    let mut joins = candidates(g, a);
    let mut queries = BTreeMap::<Location, Vec<Query>>::new();
    for (&at, e) in a {
        let d = point_at(f, at);
        let mut run = |local: Local, seed: Option<Location>| {
            let start = Instant::now();
            let support = if let Some(def) = seed {
                stats.assigned += 1;
                solve(f, &d, &Assigned(a, local, vec![def]), Budget::default())
            } else {
                stats.uses += 1;
                solve(f, &d, &Used(a, local), Budget::default())
            };
            stats.time += start.elapsed();
            stats.unknown += usize::from(!support.unknown.is_empty());
            stats.cutoffs += support.cutoffs;
            stats.maybe += support.maybe.len();
            let seen = vec![0; support.atoms.len()];
            queries.entry(at).or_default().push(Query { local, seed, support, seen })
        };
        for &l in &e.reads {
            run(l, None)
        }
        for (l, def) in joins.remove(&at).unwrap_or_default() {
            run(l, Some(def))
        }
    }
    stats.no_queries += usize::from(queries.is_empty());
    let Some(paths) = paths else { return };
    stats.paths += paths.len();
    for p in &paths {
        let mut defs = BTreeMap::new();
        let mut addresses = BTreeMap::new();
        // The repeated period supplies lookahead for Next. It is not a second finite path.
        for (i, &(at, _)) in p.steps.iter().take(p.cycle.unwrap_or(p.steps.len())).enumerate() {
            let e = &a[&at];
            if let Some(qs) = queries.get_mut(&at) {
                for q in qs {
                    let l = q.local;
                    let answer = if let Some(def) = q.seed {
                        defs.get(&l) == Some(&def)
                    } else {
                        let mut aliases = addresses.clone();
                        let mut used = false;
                        if e.write != Some(l) {
                            if let Some(slot) = e.write {
                                aliases.insert(slot, e.address);
                            }
                            for &(next, _) in
                                p.steps[i + 1..].iter().chain(p.cycle.into_iter().flat_map(|c| &p.steps[c..]))
                            {
                                let action = &a[&next];
                                if action.reads.iter().any(|k| *k == l || aliases.get(k) == Some(&Some(l))) {
                                    used = true;
                                    break;
                                }
                                if let Some(slot) = action.write.or(action.dead) {
                                    if slot == l {
                                        break;
                                    }
                                    aliases.insert(slot, action.address);
                                }
                            }
                        }
                        used
                    };
                    q.check(g, p, i, answer, stats);
                }
            }
            if let Some(slot) = e.write.or(e.dead) {
                defs.insert(slot, at);
                addresses.insert(slot, e.address);
            }
        }
    }
    for (at, qs) in queries {
        for q in qs {
            for &j in &q.support.maybe {
                assert_eq!(
                    q.seen[j], 3,
                    "missing mixed witnesses {at:?} {:?} seed {:?} {:?}",
                    q.local, q.seed, q.support.atoms[j]
                );
            }
        }
    }
}
#[test]
#[ignore = "compiles every corpus input with rustc and brute-forces traces"]
fn corpus() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = vec![];
    for entry in dir.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(path.read_dir().unwrap().map(|e| e.unwrap().path()))
        } else {
            files.push(path)
        }
    }
    files.retain(|p| p.extension().is_some_and(|e| e == "rs"));
    files.sort();
    let mut failures = vec![];
    let mut total = Stats::default();
    let mut long = Stats::default();
    for path in files {
        let big = path.ends_with("shapes/cr_p27_big.rs");
        let mut stats = Stats::default();
        eprintln!("input {}", path.display());
        compile(path.clone(), |tcx, f| {
            let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            let before = stats.skipped;
            eprintln!("body {}", f.func);
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| audit(f, &accesses(b), &mut stats))).is_err() {
                failures.push((path.clone(), f.func.clone()));
            }
            if stats.skipped > before {
                eprintln!("above path limit {}", f.func)
            }
        });
        stats.files = 1;
        eprintln!("file {stats:?}");
        if big {
            long = stats;
            continue;
        }
        total.files += 1;
        total.bodies += stats.bodies;
        total.skipped += stats.skipped;
        total.uses += stats.uses;
        total.assigned += stats.assigned;
        total.paths += stats.paths;
        total.checked += stats.checked;
        total.maybe += stats.maybe;
        total.unknown += stats.unknown;
        total.cutoffs += stats.cutoffs;
        total.time += stats.time;
        total.entry_time += stats.entry_time;
        total.no_queries += stats.no_queries;
    }
    eprintln!("corpus excluding cr_p27_big {total:?}\ncr_p27_big {long:?}");
    assert!(failures.is_empty(), "{failures:?}");
    assert!(total.checked > 0 && long.uses > 0)
}

#[test]
#[should_panic(expected = "contradiction at")]
fn rejects_false_universal() {
    fixture("", "nested", |f, a| {
        let g = &f.cfgs[0].as_ref().unwrap().0;
        let local = Local::from_usize(0);
        let seed = loc(2, 0);
        let mut support = solve(f, &point_at(f, loc(6, 0)), &Assigned(a, local, vec![seed]), Budget::default());
        // The outer false edge reaches the join without executing bb2.
        support.yes.append(&mut support.no);
        let mut q = Query { local, seed: Some(seed), seen: vec![0; support.atoms.len()], support };
        let path = enumerate(g).unwrap().into_iter().find(|p| p.steps.contains(&(loc(0, 2), Case(0)))).unwrap();
        let i = path.steps.iter().position(|x| x.0 == loc(6, 0)).unwrap();
        q.check(g, &path, i, false, &mut Stats::default());
    });
}
