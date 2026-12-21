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
    visit_drops: usize,
    visits: usize,
    irreducible: usize,
    extra_paths: usize,
    extra_checks: usize,
    extra_definite: usize,
    extra_drops: usize,
    definite: [usize; 2],
    phases: [usize; 8],
    phase_unknown: [usize; 8],
    phase_checks: usize,
    mark_losses: [usize; 11],
    mixed_sources: usize,
    mixed_checks: usize,
    sampled: usize,
    stroke_candidates: usize,
    unresolved_strokes: usize,
    dot_candidates: usize,
    arrival_candidates: usize,
    arrow_candidates: usize,
    unresolved_dots: usize,
    unresolved_arrivals: usize,
    unresolved_arrows: usize,
    name_cuts: usize,
    used_unknown: usize,
    assigned_unknown: usize,
    used_cutoffs: usize,
    assigned_cutoffs: usize,
    used_time: Duration,
    assigned_time: Duration,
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
    products: usize,
    grouped: usize,
    grouped_time: Duration,
    mixed_loops: usize,
    kind_checks: [usize; 4],
    unknown: usize,
    cutoffs: usize,
    checked: usize,
    maybe: usize,
    time: Duration,
    entry_time: Duration,
    no_queries: usize,
}
#[derive(Clone, Default)]
pub(super) struct Path {
    pub(super) steps: Vec<(Location, BranchValue)>,
    // Start of a suffix that can repeat forever.
    cycle: Option<usize>,
    headers: BTreeMap<LoopId, Vec<(usize, Env)>>,
}
pub(super) fn enumerate(g: &Graph) -> Option<Vec<Path>> {
    enumerate_counted(g, &mut 0)
}
fn enumerate_counted(g: &Graph, drops: &mut usize) -> Option<Vec<Path>> {
    let mut stats = Stats::default();
    let paths = walk(g, &mut stats, &mut vec![]);
    *drops += stats.visit_drops;
    paths
}
fn walk(g: &Graph, stats: &mut Stats, extra: &mut Vec<Path>) -> Option<Vec<Path>> {
    if g.empty {
        return Some(vec![]);
    }
    // Delete natural backedges. Any remaining reachable cycle has
    // no reliable visit labels. Charge its traversal, then exclude it
    // explicitly instead of awaiting a completed path that may never come.
    let mut color = vec![0; g.blocks.len()];
    let mut dfs = vec![(mir::START_BLOCK, false)];
    while let Some((b, leave)) = dfs.pop() {
        let i = b.index();
        if leave {
            color[i] = 2;
            continue;
        }
        stats.visits += 1;
        if color[i] == 1 {
            stats.irreducible += 1;
            return None;
        }
        if color[i] == 2 {
            continue;
        }
        color[i] = 1;
        dfs.push((b, true));
        for &(_, to) in &g.blocks[i].exits {
            if !g.loops.get(&LoopId(to)).is_some_and(|bs| bs.contains(&b)) {
                dfs.push((to, false))
            }
        }
    }
    let mut out = vec![];
    let mut stack = vec![(mir::START_BLOCK, Path::default(), Env::default(), false)];
    while let Some((bb, mut p, known, mut extended)) = stack.pop() {
        stats.visits += 1;
        if extended && extra.len() >= 64 {
            stats.extra_drops += 1;
            continue;
        }
        let b = &g.blocks[bb.index()];
        let l = LoopId(bb);
        if let Some(members) = g.loops.get(&l) {
            let h = p.headers.entry(l).or_default();
            if p.steps.last().is_none_or(|(at, _)| !members.contains(&at.block)) {
                h.clear()
            }
            for (i, _) in h.iter().filter(|(_, state)| g.view == View::Borrowck && *state == known) {
                let mut infinite = p.steps.clone();
                // One repeated period suffices for a read within that period.
                let start = infinite.len();
                infinite.extend_from_slice(&p.steps[*i..]);
                let lasso = Path { steps: infinite, cycle: Some(start), ..Path::default() };
                if extended {
                    if extra.len() < 64 {
                        extra.push(lasso)
                    } else {
                        stats.extra_drops += 1
                    }
                } else {
                    out.push(lasso)
                }
            }
            // Keep the v5 gate intact. Independently challenge definite
            // buckets on a bounded continuation beyond its visit cap.
            if !extended && h.len() >= 4 {
                stats.visit_drops += 1;
                extended = true;
            }
            if extended && (h.len() >= 6 || extra.len() >= 64) {
                stats.extra_drops += 1;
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
        // Unwind here denotes a non-normal finish at At, not a traversal
        // into cleanup. Keep the successful continuation independently.
        if b.diverges && known.block(g, bb, Unwind).is_some() {
            let mut failure = p.clone();
            failure.steps.last_mut().unwrap().1 = Unwind;
            if extended { extra.push(failure) } else { out.push(failure) }
        }
        if b.exits.is_empty() {
            if g.view == View::Borrowck || b.returns {
                if extended { extra.push(p) } else { out.push(p) }
            }
        } else {
            for &(v, to) in &b.exits {
                if let Some(next) = known.block(g, bb, v) {
                    p.steps.last_mut().unwrap().1 = v;
                    stack.push((to, p.clone(), next, extended))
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
/// absent storage). Include uniform stores to check definite answers too.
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
                for l in e.writes().chain(e.dead) {
                    if killed.insert(l) {
                        alternatives.entry(l).or_default().insert(e.defines(l).then_some(at));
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
            if !defs.is_empty() {
                seeds.extend(defs.into_iter().flatten().map(|d| (l, d)))
            }
        }
        if !seeds.is_empty() {
            out.insert(loc(i, 0), seeds);
        }
    }
    out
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
    let mut extra = vec![];
    let paths = walk(g, stats, &mut extra);
    if g.view == View::Borrowck || paths.as_ref().is_some_and(|ps| !ps.is_empty()) {
        assert_eq!(s.yes.len(), 1);
    }
    stats.bodies += 1;
    stats.skipped += usize::from(paths.is_none());
    if stats.irreducible != 0 {
        return;
    }
    let joins = candidates(g, a);
    stats.joins = joins.len();
    let mut queries = BTreeMap::<Location, Vec<Query>>::new();
    let detailed = std::env::var_os("RV3_CLAIMS_DETAIL").is_some();
    for (&at, e) in a {
        let d = Domain { view: g.view, ..point_at(f, at) };
        let cleanup = g.blocks[at.block.index()].cleanup;
        let mut record = |local, seed: Option<Location>, support: Support| {
            if seed.is_some() {
                stats.assigned_unknown += usize::from(!support.unknown.is_empty());
                stats.assigned_cutoffs += support.cutoffs;
            } else {
                stats.used_unknown += usize::from(!support.unknown.is_empty());
                stats.used_cutoffs += support.cutoffs;
            }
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
            stats.used_time += elapsed;
            stats.time += elapsed;
            stats.nodes += s.nodes;
            stats.uses += 1;
            record(l, None, s);
        }
        if let Some(seeds) = joins.get(&at) {
            stats.cleanup_joins += usize::from(cleanup);
            stats.cleanup_seeds += if cleanup { seeds.len() } else { 0 };
            // Time and judge public solve on every seed, including cleanup
            // joins. Grouping is an independently timed cross-check only.
            let mut direct = Vec::with_capacity(seeds.len());
            for &(l, seed) in seeds {
                let client = Assigned(monitor, l, vec![seed]);
                let start = cpu();
                let s = solve(f, &d, &client, Budget::default());
                let elapsed = cpu() - start;
                stats.assigned_time += elapsed;
                stats.time += elapsed;
                stats.nodes += s.nodes;
                direct.push(s);
            }
            let start = cpu();
            let groups: Vec<_> = seeds
                .chunk_by(|a, b| a.0 == b.0)
                .map(|group| group.iter().map(|&(l, seed)| Assigned(monitor, l, vec![seed])).collect())
                .collect();
            let count = groups.len();
            let (_, outputs) = solver::assignments(f.cfgs[g.view as usize].as_ref().unwrap(), &d, groups);
            stats.grouped_time += cpu() - start;
            if !outputs.is_empty() {
                stats.products += count;
                assert_eq!(outputs.len(), direct.len());
                for (s, t) in direct.iter().zip(&outputs) {
                    if s.cutoffs == 0 && t.cutoffs == 0 {
                        assert_eq!(
                            (&s.atoms, &s.yes, &s.no, &s.maybe, &s.unknown),
                            (&t.atoms, &t.yes, &t.no, &t.maybe, &t.unknown),
                            "grouped at {at:?}"
                        );
                        stats.grouped += 1;
                    }
                }
            }
            for (&(l, seed), s) in seeds.iter().zip(direct) {
                stats.assigned += 1;
                if paths.is_none() {
                    for (side, indices) in [&s.no, &s.yes].into_iter().enumerate() {
                        for &j in indices {
                            if stats.definite[side] >= 16 {
                                break;
                            }
                            if prefixes(g, at, l, seed, &s.atoms[j].guards, Some(side == 1)) {
                                stats.definite[side] += 1
                            }
                        }
                    }
                }
                if paths.is_none() && g.view == View::Borrowck && stats.sampled < 512 {
                    for &j in &s.maybe {
                        if mixed_prefixes(g, at, l, seed, &s.atoms[j].guards) {
                            stats.sampled += 1;
                            break;
                        }
                    }
                }
                record(l, Some(seed), s);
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
                    let answer = field_read(g, p, i, *l, field);
                    let j = verify(g, p, i, 0, &s, answer);
                    seen[j] |= if answer { 1 } else { 2 };
                    stats.field_checks += 1;
                }
            }
            complete(&s, &seen, stats);
        }
    }
    marks::audit(f, model, monitor, g, &paths, stats);
    marks::phases(f, monitor, g, &paths, stats);
    operations::audit(f, g, &paths, &entry, stats);
    stats.extra_paths = extra.len();
    for (index, p) in paths.iter().chain(&extra).enumerate() {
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
                        if exit == Unwind || !e.defines(l) {
                            for slot in e.writes().filter(|_| exit != Unwind) {
                                aliases.insert(slot, e.address);
                            }
                            for (distance, &(next, branch)) in
                                p.steps[i + 1..].iter().chain(p.cycle.into_iter().flat_map(|c| &p.steps[c..])).enumerate()
                            {
                                let action = &a[&next];
                                if action.reads.iter().any(|k| *k == l || aliases.get(k) == Some(&Some(l))
                                    && !(e.handoff == Some(next) && distance + 1 == next.statement_index.saturating_sub(at.statement_index) && e.write == Some(*k))) {
                                    used = true;
                                    break;
                                }
                                if action.dead == Some(l) || branch != Unwind && action.defines(l) {
                                    break;
                                }
                                for slot in action.writes().filter(|_| branch != Unwind).chain(action.dead) {
                                    aliases.insert(slot, action.address);
                                }
                            }
                        }
                        used
                    };
                    if index >= paths.len() {
                        let j = verify(g, p, i, 0, &q.support, answer);
                        stats.extra_definite += usize::from(q.support.yes.contains(&j) || q.support.no.contains(&j));
                        stats.extra_checks += 1;
                    } else {
                        q.check(g, p, i, answer, stats);
                    }
                }
            }
            for slot in e.writes().filter(|_| exit != Unwind).chain(e.dead) {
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
    let mut counts = [[(0, 0); 22]; 2];
    for path in files {
        eprintln!("input {}", path.display());
        compile(path.clone(), |tcx, f| {
            let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            eprintln!("body {}", f.func);
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let model = review::model(tcx, f);
                eprintln!("homes {:?}", marks::homes(tcx, b, &model));
                let monitor = accesses(b);
                for view in [View::Runtime, View::Borrowck] {
                    let g = traces::read(tcx, b, view);
                    let mut stats = Stats::default();
                    audit(f, &monitor, &g, &model, &mut stats);
                    eprintln!("{view:?} {stats:?}");
                    if stats.skipped == 0 {
                        let mut totals = vec![stats.uses, stats.assigned, stats.field_queries];
                        totals.extend(stats.marks);
                        totals.push(stats.stores);
                        totals.extend(stats.phases);
                        let mut losses = vec![stats.used_unknown, stats.assigned_unknown, stats.field_unknown];
                        losses.extend(stats.mark_losses);
                        losses.extend(stats.phase_unknown);
                        for ((u, q), (du, dq)) in counts[view as usize].iter_mut().zip(losses.into_iter().zip(totals)) {
                            *u += du;
                            *q += dq;
                        }
                    }
                }
            }))
            .is_err()
            {
                failures.push((path.clone(), f.func.clone()));
            }
        });
    }
    for (view, classes) in [View::Runtime, View::Borrowck].into_iter().zip(counts) {
        for (k, (u, q)) in classes.into_iter().enumerate() {
            eprintln!("checked {view:?} class={k} unknown={u} queries={q}");
        }
    }
    for (u, q) in counts.into_iter().flatten() {
        ceiling(u, q)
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
        // Each of two correlated alternatives can finish at the
        // first touch, at the second touch, or at Return.
        assert_eq!(paths.len(), 6, "{}", f.func);
        assert_eq!(paths.iter().filter(|p| p.steps.last().unwrap().1 == Normal).count(), 2);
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

fn ceiling(unknown: usize, queries: usize) {
    assert!(unknown * 100 <= queries, "unknown ceiling exceeded: {unknown}/{queries}");
}

/// Replay each read until the first overlapping write (including a
/// successful call destination). Inputs precede the write at that step.
fn field_read(g: &Graph, p: &Path, i: usize, l: Local, field: &[usize]) -> bool {
    let overlaps = |(k, ps): &(Local, Vec<usize>)| *k == l && ps.iter().zip(field).all(|(a, b)| a == b);
    for (offset, &(next, exit)) in p.steps[i..].iter().enumerate() {
        let a = &g.actions[&next];
        if offset > 0 && a.fields.iter().any(overlaps) {
            return true;
        }
        if a.dead == Some(l) || exit != Unwind && a.replaced.iter().any(overlaps) {
            break;
        }
    }
    false
}

/// Check a mixed Assigned atom even when full path enumeration is
/// infeasible. Brute-force the entry-to-join slice in Borrowck. Two
/// prefixes with identical guard progress and last-writer answer have
/// exactly the same continuations. Keep a representative of each.
/// Only positive, outside-loop edge guards can be discharged entirely
/// by a prefix. Other atoms remain outside this sample.
fn mixed_prefixes(g: &Graph, join: Location, l: Local, seed: Location, guards: &[Guard]) -> bool {
    prefixes(g, join, l, seed, guards, None)
}
// The last writer is fixed on arrival, but a Runtime prefix only
// witnesses it if the same symbolic store can reach an accepted end.
fn completes(g: &Graph, i: usize, env: &Env) -> bool {
    if g.view == View::Borrowck {
        return true;
    }
    let mut pending = vec![(i, env.clone())];
    let mut seen = BTreeSet::new();
    while let Some((id, state)) = pending.pop() {
        if !seen.insert((id, state.clone())) {
            continue;
        }
        let block = &g.blocks[id];
        if block.returns || block.diverges && state.block(g, BasicBlock::from_usize(id), Unwind).is_some() {
            return true;
        }
        for &(v, to) in &block.exits {
            if let Some(next) = state.block(g, BasicBlock::from_usize(id), v) {
                pending.push((to.index(), next));
            }
        }
    }
    false
}
pub(super) fn prefixes(
    g: &Graph,
    join: Location,
    l: Local,
    seed: Location,
    guards: &[Guard],
    definite: Option<bool>,
) -> bool {
    assert_eq!(join.statement_index, 0);
    let mut tests = BTreeMap::new();
    for &guard in guards {
        let Guard::Edge { epoch: Epoch::Outside, at, value } = guard else {
            return false;
        };
        tests.insert(at, value);
    }
    // Keep just the blocks that can feed the observation.
    let mut pred = vec![vec![]; g.blocks.len()];
    for (i, b) in g.blocks.iter().enumerate() {
        for &(_, to) in &b.exits {
            pred[to.index()].push(i)
        }
    }
    let mut reaches = vec![false; g.blocks.len()];
    let mut todo = vec![join.block.index()];
    while let Some(i) = todo.pop() {
        if !std::mem::replace(&mut reaches[i], true) {
            todo.extend_from_slice(&pred[i])
        }
    }
    let mut pending = vec![(0, 0, None, Env::default())];
    let mut seen = BTreeSet::new();
    let mut outcomes = [None, None];
    while let Some((i, matched, mut last, env)) = pending.pop() {
        let yes = last == Some(seed);
        if !seen.insert((i, matched, yes, env.clone())) {
            continue;
        }
        if i == join.block.index() && matched == tests.len() && completes(g, i, &env) {
            if let Some(expected) = definite {
                assert_eq!(yes, expected, "sliced contradiction {join:?} {seed:?} {guards:?}");
            }
            outcomes[yes as usize] = Some(last);
            if let [Some(no), Some(_)] = outcomes {
                eprintln!("sample {join:?} {l:?} yes={seed:?} no={no:?} guards={guards:?}");
                return true;
            }
        }
        let b = &g.blocks[i];
        for n in 0..b.len - 1 {
            let at = loc(i, n);
            let a = &g.actions[&at];
            if a.write == Some(l) {
                last = Some(at)
            } else if a.dead == Some(l) {
                last = None
            }
        }
        let term = loc(i, b.len - 1);
        let required = tests.get(&term);
        for &(v, to) in &b.exits {
            if !reaches[to.index()] || required.is_some_and(|&r| r != v) {
                continue;
            }
            let next = if v != Unwind && g.actions[&term].defines(l) { Some(term) } else { last };
            if let Some(known) = env.block(g, BasicBlock::from_usize(i), v) {
                pending.push((to.index(), matched + usize::from(required.is_some()), next, known));
            }
        }
    }
    if let Some(expected) = definite {
        assert!(outcomes[expected as usize].is_some(), "unreached definite {join:?} {seed:?} {guards:?}");
        return true;
    }
    panic!("missing sliced witness {join:?} {l:?} {seed:?} {guards:?} {outcomes:?}");
}
#[test]
#[should_panic(expected = "unknown ceiling")]
fn unknown_substitution() {
    ceiling(1, 100);
    ceiling(2, 100)
}

#[test]
fn checker_probes() {
    let mut checked = 0;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        match f.func.as_str() {
            "replaced" => {
                let g = traces::read(tcx, b, View::Runtime);
                let paths = enumerate(&g).unwrap();
                assert_eq!(paths.len(), 3); // either touch can unwind
                assert!(paths.iter().all(|p| !field_read(&g, p, 2, Local::from_usize(1), &[0])));
            }
            "tag_tests" => {
                let g = traces::read(tcx, b, View::Runtime);
                let paths = enumerate(&g).unwrap();
                assert_eq!(paths.len(), 3);
                assert!(paths.iter().all(|p| !p.steps.iter().any(|x| x.0 == loc(7, 2))));
            }
            "forever" => {
                let mut drops = 0;
                let g = traces::read(tcx, b, View::Borrowck);
                enumerate_counted(&g, &mut drops).unwrap();
                assert_eq!(drops, 1);
                let mut extra = vec![];
                let mut stats = Stats::default();
                walk(&g, &mut stats, &mut extra).unwrap();
                assert!(extra.iter().any(|p| p.steps[..p.cycle.unwrap_or(p.steps.len())]
                    .iter()
                    .filter(|x| x.0 == loc(1, 0))
                    .count()
                    > 4));
            }
            "join" => {
                let g = traces::read(tcx, b, View::Borrowck);
                assert!(mixed_prefixes(&g, loc(3, 0), Local::from_usize(2), loc(1, 0), &[]));
                let mut stats = Stats::default();
                audit(f, &accesses(b), &g, &review::model(tcx, f), &mut stats);
                assert!(stats.assigned >= 2 && stats.checked > 0);
            }
            _ => return,
        }
        checked += 1;
    });
    assert_eq!(checked, 4);
}

#[test]
#[should_panic(expected = "missing sliced witness")]
fn wrong_guarded_sample() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func == "join" {
            let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            let g = traces::read(tcx, b, View::Borrowck);
            // bb0 case 0 forces bb2. An unqualified search would find both stores.
            mixed_prefixes(&g, loc(3, 0), Local::from_usize(2), loc(1, 0), &[edge(0, 6, Case(0))]);
        }
    })
}
#[test]
fn new_reader_pins() {
    let mut checked = 0;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let g = traces::read(tcx, b, View::Runtime);
        match f.func.as_str() {
            "excluded_copy" => assert_eq!(enumerate(&g).unwrap().len(), 3),
            "uniform" => assert!(candidates(&g, &g.actions)[&loc(3, 0)].contains(&(Local::from_usize(2), loc(0, 1)))),
            #[cfg(target_arch = "x86_64")]
            "outputs" => {
                for i in [2, 3] {
                    assert!(candidates(&g, &g.actions)[&loc(3, 0)].contains(&(Local::from_usize(i), loc(1, 1))))
                }
            }
            _ => return,
        }
        checked += 1;
    });
    assert_eq!(checked, 2 + usize::from(cfg!(target_arch = "x86_64")));
}
#[test]
fn irreducible_walk() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != "join" {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let mut g = traces::read(tcx, b, View::Borrowck);
        g.blocks[1].exits = vec![(Normal, loc(2, 0).block)];
        g.blocks[2].exits = vec![(Normal, loc(1, 0).block)];
        let mut stats = Stats::default();
        assert!(walk(&g, &mut stats, &mut vec![]).is_none());
        assert!(stats.visits >= 3 && stats.irreducible == 1);
    })
}

