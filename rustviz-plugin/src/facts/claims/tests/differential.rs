//! Bounded path oracle. Extract the reference paths, constants, loop
//! epochs and reads/writes independently of the solver and monitors.
use super::*;
mod marks;
mod operations;
use std::time::{Duration, Instant};
use traces::{Env, Graph};
#[derive(Default, Debug)]
struct Stats {
    nodes: usize,
    labels: usize,
    joins: usize,
    cleanup_joins: usize,
    cleanup_seeds: usize,
    batches: usize,
    losses: usize,
    cycle_checks: usize,
    loop_ops: usize,
    checker_joins: usize,
    field_queries: usize,
    field_checks: usize,
    field_cutoffs: usize,
    field_unknown: usize,
    cuts: [usize; 3],
    shapes: [usize; 5],
    marks: [usize; 10],
    observations: [usize; 10],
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
            for (i, _) in h.iter().filter(|(_, state)| *state == known) {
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
            Guard::LatchAgain { lp, visit, at: test, value } => range(lp, visit).is_some_and(|r| {
                if steps[r.end - 1] != (test, value) {
                    return false;
                }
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
/// Walk backwards separately on normal and exceptional exits. A join is
/// interesting if two histories supply different definitions (including
/// absent storage). Uniform reaching stores are not join alternatives.
fn candidates(g: &Graph, a: &BTreeMap<Location, traces::Action>) -> BTreeMap<Location, Vec<(Local, Location)>> {
    let mut prev = vec![vec![]; g.blocks.len()];
    let mut reachable = BTreeSet::new();
    let mut work = vec![0];
    while let Some(i) = work.pop() {
        if !reachable.insert(i) {
            continue;
        }
        for &(v, t) in &g.blocks[i].exits {
            prev[t.index()].push((i, v == Unwind));
            work.push(t.index())
        }
    }
    let mut out = BTreeMap::new();
    for (i, incoming) in prev.iter().enumerate() {
        if incoming.len() < 2 {
            continue;
        }
        let mut stack: Vec<_> = incoming.iter().map(|&e| (e, BTreeSet::new())).collect();
        let mut seen = BTreeMap::<_, BTreeSet<Local>>::new();
        let mut entry_kills = Vec::new();
        let mut alternatives = BTreeMap::<Local, BTreeSet<Option<Location>>>::new();
        while let Some(((j, unwind), mut killed)) = stack.pop() {
            if let Some(prior) = seen.get(&(j, unwind)) {
                if prior.is_subset(&killed) {
                    continue;
                }
                killed.retain(|k| prior.contains(k));
            }
            seen.insert((j, unwind), killed.clone());
            for n in (0..g.blocks[j].len).rev() {
                let at = loc(j, n);
                let e = &a[&at];
                if unwind && n + 1 == g.blocks[j].len {
                    continue;
                }
                if let Some(l) = e.write.or(e.dead) {
                    if killed.insert(l) {
                        alternatives.entry(l).or_default().insert(e.write.map(|_| at));
                    }
                }
            }
            if j == 0 {
                entry_kills.push(killed.clone());
            }
            for &p in &prev[j] {
                stack.push((p, killed.clone()))
            }
        }
        let mut seeds = vec![];
        for (l, mut defs) in alternatives {
            if entry_kills.iter().any(|s| !s.contains(&l)) {
                defs.insert(None);
            }
            if defs.len() > 1 {
                seeds.extend(defs.into_iter().flatten().map(|d| (l, d)))
            }
        }
        if !seeds.is_empty() {
            out.insert(loc(i, 0), seeds);
        }
    }
    out
}
struct Seeds<'a>(&'a Accesses, &'a [(Local, Location)]);
type SeedState = (u64, Option<u64>);
fn bits(s: &SeedState, via: Option<(Location, BranchValue)>) -> u64 {
    if matches!(via, Some((_, Normal))) {
        s.1.unwrap_or(s.0)
    } else {
        s.0
    }
}
impl Monitor for Seeds<'_> {
    type S = SeedState;
    fn init(&self) -> SeedState {
        (0, None)
    }
    fn needs_via(&self, s: &SeedState) -> bool {
        s.1.is_some()
    }
    fn step(&self, c: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &SeedState) -> Step<SeedState> {
        if ph == Phase::Inside {
            return Step::Yes;
        }
        let e = &self.0[&c.at()];
        let prev = bits(s, via);
        let mut next = prev;
        if let Some(k) = e.write.or(e.dead) {
            for (i, &(l, seed)) in self.1.iter().enumerate() {
                if k == l {
                    if c.at() == seed {
                        next |= 1 << i
                    } else {
                        next &= !(1 << i)
                    }
                }
            }
        }
        Step::Continue(if e.call && next != prev { (prev, Some(next)) } else { (next, None) })
    }
    fn at_end(&self, _: &SeedState) -> bool {
        false
    }
}
#[cfg(target_os = "linux")]
pub(super) fn cpu() -> Duration {
    use std::ffi::c_long;
    unsafe extern "C" {
        fn clock_gettime(id: i32, t: *mut [c_long; 2]) -> i32;
    }
    let mut t = [0; 2];
    // SAFETY: Linux timespec on this 64-bit target has two long fields.
    // CLOCK_THREAD_CPUTIME_ID counts this querying thread only.
    assert_eq!(unsafe { clock_gettime(3, &mut t) }, 0);
    Duration::new(t[0] as u64, t[1] as u32)
}
#[cfg(not(target_os = "linux"))]
pub(super) fn cpu() -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}
fn audit(f: &BodyFacts, monitor: &Accesses, g: &Graph, model: &BodyModel, stats: &mut Stats) {
    let a = &g.actions;
    let entry = Domain { view: g.view, ..point_at(f, loc(0, 0)) };
    let start = Instant::now();
    let s = solve(f, &entry, &Hit(loc(0, 0), Phase::Inside), Budget::default());
    stats.entry_time += start.elapsed();
    assert_eq!(s.yes.len(), 1);
    let paths = enumerate(g);
    stats.bodies += 1;
    stats.skipped += usize::from(paths.is_none());
    let joins = candidates(g, a);
    stats.joins = joins.len();
    let mut queries = BTreeMap::<Location, Vec<Query>>::new();
    let detailed = std::env::var_os("RV3_CLAIMS_DETAIL").is_some();
    for (&at, e) in a {
        let d = Domain { view: g.view, ..point_at(f, at) };
        let cleanup = g.blocks[at.block.index()].cleanup;
        let mut record = |local, seed: Option<Location>, support: Support| {
            stats.unknown += usize::from(!support.unknown.is_empty());
            stats.cutoffs += support.cutoffs;
            stats.maybe += support.maybe.len();
            stats.labels += support.labels;
            if support.cutoffs != 0 || detailed {
                eprintln!(
                    "query {:?} {at:?} {local:?} {seed:?} cleanup={cleanup} nodes={} labels={} cutoff={}",
                    g.view, support.nodes, support.labels, support.cutoffs
                );
            }
            if paths.is_some() {
                let seen = vec![0; support.atoms.len()];
                queries.entry(at).or_default().push(Query { local, seed, support, seen });
            }
        };
        for &l in &e.reads {
            let start = cpu();
            let s = solve(f, &d, &Used(monitor, l), Budget::default());
            let elapsed = cpu() - start;
            if detailed {
                eprintln!(
                    "used {:?} {at:?} {l:?} ns={} nodes={} labels={}",
                    g.view,
                    elapsed.as_nanos(),
                    s.nodes,
                    s.labels
                );
            }
            stats.time += elapsed;
            stats.nodes += s.nodes;
            stats.uses += 1;
            record(l, None, s);
        }
        if let Some(seeds) = joins.get(&at) {
            stats.cleanup_joins += usize::from(cleanup);
            stats.cleanup_seeds += if cleanup { seeds.len() } else { 0 };
            for chunk in seeds.chunks(8) {
                let start = cpu();
                let ss = solver::batch(
                    f.cfgs[g.view as usize].as_ref().unwrap(),
                    &d,
                    &Seeds(monitor, chunk),
                    chunk.len(),
                    bits,
                );
                let elapsed = cpu() - start;
                if detailed {
                    eprintln!(
                        "batch {:?} {at:?} cleanup={cleanup} ns={} nodes={} labels={} seeds={chunk:?}",
                        g.view,
                        elapsed.as_nanos(),
                        ss[0].nodes,
                        ss.iter().map(|s| s.labels).sum::<usize>()
                    );
                }
                stats.time += elapsed;
                stats.nodes += ss[0].nodes;
                stats.batches += 1;
                stats.assigned += chunk.len();
                for (&(l, seed), s) in chunk.iter().zip(ss) {
                    if detailed {
                        // Measure isolated cost separately. Do not charge
                        // a share of a batch to each individual seed.
                        let start = cpu();
                        let single = solve(f, &d, &Assigned(monitor, l, vec![seed]), Budget::default());
                        let ns = (cpu() - start).as_nanos();
                        eprintln!(
                            "single {:?} {at:?} {l:?} {seed:?} cleanup={cleanup} ns={ns} nodes={} labels={} cutoff={}",
                            g.view, single.nodes, single.labels, single.cutoffs
                        );
                    }
                    record(l, Some(seed), s)
                }
            }
        }
    }
    stats.no_queries += usize::from(stats.uses + stats.assigned == 0);
    let Some(paths) = paths else { return };
    stats.paths += paths.len();
    for (&at, a) in &g.actions {
        for (l, field) in &a.fields {
            if field.is_empty() {
                continue;
            }
            let d = Domain { view: g.view, ..point_at(f, at) };
            let s = solve(f, &d, &FieldUse(monitor, *l, field), Budget::default());
            stats.field_queries += 1;
            stats.field_unknown += usize::from(!s.unknown.is_empty());
            stats.field_cutoffs += s.cutoffs;
            let mut seen = vec![0; s.atoms.len()];
            for p in &paths {
                for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                    if p.steps[i].0 != at {
                        continue;
                    }
                    let mut answer = false;
                    for (next, _) in &p.steps[i + 1..] {
                        let b = &g.actions[next];
                        if b.fields.iter().any(|(k, ps)| k == l && ps.iter().zip(field).all(|(a, b)| a == b)) {
                            answer = true;
                            break;
                        }
                        if b.dead == Some(*l)
                            || b.write == Some(*l) && next.statement_index + 1 < g.blocks[next.block.index()].len
                        {
                            break;
                        }
                    }
                    let j = verify(g, p, i, 0, &s, answer);
                    seen[j] |= if answer { 1 } else { 2 };
                    stats.field_checks += 1;
                }
            }
            complete(&s, &seen, stats);
        }
    }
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
            stats.losses += q.support.unknown.iter().filter(|&&j| matches!(q.seen[j], 1 | 2)).count();
            for &j in q.support.yes.union(&q.support.no) {
                assert_ne!(q.seen[j], 0, "infeasible atom {at:?} {:?} {:?} {:?}", q.local, q.seed, q.support.atoms[j]);
            }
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
#[test]
fn independent_copies() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != "copied" && f.func != "excluded" {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let paths = enumerate(&traces::read(tcx, b, View::Runtime)).unwrap();
        assert_eq!(paths.len(), 2, "{}", f.func);
    })
}
#[test]
fn longer_period() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != "carbon" {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let paths = enumerate(&traces::read(tcx, b, View::Borrowck)).unwrap();
        assert!(paths.iter().any(|p| p.cycle.is_some_and(|i| p.steps[i..]
            .iter()
            .filter(|x| x.0 == loc(1, 0))
            .count()
            >= 2)));
    })
}

