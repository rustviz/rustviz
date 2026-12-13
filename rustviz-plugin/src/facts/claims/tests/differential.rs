//! Bounded path oracle. Extract the reference paths, constants, loop
//! epochs and reads/writes independently of the solver and monitors.
use super::*;
mod marks;
mod operations;
use std::time::{Duration, Instant};
use traces::{Env, Graph};
#[derive(Default, Debug)]
struct Stats {
    marks: [usize; 7],
    observations: [usize; 7],
    stores: usize,
    store_checks: usize,
    mark_unknown: usize,
    mark_cutoffs: usize,
    mark_maybe: usize,
    operations: usize,
    operation_paths: usize,
    names: usize,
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
    headers: BTreeMap<LoopId, Vec<(usize, Env)>>,
}
fn enumerate(g: &Graph) -> Option<Vec<Path>> {
    let mut out = vec![];
    let mut stack = vec![(mir::START_BLOCK, Path::default(), Env::default())];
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
            if h.len() >= 4 {
                continue;
            }
            h.push((p.steps.len(), known.clone()));
        }
        if out.len() > 10_000 {
            return None;
        }
        for i in 0..b.len {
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
            Guard::Skipped { at: test, epoch } => match epoch {
                Epoch::Outside => !steps.iter().any(|(l, _)| *l == test),
                Epoch::In(lp, visit) => range(lp, visit).is_none_or(|r| !steps[r].iter().any(|(l, _)| *l == test)),
            },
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
        let j = verify(g, path, i, 0, &self.support, answer);
        self.seen[j] |= if answer { 1 } else { 2 };
        stats.checked += 1;
    }
}
fn verify(g: &Graph, path: &Path, i: usize, obs: u32, s: &Support, answer: bool) -> usize {
    let mut matched = None;
    for (j, a) in s.atoms.iter().enumerate() {
        if a.obs == obs && a.guards.iter().all(|&guard| path.matches(g, i, guard)) {
            assert!(matched.replace(j).is_none(), "overlap {:?}", s.atoms);
        }
    }
    let j = matched.unwrap_or_else(|| panic!("gap at {:?} {:?} {:?}", path.steps[i], s.atoms, path.steps));
    assert_eq!(1, [&s.yes, &s.no, &s.maybe, &s.unknown].iter().filter(|set| set.contains(&j)).count());
    assert!(
        !(if answer { &s.no } else { &s.yes }).contains(&j),
        "contradiction at {:?} expected {answer} {:?} {:?}",
        path.steps[i],
        s.atoms[j],
        path.steps
    );
    j
}
/// Reaching definition candidates at a join, including return place and
/// call destinations. Walk predecessors up to the first write/kill.
fn candidates(g: &Graph, a: &BTreeMap<Location, traces::Action>) -> BTreeMap<Location, Vec<(Local, Location)>> {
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
            for n in (0..g.blocks[j].len).rev() {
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
fn audit(f: &BodyFacts, monitor: &Accesses, g: &Graph, model: &BodyModel, stats: &mut Stats) {
    let a = &g.actions;
    for (&at, x) in a {
        let y = &monitor[&at];
        assert_eq!((&x.reads, x.write, x.dead, x.address), (&y.reads, y.write, y.dead, y.address), "access {at:?}");
    }

    // Separately time a fixed entry query even for empty functions
    // without any reads or joins. Keep it out of reference-monitor counts.
    let mut entry = point_at(f, mir::START_BLOCK.start_location());
    entry.view = g.view;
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
    let mut jobs = vec![];
    for (&at, e) in a {
        jobs.extend(e.reads.iter().map(|&l| (at, l, None)));
        jobs.extend(joins.remove(&at).unwrap_or_default().into_iter().map(|(l, def)| (at, l, Some(def))));
    }
    let run = |facts: &BodyFacts, (at, local, seed), stats: &mut Stats| {
        let mut d = point_at(facts, at);
        d.view = g.view;
        let start = Instant::now();
        let support = if let Some(def) = seed {
            stats.assigned += 1;
            solve(facts, &d, &Assigned(monitor, local, vec![def]), Budget::default())
        } else {
            stats.uses += 1;
            solve(facts, &d, &Used(monitor, local), Budget::default())
        };
        stats.time += start.elapsed();
        stats.unknown += usize::from(!support.unknown.is_empty());
        stats.cutoffs += support.cutoffs;
        stats.maybe += support.maybe.len();
        support
    };
    // Large, timing-only bodies can have many cleanup join candidates.
    // Keep no supports for them. Sum per-query elapsed times just as in
    // the serial path, with one local facts shell per worker.
    if paths.is_none() && jobs.len() > 1000 {
        std::thread::scope(|scope| {
            let mut handles = vec![];
            for lane in 0..8 {
                let (cfgs, name, id) = (f.cfgs.clone(), f.func.clone(), f.def_id);
                let jobs = jobs.iter().skip(lane).step_by(8);
                handles.push(scope.spawn(move || {
                    let mut local = crate::facts::table::tests::body(&name, 1, &[], vec![]);
                    local.cfgs = cfgs;
                    local.def_id = id;
                    let mut sub = Stats::default();
                    for &job in jobs {
                        run(&local, job, &mut sub);
                    }
                    sub
                }));
            }
            for h in handles {
                let sub = h.join().unwrap();
                stats.assigned += sub.assigned;
                stats.uses += sub.uses;
                stats.time += sub.time;
                stats.unknown += sub.unknown;
                stats.cutoffs += sub.cutoffs;
                stats.maybe += sub.maybe;
            }
        });
        return;
    }
    let mut queries = BTreeMap::<Location, Vec<Query>>::new();
    for job @ (at, local, seed) in jobs {
        let support = run(f, job, stats);
        let seen = vec![0; support.atoms.len()];
        queries.entry(at).or_default().push(Query { local, seed, support, seen });
    }
    stats.no_queries += usize::from(queries.is_empty());
    let Some(paths) = paths else { return };
    stats.paths += paths.len();
    marks::audit(f, model, monitor, g, &paths, stats);
    operations::audit(f, g, &paths, &entry, stats);
    for p in &paths {
        let mut defs = BTreeMap::new();
        let mut addresses = BTreeMap::new();
        // The repeated period supplies lookahead for Next. It is not a second finite path.
        for (i, &(at, exit)) in p.steps.iter().take(p.cycle.unwrap_or(p.steps.len())).enumerate() {
            let e = &a[&at];
            if let Some(qs) = queries.get_mut(&at) {
                for q in qs {
                    let l = q.local;
                    let answer = if let Some(def) = q.seed {
                        defs.get(&l) == Some(&def)
                    } else {
                        let mut aliases = addresses.clone();
                        let mut used = false;
                        if exit == Unwind || e.write != Some(l) {
                            if let Some(slot) = e.write.filter(|_| exit != Unwind) {
                                aliases.insert(slot, e.address);
                            }
                            for &(next, branch) in
                                p.steps[i + 1..].iter().chain(p.cycle.into_iter().flat_map(|c| &p.steps[c..]))
                            {
                                let action = &a[&next];
                                if action.reads.iter().any(|k| *k == l || aliases.get(k) == Some(&Some(l))) {
                                    used = true;
                                    break;
                                }
                                if let Some(slot) = action.write.filter(|_| branch != Unwind).or(action.dead) {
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
            if let Some(slot) = e.write.filter(|_| exit != Unwind).or(e.dead) {
                defs.insert(slot, at);
                if e.address.is_some() {
                    addresses.insert(slot, e.address);
                } else {
                    addresses.remove(&slot);
                }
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
    if let Ok(spec) = std::env::var("RV3_CLAIMS_SHARD") {
        let (i, n) = spec.split_once('/').unwrap();
        let (i, n) = (i.parse::<usize>().unwrap(), n.parse::<usize>().unwrap());
        assert!(i < n);
        files = files.into_iter().skip(i).step_by(n).collect();
    }
    let mut failures = vec![];
    for path in files {
        eprintln!("input {}", path.display());
        compile(path.clone(), |tcx, f| {
            let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            eprintln!("body {}", f.func);
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let model = review::model(tcx, f);
                let monitor = accesses(b);
                for view in [View::Runtime, View::Borrowck] {
                    let g = traces::read(tcx, b, view);
                    let mut stats = Stats::default();
                    audit(f, &monitor, &g, &model, &mut stats);
                    eprintln!("{view:?} {stats:?}");
                }
            }))
            .is_err()
            {
                failures.push((path.clone(), f.func.clone()));
            }
        });
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[cfg(test)]
mod mutations;