/// Precondition for a route reset to distinguish arrivals: a sequence
/// targeting an edge release whose destination has a second predecessor
/// and can cycle back to the releasing predecessor.
#[test]
#[ignore = "scan natural edge-release targets across the corpus"]
fn release_inventory() {
    use crate::facts::draw_model::sites::FlowRole;
    let mut inputs = 0;
    let mut releases = 0;
    let mut candidates = 0;
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = vec![];
    for e in dir.read_dir().unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files.extend(p.read_dir().unwrap().map(|e| e.unwrap().path()))
        } else { files.push(p) }
    }
    files.sort();
    for path in files.into_iter().filter(|p| p.extension().is_some_and(|e| e == "rs")) {
        inputs += 1;
        compile(path.clone(), |tcx, f| {
            let m = review::model(tcx, f);
            for e in &m.sites.edges {
                if e.role != FlowRole::Sequence || effect(&m, e.to).is_none() {continue}
                let Some(Cut::OnEdge(a,b)) = boundary(&m, e.to, false) else {continue};
                releases += 1;
                for cfg in f.cfgs.iter().flatten() {
                    let mut work = vec![b];
                    let mut seen = BTreeSet::new();
                    while let Some(l) = work.pop() {
                        if seen.insert(l) { work.extend(cfg.successors(l).map(|e| e.1)) }
                    }
                    if seen.contains(&a) {
                        eprintln!("cyclic {:?} {} {a:?}->{b:?}", path, f.func);
                        candidates += 1;
                        break
                    }
                }
            }
        });
    }
    eprintln!("inputs={inputs} sequence_edge_releases={releases} cyclic_upper_bound={candidates}");
}