fn complete(s: &Support, seen: &[u8], stats: &mut Stats) {
    for &j in s.yes.union(&s.no) {
        assert_ne!(seen[j], 0, "infeasible atom {:?}", s.atoms[j]);
    }
    for &j in &s.maybe {
        assert_eq!(seen[j], 3, "missing mixed witnesses {:?}", s.atoms[j]);
    }
    stats.losses += s.unknown.iter().filter(|&&j| matches!(seen[j], 1 | 2)).count();
}

#[test]
fn unwind_preserves_seed() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != "old" {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let mut g = traces::read(tcx, b, View::Borrowck);
        // Redirect both call destinations from temporaries to x, and
        // leave just those two incoming unwinds at the cleanup join.
        let x = Local::from_usize(1);
        g.actions.get_mut(&loc(0, 0)).unwrap().write = Some(x);
        for call in [loc(1, 3), loc(3, 3)] {
            g.actions.get_mut(&call).unwrap().write = Some(x);
        }
        for (i, b) in g.blocks.iter_mut().enumerate() {
            if ![1, 3].contains(&i) {
                b.exits.retain(|(_, to)| to.index() != 10)
            }
        }
        // A distinct old definition on one arm makes it a real join.
        g.actions.get_mut(&loc(1, 1)).unwrap().write = Some(x);
        let seeds = &candidates(&g, &g.actions)[&loc(10, 0)];
        assert!(seeds.contains(&(x, loc(1, 1))) && seeds.contains(&(x, loc(0, 0))));
        assert!(!seeds.contains(&(x, loc(1, 3))));
    })
}
