//! Reachability in the finite product. Before the observation we may skip
//! any matching visit and select a later one. Only selected visits produce
//! answers. A second pass labels the mixed parts of the solved product.
use super::*;
use cfg::{Graph, Input};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use BranchValue::*;

pub(super) const YES: u8 = 1;
pub(super) const NO: u8 = 2;
pub(super) const UNKNOWN: u8 = 4;
fn verdict(b: bool) -> u8 {
    if b {
        YES
    } else {
        NO
    }
}

/// Value numbers are canonical equivalence classes. Store the same class
/// at each member so killing a representative never kills its copies.
#[derive(Clone, Debug, Default, Hash, Eq, PartialEq)]
struct Value {
    members: BTreeSet<Local>,
    equals: Option<u128>,
    excludes: BTreeSet<u128>,
    tags: Option<std::sync::Arc<[u128]>>,
}
#[derive(Clone, Debug, Default, Hash, Eq, PartialEq)]
struct KnownConsts(BTreeMap<Local, Value>, Option<(Input, Arc<[u128]>)>);
impl KnownConsts {
    fn retain(&mut self, keep: impl Fn(Local) -> bool) {
        self.0.retain(|k, v| {
            v.members.retain(|l| keep(*l));
            keep(*k) && (v.members.len() > 1 || v.equals.is_some() || v.tags.is_some() || !v.excludes.is_empty())
        })
    }
    fn read(&self, src: Input, g: &Graph) -> Value {
        match src {
            Input::Scalar(k) | Input::Tag(k) if g.tracked.contains(&k) => {
                self.0.get(&k).cloned().unwrap_or_else(|| Value {
                    members: BTreeSet::from([k]),
                    tags: g.tags.get(&k).cloned(),
                    ..Value::default()
                })
            }
            Input::Scalar(k) | Input::Tag(k) => Value {
                tags: g.tags.get(&k).cloned(),
                ..Value::default()
            },
            Input::Projected(i) => Value {
                tags: Some(g.projected[i].clone()),
                ..Value::default()
            },
            Input::Literal(i) => Value {
                equals: Some(i),
                ..Value::default()
            },
        }
    }
    fn record(&mut self, v: Value) {
        for k in &v.members {
            self.0.insert(*k, v.clone());
        }
    }
    // Unknown conditions admit both outcomes. A panic observes At,
    // never AfterNormal, and needs no cleanup successor.
    fn assert_passes(&self, g: &Graph, at: Location) -> Option<bool> {
        let b = g.block(at);
        let (input, expected) = b.assertion?;
        if at.statement_index + 1 != b.steps.len() {
            return None;
        }
        Some((self.read(input, g).equals? != 0) == expected)
    }
    // A terminator can finish here even with a feasible normal successor.
    // Use the pre-edge state for both reachability and the monitor.
    fn can_exit_at(&self, g: &Graph, at: Location) -> bool {
        let b = g.block(at);
        b.diverges && at.statement_index + 1 == b.steps.len() && self.assert_passes(g, at) != Some(true)
    }
    fn advance(&self, g: &Graph, l: Location, v: BranchValue) -> Option<Self> {
        if !g.runtime {
            return Some(Self::default());
        }
        let b = g.block(l);
        if self.assert_passes(g, l) == Some(false) {
            return None;
        }
        let e = &b.steps[l.statement_index];
        let mut next = self.clone();
        // Projection and address-exposed range tests can constrain the
        // next comparison of this same place, but only across a bare
        // comparison + switch. Never propagate through a write or call.
        if l.statement_index + 2 != b.steps.len() || !g.bounds.contains_key(&l.block) {
            next.1 = None;
        }
        if let Some(op) = b.switch.filter(|_| l.statement_index + 1 == b.steps.len()) {
            let mut value = self.read(op, g);
            if let Some(i) = value.equals {
                if v != if b.cases.contains(&i) { Case(i) } else { Otherwise } {
                    return None;
                }
            } else {
                match v {
                    Case(i)
                        if value.excludes.contains(&i) || value.tags.as_ref().is_some_and(|ts| !ts.contains(&i)) =>
                    {
                        return None
                    }
                    Case(i) => value.equals = Some(i),
                    Otherwise => {
                        value.excludes.extend(&b.cases);
                        if let Some(tags) = &value.tags {
                            let mut rest = tags.iter().filter(|n| !value.excludes.contains(n));
                            let first = *rest.next()?;
                            if rest.next().is_none() {
                                value.equals = Some(first)
                            }
                        }
                    }
                    _ => {}
                }
                if value.equals.is_some() {
                    value.excludes.clear()
                }
                next.record(value);
            }
            if let Some(test) = g.bounds.get(&l.block) {
                let mut x = self.read(test.operand, g);
                if let Some((op, tags)) = &self.1 {
                    if *op == test.operand {
                        x.tags = Some(tags.clone());
                    }
                }
                let truth = match v {
                    Case(n) => n != 0,
                    Otherwise => b.cases.contains(&0),
                    _ => unreachable!(),
                };
                let accepts = |n: u128| ((n ^ test.sign) < test.limit) == (truth == test.less);
                if let Some(n) = x.equals {
                    if !accepts(n) {
                        return None;
                    }
                } else if let Some(tags) = &x.tags {
                    let possible: Vec<_> = tags
                        .iter()
                        .copied()
                        .filter(|n| accepts(*n) && !x.excludes.contains(n))
                        .collect();
                    if possible.is_empty() {
                        return None;
                    }
                    let narrowed: Arc<[u128]> = possible.into();
                    if x.members.is_empty() {
                        next.1 = Some((test.operand, narrowed.clone()));
                    }
                    x.tags = Some(narrowed);
                    x.excludes.clear();
                    next.record(x);
                }
            }
        }
        if !e.kill.is_empty() {
            next.retain(|k| !e.kill.contains(&k));
        }
        let assignment = e.assign.or_else(|| {
            let (dst, test) = e.compare.as_ref()?;
            let n = self.read(test.src, g).equals?;
            Some((*dst, Input::Literal(test.test(n) as u128)))
        });
        if let Some((dst, src)) = assignment.filter(|(d, _)| g.tracked.contains(d)) {
            let mut value = self.read(src, g);
            value.members.retain(|k| !e.kill.contains(k));
            // The destination has its own finite type even when src
            // carries neither identity nor facts (e.g. a mutable borrow).
            if value.tags.is_none() {
                value.tags = g.tags.get(&dst).cloned();
            }
            value.members.insert(dst);
            next.record(value);
        }
        Some(next)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Obs {
    pub start: Cut,
    pub incoming: Option<Location>,
    pub route: Option<(SegmentPoint, BTreeSet<SegmentPoint>)>,
    pub stops: Vec<Cut>,
    pub span: bool,
    drawn: bool,
    arms: Vec<Vec<(Location, Location, bool)>>,
    avoid: Vec<Cut>,
    unresolved: bool,
}
impl Obs {
    pub(super) fn valid(&self, g: &Graph) -> bool {
        let at = self.start.at();
        !self.unresolved
            && g.valid(at)
            && self.stops.iter().chain(&self.avoid).all(|c| g.valid(c.at()))
            && self
                .incoming
                .is_none_or(|p| g.valid(p) && g.edges(p).any(|(_, to)| to == at))
    }
    fn matches(&self, l: Location, via: Option<(Location, BranchValue)>) -> bool {
        l == self.start.at() && self.incoming.is_none_or(|p| via.is_some_and(|(x, _)| p == x))
    }
    fn advance(&self, on: bool, at: Location, v: BranchValue, to: Location) -> bool {
        let Some((p, avoid)) = &self.route else {
            return false;
        };
        let target = self
            .incoming
            .map_or(self.start, |from| Cut::OnEdge(from, self.start.at()));
        route_step(*p, avoid, target, on, at, v, to)
    }
}
pub(super) fn observations(w: &MarkWitness) -> Vec<Obs> {
    let point = |start: Cut| Obs {
        start: start.notification(),
        incoming: start.incoming(),
        route: None,
        stops: vec![],
        avoid: vec![],
        span: false,
        drawn: false,
        arms: vec![],
        unresolved: false,
    };
    match w {
        MarkWitness::Point(c) => vec![point(*c)],
        MarkWitness::Edge(p, l) => vec![Obs {
            incoming: Some(*p),
            ..point(Cut::Before(*l))
        }],
        MarkWitness::Route { from, avoid, at } => vec![Obs {
            route: Some((*from, avoid.clone())),
            ..point(*at)
        }],
        MarkWitness::DrawnSpan { from, to, avoid, arms } => vec![Obs {
            stops: to.clone(),
            avoid: avoid.clone(),
            arms: arms.clone(),
            span: true,
            drawn: true,
            ..point(*from)
        }],
        MarkWitness::LaneSpan { from, to, avoid } => {
            vec![Obs {
                stops: vec![*to],
                avoid: avoid.clone(),
                span: true,
                ..point(*from)
            }]
        }
        MarkWitness::Span { from, to } if !from.is_empty() => from
            .iter()
            .map(|c| Obs {
                stops: to.clone(),
                span: true,
                ..point(*c)
            })
            .collect(),
        MarkWitness::Union(ws) if !ws.is_empty() => ws.iter().flat_map(observations).collect(),
        _ => vec![Obs {
            unresolved: true,
            ..point(Cut::Before(rustc_middle::mir::START_BLOCK.start_location()))
        }],
    }
}
#[derive(Clone, Hash, Eq, PartialEq)]
enum State<S> {
    Live(S),
    Done(u8),
}
#[derive(Clone, Hash, Eq, PartialEq)]
struct Key<S> {
    at: Location,
    via: Option<(Location, BranchValue)>,
    ph: Phase,
    state: State<S>,
    known: KnownConsts,
    route: bool,
    entered: u64,
}
#[derive(Default)]
struct Node {
    edges: Vec<ArcStep>,
    end: u8,
    mask: u8,
    cycle: u8,
    fallback: u8,
}
#[derive(Clone, Copy)]
struct ArcStep {
    to: usize,
    value: BranchValue,
    select: bool,
}
struct Product<S> {
    keys: Vec<Key<S>>,
    nodes: Vec<Node>,
    postorder: Vec<usize>,

    component: Vec<usize>,
    cutoff: bool,
}

/// Shared by every graph of a single render. Keep the normal observation
/// budget intact (including completion pruning). A failed charge poisons
/// the whole request, never a partial answer. Rendering is single threaded.
#[derive(Debug)]
pub(crate) struct Meter(std::sync::atomic::AtomicUsize);
impl Meter {
    pub(crate) fn new(nodes: usize) -> Arc<Self> {
        Arc::new(Self(nodes.into()))
    }
    pub(crate) fn remaining(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn bind(self: &Arc<Self>, cfg: &Cfg) {
        cfg.0.cache.meter.set(self.clone()).expect("one meter per render");
    }
}
fn charge(g: &Graph, n: usize) -> bool {
    let Some(m) = g.cache.meter.get() else { return true };
    m.0.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |v| {
        Some(v.saturating_sub(n))
    })
    .unwrap()
        >= n
}

/// Per frozen body and view. The reverse slice is independent of the
/// monitor and the instruction within the target block. The forward
/// Runtime index also distinguishes the typed store at block entry.
/// Neither cache stores a monitor verdict, via, or selection state.
#[derive(Default, Debug)]
pub(super) struct PrefixCache {
    meter: OnceLock<Arc<Meter>>,
    slices: Mutex<BTreeMap<BasicBlock, Arc<[bool]>>>,
    completing: OnceLock<Option<HashSet<(BasicBlock, KnownConsts)>>>,
}

// A sticky answer is usable only on a path with a finite continuation.
// Build the monitor-free product once and walk backwards from all finite exits.
// Bound this optional acceleration separately. A miss falls back to
// carrying the sticky state to the end in the ordinary bounded product.
fn completing(g: &Graph) -> Option<HashSet<(BasicBlock, KnownConsts)>> {
    let start = (rustc_middle::mir::START_BLOCK, KnownConsts::default());
    let mut ids = HashMap::from([(start.clone(), 0)]);
    let mut entries = vec![start];
    let mut pred = vec![vec![]];
    let mut todo = vec![];
    let mut i = 0;
    let mut remaining = Budget::default().nodes;
    while i < entries.len() {
        let (bb, mut known) = entries[i].clone();
        let block = &g.blocks[bb.index()];
        if !charge(g,block.steps.len()) { return None; }
        remaining = remaining.checked_sub(block.steps.len())?;
        let mut at = bb.start_location();
        while at.statement_index + 1 < block.steps.len() {
            known = known.advance(g, at, Normal)?;
            at = at.successor_within_block();
        }
        if block.returns || known.can_exit_at(g, at) {
            todo.push(i)
        }
        for &(v, to) in &block.exits {
            if !charge(g,1) { return None; }
            remaining = remaining.checked_sub(1)?;
            let Some(mut next) = known.advance(g, at, v) else {
                continue;
            };
            next.retain(|l| g.blocks[to.index()].live.contains(&l));
            let key = (to, next);
            let id = *ids.entry(key.clone()).or_insert_with(|| {
                pred.push(vec![]);
                entries.push(key);
                entries.len() - 1
            });
            pred[id].push(i);
        }
        i += 1;
    }
    let mut live = HashSet::new();
    while let Some(i) = todo.pop() {
        if live.insert(entries[i].clone()) {
            todo.extend_from_slice(&pred[i])
        }
    }
    Some(live)
}

fn product<M: Monitor>(g: &Graph, obs: &Obs, m: &M, budget: Budget) -> Option<Product<M::S>> {
    if !charge(g, 1) {
        return None;
    }
    product_on(g, obs, m, budget, &predecessors(g, obs), None)
}
fn predecessors(g: &Graph, obs: &Obs) -> Arc<[bool]> {
    let target = obs.start.at().block;
    if let Some(slice) = g.cache.slices.lock().unwrap().get(&target) {
        return slice.clone();
    }
    if !charge(g, g.blocks.len() + g.blocks.iter().map(|b| b.exits.len()).sum::<usize>()) {
        // No further product nodes can be allocated.
        return Arc::from([]);
    }
    // A prefix outside this reverse closure cannot select the cut.
    let mut pred = vec![vec![]; g.blocks.len()];
    for (i, b) in g.blocks.iter().enumerate() {
        for &(_, to) in &b.exits {
            pred[to.index()].push(i)
        }
    }
    let mut reachable = vec![false; pred.len()];
    let mut stack = vec![obs.start.at().block.index()];
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut reachable[i], true) {
            stack.extend_from_slice(&pred[i])
        }
    }
    let reachable: Arc<[bool]> = reachable.into();
    let mut cache = g.cache.slices.lock().unwrap();
    // Bound retained slices to one MiB per view even on huge bodies.
    if (cache.len() + 1).saturating_mul(g.blocks.len()) <= 1 << 20 {
        cache.insert(target, reachable.clone());
    }
    reachable
}
fn product_on<M: Monitor>(
    g: &Graph,
    obs: &Obs,
    m: &M,
    budget: Budget,
    reachable: &[bool],
    commit: Option<fn(&mut M::S, BranchValue)>,
) -> Option<Product<M::S>> {
    assert!(budget.nodes > 0);
    let live = if g.runtime && !g.empty && budget.nodes >= Budget::default().nodes {
        g.cache.completing.get_or_init(|| completing(g)).as_ref()
    } else {
        None
    };
    let mut cutoff = false;
    let start = Key {
        route: false,
        entered: 0,
        at: rustc_middle::mir::START_BLOCK.start_location(),
        via: None,
        ph: Phase::Before,
        state: State::Live(m.init()),
        known: KnownConsts::default(),
    };
    let mut ids = HashMap::from([(start.clone(), 0)]);
    let mut keys = vec![start];
    let mut nodes: Vec<Node> = vec![];
    while nodes.len() < keys.len() {
        if !charge(g,1) {return None;}
        let k = keys[nodes.len()].clone();
        let at = k.at;
        let mut n = Node::default();
        if g.empty || at.statement_index == 0 && live.is_some_and(|set| !set.contains(&(at.block, k.known.clone()))) {
            nodes.push(n);
            continue;
        }
        if k.ph != Phase::Before && !(obs.drawn && k.ph == Phase::Inside) {
            n.fallback = match &k.state {
                State::Live(s) => verdict(m.at_end(s)),
                State::Done(v) => *v,
            };
        }
        // A competing lane boundary invalidates this particular selection.
        // Even a sticky verdict must wait until the segment is established.
        let boundary = |c: Cut| c.at() == at && c.incoming().is_none_or(|p| k.via.is_some_and(|(l, _)| l == p));
        let stops_before = obs
            .stops
            .iter()
            .any(|&c| boundary(c) && matches!(c.notification(), Cut::Before(_)));
        // Compare cuts, not instruction locations. The next At can
        // close this span before an AfterNormal start is reached again.
        let reentry = k.ph == Phase::Inside && obs.matches(at, k.via);
        let restart_after = reentry && matches!(obs.start, Cut::AfterNormal(_));
        let excluded =
            |cut| obs.avoid.iter().any(|&c| boundary(c) && c.notification() == cut) || reentry && obs.start == cut;
        if k.ph == Phase::Inside
            && !stops_before
            && (excluded(Cut::Before(at)) || !obs.stops.contains(&Cut::At(at)) && excluded(Cut::At(at)))
        {
            nodes.push(n);
            continue;
        }
        let can_select = k.ph == Phase::Before && obs.matches(at, k.via) && (obs.route.is_none() || k.route);
        for select in [false, true].into_iter().filter(|s| !*s || can_select) {
            if can_select && !select && g.inner(at.block).is_none() {
                continue; // the cut cannot recur
            }
            let active = select || k.ph != Phase::Before;
            let span = obs.span;
            let after = select && matches!(obs.start, Cut::AfterNormal(_));
            let before = select && matches!(obs.start, Cut::Before(_));
            if before && !stops_before && !obs.stops.contains(&Cut::At(at)) && excluded(Cut::At(at)) {
                continue;
            }
            let step = |state: &State<M::S>, cut, via, ph| match state {
                State::Done(v) => State::Done(*v),
                State::Live(s) => match m.step(cut, via, ph, s) {
                    Step::Yes => State::Done(YES),
                    Step::No => State::Done(NO),
                    Step::Continue(t) => State::Live(t),
                },
            };
            let mut state = k.state.clone();
            if before {
                state = step(&state, Cut::Before(at), k.via, Phase::Inside);
            }
            let ph = if after {
                Phase::Before
            } else if select {
                if before && (!span || stops_before) {
                    Phase::After
                } else {
                    Phase::Inside
                }
            } else if k.ph == Phase::Inside && stops_before {
                Phase::After
            } else {
                k.ph
            };
            state = step(&state, Cut::At(at), k.via, ph);
            let at_stop = !after && obs.stops.contains(&Cut::At(at));
            let after_stop = obs.stops.contains(&Cut::AfterNormal(at));
            let pending = span && ph == Phase::Inside && !at_stop;
            // A pending drawn span is not evidence, even after a
            // sticky No. Qualify at the first actual stop, then retain
            // the ordinary view's suffix/completion requirements.
            if obs.drawn && active && !after && !pending && k.ph != Phase::After
                && k.entered.count_ones() as usize != obs.arms.len() {
                continue;
            }
            if active && !after && !pending && (!g.runtime || live.is_some()) {
                if let State::Done(answer) = state {
                    n.end |= answer;
                    continue;
                }
            }
            let mut terminal = true;
            for (value, to) in g.edges(at) {
                terminal = false;
                if !active && !reachable[to.block.index()] {
                    continue;
                }
                let normal = value.normal();
                if after && !normal {
                    continue;
                }
                let mut entered = k.entered;
                if obs.drawn && (after || pending || !active) {
                    let mut leaves = false;
                    for (i, exits) in obs.arms.iter().enumerate() {
                        if let Some(&(_,_,chosen)) = exits.iter().find(|&&(a,b,_)| (a,b) == (at,to)) {
                            if chosen {
                                entered |= 1 << i;
                            } else {
                                entered &= !(1 << i);
                                leaves = active;
                            }
                        }
                    }
                    if leaves || pending && after_stop && (!normal || entered.count_ones() as usize != obs.arms.len()) {
                        continue;
                    }
                }
                let Some(mut known) = k.known.advance(g, at, value) else {
                    continue;
                };
                if to.statement_index == 0 {
                    let live = &g.block(to).live;
                    known.retain(|k| live.contains(&k));
                }
                let via = Some((at, value));
                if pending && !after_stop && normal && (restart_after || obs.avoid.contains(&Cut::AfterNormal(at))) {
                    continue;
                }
                let state = if after || pending && normal && after_stop {
                    step(&state, Cut::AfterNormal(at), via, Phase::Inside)
                } else {
                    state.clone()
                };
                let stopped = ph == Phase::After || at_stop || after_stop;
                let next_ph = if !active {
                    Phase::Before
                } else if span && !stopped {
                    Phase::Inside
                } else {
                    Phase::After
                };
                let mut state = state;
                if let (Some(apply), State::Live(s)) = (commit, &mut state) {
                    apply(s, value)
                }
                // The specialized At-only last-definition pass has
                // consumed via before interning. General monitors may
                // arm at a selected Before and inspect via at At.
                let needs = (to == obs.start.at()
                    && (commit.is_none() && next_ph == Phase::Before || obs.incoming.is_some()))
                    || obs.stops.iter().chain(&obs.avoid).any(|c| c.at() == to)
                    || matches!(&state,State::Live(s) if m.needs_via(s));
                let route = !active && obs.advance(k.route && !obs.matches(at, k.via), at, value, to);
                let next = Key {
                    at: to,
                    via: via.filter(|_| needs),
                    ph: next_ph,
                    state,
                    known,
                    route,
                    entered,
                };
                // Keep the unexpanded remainder on its parent. No allocation
                // per child once the last permitted key was interned.
                let id = if let Some(&id) = ids.get(&next) {
                    id
                } else if keys.len() < budget.nodes {
                    let id = keys.len();
                    ids.insert(next.clone(), id);
                    keys.push(next);
                    id
                } else {
                    cutoff = true;
                    n.end |= UNKNOWN;
                    continue;
                };
                n.edges.push(ArcStep { to: id, value, select });
            }
            let b = g.block(at);
            let diverges = k.known.can_exit_at(g, at);
            if active && (terminal && b.returns || !after && (terminal && !g.runtime || diverges)) {
                if obs.drawn && (after || pending) && !(pending && after_stop && g.block(at).returns
                    && k.entered.count_ones() as usize == obs.arms.len()) {
                    continue;
                }
                if pending && !after_stop && g.block(at).returns && excluded(Cut::AfterNormal(at)) {
                    continue;
                }
                if after || pending && g.block(at).returns && after_stop {
                    state = step(&state, Cut::AfterNormal(at), Some((at, Normal)), Phase::Inside)
                }
                n.end |= match state {
                    State::Done(b) => b,
                    State::Live(_) if diverges && !m.observes_interruption() => continue,
                    State::Live(s) => verdict(m.at_end(&s)),
                };
            }
        }
        nodes.push(n)
    }
    // A cycle before selection is not an observation. Once selected an
    // infinite suffix witnesses at_end only if the SCC agrees.
    let mut seen = vec![0; nodes.len()];
    let mut stack = vec![(0, 0)];
    let mut postorder = Vec::new();
    let mut pred = vec![vec![]; nodes.len()];
    while let Some((i, j)) = stack.pop() {
        seen[i] = 1;
        let Some(e) = nodes[i].edges.get(j).copied() else {
            postorder.push(i);
            seen[i] = 2;
            continue;
        };
        pred[e.to].push(i);
        stack.push((i, j + 1));
        match seen[e.to] {
            0 => stack.push((e.to, 0)),
            _ => {}
        }
    }
    // Kosaraju's reverse pass. An order-dependent fallback is unknown,
    // never evidence of two different concrete outcomes.
    seen.fill(0);
    let mut components = vec![0; nodes.len()];
    for &root in postorder.iter().rev() {
        if seen[root] != 0 {
            continue;
        }
        let mut component = vec![];
        let mut todo = vec![root];
        let mut mask = 0;
        while let Some(i) = todo.pop() {
            if seen[i] != 0 {
                continue;
            }
            seen[i] = 1;
            components[i] = root;
            component.push(i);
            mask |= nodes[i].fallback;
            todo.extend(pred[i].iter().copied());
        }
        if component.len() > 1 || pred[root].contains(&root) {
            // Only finite exits seed the Runtime fixpoint. In particular
            // replay cannot use a hit (or its absence) on a rejected span.
            if !g.runtime {
                debug_assert_ne!(mask, YES | NO, "at_end must be invariant around a pending cycle");
                for i in component {
                    nodes[i].cycle = if mask == (YES | NO) { UNKNOWN } else { mask };
                }
            }
        }
    }
    propagate(&mut nodes, &pred);
    Some(Product {
        keys,
        nodes,
        postorder,
        component: components,
        cutoff,
    })
}
fn propagate(nodes: &mut [Node], pred: &[Vec<usize>]) {
    let mut queue = VecDeque::new();
    for (i, n) in nodes.iter_mut().enumerate() {
        n.mask = n.end | n.cycle;
        if n.mask != 0 {
            queue.push_back(i)
        }
    }
    while let Some(i) = queue.pop_front() {
        let mask = nodes[i].mask;
        for &j in &pred[i] {
            if nodes[j].mask | mask != nodes[j].mask {
                nodes[j].mask |= mask;
                queue.push_back(j)
            }
        }
    }
}
impl<S> Product<S> {
    /// Intern equivalent decision subtrees in postorder. Unfinished
    /// backedges are distinct anchors. We only suppress a guard, never
    /// jump over a selection, visit boundary or event. Retain a test in
    /// every history if any context needs it (including replay inputs).
    fn decisions(&self, events: &[Obs], inputs: &[&Support]) -> (BTreeSet<Location>, BTreeSet<usize>) {
        let mut fold = BTreeSet::new();
        let mut heads = vec![None; self.nodes.len()];
        let mut keep = BTreeSet::new();
        for g in inputs.iter().flat_map(|s| &s.atoms).flat_map(|a| &a.guards) {
            if let Guard::Edge { at, .. }
            | Guard::LatchAgain { at, .. }
            | Guard::LatchExit { at, .. }
            | Guard::Skipped { at, .. } = g
            {
                keep.insert(*at);
            }
        }
        let mut classes: Vec<usize> = (32..self.nodes.len() + 32).collect();
        let mut intern = HashMap::new();
        let mut exceptional = HashMap::new();
        for &i in &self.postorder {
            let k = &self.keys[i];
            let n = &self.nodes[i];
            if events.is_empty() && n.mask.count_ones() <= 1 {
                classes[i] = n.mask as usize;
                continue;
            }
            let next: Vec<_> = n
                .edges
                .iter()
                .filter(|e| self.nodes[e.to].mask != 0)
                .map(|e| (e.value, e.select, classes[e.to]))
                .collect();
            let distinct = next.iter().any(|e| e.2 != next[0].2);
            let event = events.iter().any(|o| o.matches(k.at, k.via));
            // A single guard cannot distinguish two successors with
            // identical branch values. Keep their witnessed aggregate
            // instead of splitting on a later, partially observed test.
            if distinct && events.is_empty() && inputs.is_empty() {
                let mut choices = BTreeMap::new();
                if next
                    .iter()
                    .any(|&(v, select, class)| choices.insert((v, select), class).is_some_and(|old| old != class))
                {
                    fold.insert(i);
                }
            }
            if distinct || event {
                keep.insert(k.at);
            }
            if event || keep.contains(&k.at) || n.cycle != 0 && next.is_empty() {
                let id = intern.len() + self.nodes.len() + 32;
                heads[i] = Some(k.at);
                let identity = (!events.is_empty() || !inputs.is_empty()).then_some(k.at);
                // Two consecutive fallible operations with the same
                // exceptional continuation have the verdict tree of one:
                // either both return, or the common unwind arm wins.
                let call = match next.as_slice() {
                    [(Normal, false, ok), (Unwind, false, err)] if identity.is_none() && n.cycle == 0 && n.end == 0 => {
                        Some((*ok, *err))
                    }
                    _ => None,
                };
                if let Some((ok, err)) = call {
                    if exceptional.get(&ok) == Some(&err) {
                        classes[i] = ok;
                        continue;
                    }
                }
                classes[i] = *intern.entry((identity, event, n.end, n.cycle, next)).or_insert(id);
                if let Some((_, err)) = call {
                    exceptional.insert(classes[i], err);
                }
            } else if let Some(e) = next.first() {
                let mut sites = n
                    .edges
                    .iter()
                    .filter(|a| self.nodes[a.to].mask != 0)
                    .map(|a| heads[a.to]);
                let head = sites.next().flatten();
                // Equal verdict trees at different calls have no common
                // MIR test to name. Keep their witnessed aggregate.
                if inputs.is_empty() && events.is_empty() && sites.any(|h| h != head) {
                    fold.insert(i);
                }
                heads[i] = head;
                classes[i] = e.2
            } else {
                classes[i] = n.mask as usize
            }
        }
        (keep, fold)
    }
}

/// A suffix contains only visible decisions. Before the selection, `back`
/// counts header crossings going backwards (older visits saturate at 2).
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(super) struct Row {
    pub guards: Vec<Guard>,
    pub mask: u8,
    pub events: BTreeSet<u32>,
    pub back: u8,
    /// An unfinished trace is never evidence that a test was skipped.
    pub open: bool,
}
impl Row {
    fn unfinished() -> Self {
        Self {
            back: 2,
            ..Self::leaf(UNKNOWN, true)
        }
    }
    fn leaf(mask: u8, open: bool) -> Self {
        Self {
            guards: vec![],
            mask,
            events: BTreeSet::new(),
            back: 0,
            open,
        }
    }
}
#[derive(Default)]
struct Work {
    labels: usize,
    cutoff: bool,
}
/// Build the reverse graph of product nodes, lifting only the post-cut
/// visit (current, next, later). Propagate distinct suffixes to predecessors
/// to a fixed point. In particular, a reconverging prefix is never cloned.
fn labels<S>(
    p: &Product<S>,
    g: &Graph,
    obs: &Obs,
    events: Option<&[Obs]>,
    inputs: &[&Support],
    limit: usize,
    work: &mut Work,
) -> Vec<Row> {
    let lp = g.inner(obs.start.at().block);
    let replay = events.is_some();
    let events = events.unwrap_or_default();
    let (keep, fold) = p.decisions(events, inputs);
    let stride = if lp.is_some() { 3 } else { 1 };
    let size = p.nodes.len() * stride;
    let mut pred = vec![vec![]; size];
    let mut queue = VecDeque::new();
    let mut seen = vec![false; size];
    let mut stack = vec![0];
    // Charge every retained or pending suffix, including roots. If
    // the frontier will not fit, discard the whole partial partition.
    // No unfinished suffix can acquire entry or skipped-test guards.
    macro_rules! enqueue {
        ($id:expr,$row:expr) => {{
                    if work.labels == limit || !charge(g,1) {
                        work.cutoff = true;
                        return vec![Row::unfinished()];
                    }
                    work.labels += 1;
                    queue.push_back(($id, $row));
                }};
    }
    let mut cycles = vec![];
    while let Some(id) = stack.pop() {
        let (i, ahead) = (id / stride, id % stride);
        let (n, k) = (&p.nodes[i], &p.keys[i]);
        if n.mask == 0 || std::mem::replace(&mut seen[id], true) {
            continue;
        }
        let complete = !replay
            && (lp.is_none() && fold.contains(&i)
                || (lp.is_none() || k.ph != Phase::Before) && n.mask.count_ones() == 1);
        if complete || n.end != 0 {
            let mut row = Row::leaf(
                if complete { n.mask } else { n.end },
                complete || !g.edges(k.at).next().is_none() || n.end == UNKNOWN,
            );
            if k.ph == Phase::Before {
                if let Some(l) = lp {
                    // An unfinished prefix can precede *any* subsequent
                    // visit. No loop test or entry label has an epoch yet.
                    if row.mask & UNKNOWN != 0 {
                        row.back = 2
                    } else {
                        row.guards.push(Guard::EnteredInitial(l))
                    }
                }
            }
            enqueue!(id, row);
            if complete {
                continue;
            }
        }
        for &e in &n.edges {
            if p.nodes[e.to].mask == 0 {
                continue;
            }
            let to = p.keys[e.to].at;
            let mut next = ahead;
            if let Some(l) = lp {
                if k.ph != Phase::Before || e.select {
                    if !g.loops[&l].contains(&to.block) {
                        next = 2
                    } else if to == l.0.start_location() {
                        next = (ahead + 1).min(2)
                    }
                }
            }
            let child = e.to * stride + next;
            pred[child].push((id, e));
            stack.push(child);
            // Only a cycle that can repeat with the visit unchanged
            // supplies a terminal suffix. Seed at its actual backedge.
            if n.cycle != 0
                && next == ahead
                && p.nodes[e.to].cycle != 0
                && to.statement_index == 0
                && g.loops
                    .get(&LoopId(to.block))
                    .is_some_and(|bs| bs.contains(&k.at.block))
                && p.component[i] == p.component[e.to]
            {
                cycles.push((id, child, n.cycle));
            }
        }
    }
    // The return path must also stay in this expanded visit. An
    // inner backedge can recur in the original SCC only because an
    // outer iteration resets its condition. Walk actual retained arcs.
    let mut reached = vec![0; size];
    for (index, (tail, head, mask)) in cycles.into_iter().enumerate() {
        let mut worklist = vec![tail];
        while let Some(j) = worklist.pop() {
            if j == head {
                enqueue!(tail, Row::leaf(mask, false));
                break;
            }
            if reached[j] == index + 1 {
                continue;
            }
            reached[j] = index + 1;
            worklist.extend(pred[j].iter().filter_map(|&(k, _)| {
                (k % stride == tail % stride && p.component[k / stride] == p.component[tail / stride]).then_some(k)
            }));
        }
    }
    let mut memo = HashSet::new();
    let mut out = vec![];

    while let Some((mut id, mut row)) = queue.pop_front() {
        // Linear stretches have no label of their own. Forward their
        // suffix unchanged to the closest decision, event or merge.
        {
            while id != 0 && pred[id].len() == 1 {
                let at = p.keys[id / stride].at;
                if events.iter().any(|o| o.start.at() == at) {
                    break;
                }
                let (parent, edge) = pred[id][0];
                let prev = p.keys[parent / stride].at;
                // Never jump over selection, a lap change, a loop
                // boundary or a potential latch/exit guard.
                if lp.is_some_and(|l| edge.select || at.block != prev.block || at == l.0.start_location()) {
                    break;
                }
                if keep.contains(&prev) || events.iter().any(|o| o.start.at() == prev) {
                    break;
                }
                id = parent;
            }
        }
        let (i, ahead) = (id / stride, id % stride);
        let k = &p.keys[i];
        if ahead == 0 && row.back == 0 {
            for (j, o) in events.iter().enumerate() {
                if o.matches(k.at, k.via) && (!matches!(o.start, Cut::AfterNormal(_)) || g.block(k.at).returns) {
                    row.events.insert(j as u32);
                }
            }
        }
        if !memo.insert((id, row.clone())) {
            continue;
        }
        if id == 0 {
            out.push(row);
            continue;
        }
        for &(parent, e) in &pred[id] {
            let (j, lap) = (parent / stride, parent % stride);
            let prev = &p.keys[j];
            let at = prev.at;
            let mut r = row.clone();
            let before = prev.ph == Phase::Before && !e.select;
            let mut guard = None;
            let branch = g.block(at).steps.len() == at.statement_index + 1 && g.block(at).exits.len() > 1;
            let retain = branch && keep.contains(&at);
            if let Some(l) = lp {
                let members = &g.loops[&l];
                if before && !members.contains(&at.block) && members.contains(&k.at.block) {
                    r.back = 2
                }
                let again = k.at == l.0.start_location() && members.contains(&at.block);
                if before && again && r.back < 2 {
                    r.back = (r.back + 1).min(2);
                    for x in &mut r.guards {
                        if *x == Guard::EnteredInitial(l) {
                            *x = Guard::EnteredBackedge(l)
                        }
                    }
                }
                let visit = if before {
                    [Some(Visit::Current), Some(Visit::Prev), None][r.back as usize]
                } else {
                    [Some(Visit::Current), Some(Visit::Next), None][lap]
                };
                if let Some(visit) = visit {
                    if again {
                        guard = Some(Guard::LatchAgain {
                            lp: l,
                            visit,
                            at,
                            value: e.value,
                        });
                    } else if branch && g.inner(at.block) == lp {
                        if !members.contains(&k.at.block) {
                            guard = Some(Guard::LatchExit {
                                lp: l,
                                visit,
                                at,
                                value: e.value,
                            });
                        } else if retain {
                            guard = Some(Guard::Edge {
                                epoch: Epoch::In(l, visit),
                                at,
                                value: e.value,
                            });
                        }
                    }
                }
            }
            if retain && g.inner(at.block).is_none() {
                guard = Some(Guard::Edge {
                    epoch: Epoch::Outside,
                    at,
                    value: e.value,
                })
            }
            if let Some(guard) = guard {
                r.guards.insert(0, guard)
            }
            if e.select {
                if let Some(l) = lp {
                    r.guards.insert(0, Guard::EnteredInitial(l))
                }
            }
            if lap == 0 && r.back == 0 && e.value.normal() {
                for (j, o) in events.iter().enumerate() {
                    if o.start == Cut::AfterNormal(at) {
                        r.events.insert(j as u32);
                    }
                }
            }
            enqueue!(parent, r);
        }
    }
    out
}

struct Trace;
impl Monitor for Trace {
    type S = ();
    fn init(&self) {}
    fn step(&self, _: Cut, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
        Step::Continue(())
    }
    fn at_end(&self, _: &()) -> bool {
        true
    }
}
pub(super) fn replay(cfg: &Cfg, o: &Obs, events: &[Obs], inputs: &[&Support], out: &mut Support) -> Option<Vec<Row>> {
    if !o.valid(&cfg.0) || events.iter().any(|s| s.route.is_some() || !s.valid(&cfg.0)) {
        out.invalid += 1;
        return None;
    }
    if !cfg.0.reducible() {
        out.irreducible += 1;
        return None;
    }
    let b = out.budget;
    if b.nodes == 0 {
        out.cutoffs += 1;
        return None;
    }
    let Some(p) = product(&cfg.0, o, &Trace, b) else {
        out.cutoffs += 1;
        return None;
    };
    let mut work = Work::default();
    let rows = labels(&p, &cfg.0, o, Some(events), inputs, b.labels, &mut work);
    out.nodes += p.nodes.len().min(b.nodes);
    out.labels += work.labels;
    out.cutoffs += usize::from(work.cutoff || p.cutoff);
    Some(rows)
}
/// A missing graph or unresolved mark is unknown. A valid unreachable
/// observation has empty support. A cutoff cannot become a universal.
pub fn solve<M: Monitor>(facts: &BodyFacts, dom: &Domain, m: &M, budget: Budget) -> Support {
    let Some(cfg) = facts.cfgs[dom.view as usize].as_ref() else {
        return Support::missing(dom);
    };
    if dom.body != BodyId::new(facts.def_id, facts.func.clone()) {
        return Support::missing(dom);
    }
    let mut out = Support::new(cfg, dom);
    out.budget = budget;
    for (i, o) in observations(&dom.witness).iter().enumerate() {
        let id = i as u32;
        if !o.valid(&cfg.0) || o.span != (dom.window == Window::Throughout) {
            out.invalid += 1;
            out.push(id, vec![], UNKNOWN);
            continue;
        }
        if budget.nodes == 0 {
            out.cutoffs += 1;
            out.push(id, vec![], UNKNOWN);
            continue;
        }
        let Some(p) = product(&cfg.0, o, m, budget) else {
            out.cutoffs+=1;
            out.push(id,vec![],UNKNOWN);
            continue;
        };
        let first = out.atoms.len();
        emit(&p, cfg, o, id, &mut out);
        // Uniform answers need no decision tree, but the drawn domain
        // itself can imply a switch outcome. Only one distinct chosen
        // edge with a unique switch value proves a guard.
        if matches!(dom.mark, MarkRef::Stroke { .. }) && !p.cutoff {
            let arms = o.arms.iter().filter_map(|group| {
                let mut chosen = group.iter().filter(|e| e.2);
                let &(a, b, _) = chosen.next()?;
                chosen.all(|e| (e.0, e.1) == (a, b)).then_some((a, b))
            });
            for (at, to) in arms.chain(o.incoming.map(|a| (a, o.start.at()))) {
                if cfg.loop_at(at).is_some() {
                    continue;
                }
                let mut edges = cfg.successors(at).filter(|e| e.1 == to);
                if let Some((value @ (Case(_) | Otherwise), _)) = edges.next() {
                    if edges.next().is_none() {
                        let guard = Guard::Edge { epoch: Epoch::Outside, at, value };
                        for atom in &mut out.atoms[first..] {
                            if !atom.guards.contains(&guard) {
                                atom.guards.push(guard);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}
fn emit<S>(p: &Product<S>, cfg: &Cfg, o: &Obs, id: u32, out: &mut Support) {
    let budget = out.budget;
    out.nodes += p.nodes.len().min(budget.nodes);
    let mut work = Work::default();
    let old = out.cutoffs;
    match p.nodes[0].mask {
        0 => {}
        YES | NO | UNKNOWN => out.push(id, vec![], p.nodes[0].mask),
        mixed if !cfg.0.reducible() => {
            out.irreducible += 1;
            out.push(id, vec![], mixed)
        }
        _ => {
            let rows = labels(&p, &cfg.0, o, None, &[], budget.labels, &mut work);
            out.labels += work.labels;
            out.partition(id, &rows)
        }
    }
    if p.cutoff || work.cutoff {
        out.cutoffs = old + 1
    }
}
/// Assigned decides on the selected At, never earlier. Its prefix
/// state is seed-independent. Build that graph once per local and
/// evaluate the actual monitor at each selection for each seed.
#[cfg(test)]
pub(super) fn assignments<'a>(cfg: &Cfg, d: &Domain, groups: Vec<Vec<tests::Assigned<'a>>>) -> (usize, Vec<Support>) {
    let o = &observations(&d.witness)[0];
    assert!(matches!(o.start, Cut::At(_)) && !o.span && o.valid(&cfg.0));
    // The grouped evaluator requires verdicts at the selected node.
    // Without the optional finite-suffix index that shortcut is unavailable.
    if cfg.0.runtime && !cfg.0.empty && cfg.0.cache.completing.get_or_init(|| completing(&cfg.0)).is_none() {
        return (0, vec![]);
    }
    let reach = predecessors(&cfg.0, o);
    let mut outputs = vec![];
    let mut nodes = 0;
    for group in groups {
        // Commit successful outputs before interning. Two exceptional
        // edges with the same last store share one cleanup continuation.
        let mut p = product_on(
            &cfg.0,
            o,
            &group[0],
            Budget::default(),
            &reach,
            Some(|s, v| {
                if let Some(at) = s.1.take() {
                    if matches!(v, Normal | Asm(_)) {
                        s.0 = Some(at)
                    }
                }
            }),
        )
        .unwrap();
        nodes += p.nodes.len();
        let mut pred = Vec::new();
        let mut sites = vec![];
        if group.len() > 1 {
            pred.resize_with(p.nodes.len(), Vec::new);
            for (i, n) in p.nodes.iter().enumerate() {
                for e in &n.edges {
                    pred[e.to].push(i)
                }
                if n.end & (YES | NO) != 0 {
                    sites.push(i)
                }
            }
        }
        for (index, m) in group.into_iter().enumerate() {
            if index != 0 {
                for &i in &sites {
                    let k = &p.keys[i];
                    assert_eq!(k.at, o.start.at());
                    let State::Live(ref s) = k.state else { unreachable!() };
                    let answer = match m.step(o.start, k.via, Phase::Inside, s) {
                        Step::Yes => YES,
                        Step::No => NO,
                        Step::Continue(_) => unreachable!(),
                    };
                    p.nodes[i].end = (p.nodes[i].end & UNKNOWN) | answer;
                }
                propagate(&mut p.nodes, &pred);
            }
            let mut out = Support::new(cfg, d);
            emit(&p, cfg, o, 0, &mut out);
            outputs.push(out)
        }
    }
    (nodes, outputs)
}

#[cfg(test)]
mod cost {
    use super::*;
    use std::sync::Arc;
    fn block(exits: Vec<(BranchValue, usize)>) -> cfg::Block {
        cfg::Block {
            steps: Arc::from([cfg::Effect::default()]),
            exits: exits.into_iter().map(|(v, b)| (v, BasicBlock::from_usize(b))).collect(),
            returns: false,
            diverges: false,
            assertion: None,
            guard: None,
            call: false,
            switch: None,
            cases: vec![],
            live: BTreeSet::new(),
        }
    }
    fn graph(blocks: Vec<cfg::Block>) -> Graph {
        Graph {
            blocks,
            loops: Default::default(),
            tracked: Default::default(),
            runtime: false,
            tags: Default::default(),
            projected: vec![],
            bounds: Default::default(),
            empty: false,
            captured: Default::default(),
            cache: Default::default(),
        }
    }
    fn entry() -> Obs {
        observations(&MarkWitness::Point(Cut::At(BasicBlock::from_usize(0).start_location()))).remove(0)
    }
    #[test]
    fn wide_frontier() {
        let mut blocks = vec![block((1..=256).map(|i| (Case(i as u128), i)).collect())];
        blocks.extend((0..256).map(|_| block(vec![])));
        let p = product(&graph(blocks), &entry(), &Trace, Budget { nodes: 1, labels: 100 }).unwrap();
        assert!(p.cutoff && p.keys.len() <= 2 && p.nodes.len() <= 2);
    }
    #[test]
    fn irrelevant_loop() {
        struct Last;
        impl Monitor for Last {
            type S = ();
            fn init(&self) {}
            fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
                if c.at().block.index() == 48 {
                    Step::Yes
                } else {
                    Step::Continue(())
                }
            }
            fn at_end(&self, _: &()) -> bool {
                false
            }
        }
        let mut blocks = vec![];
        for i in (0..48).step_by(3) {
            blocks.push(block(vec![(Case(0), i + 1), (Otherwise, i + 2)]));
            for _ in 0..2 {
                blocks.push(block(vec![(Normal, i + 3), (Unwind, 49)]))
            }
        }
        blocks.push(block(vec![(Normal, 48)]));
        blocks.push(block(vec![]));
        let mut g = graph(blocks);
        let h = BasicBlock::from_usize(48);
        g.loops.insert(LoopId(h), BTreeSet::from([h]));
        let p = product(&g, &entry(), &Last, Budget::default()).unwrap();
        let mut w = Work::default();
        let r = labels(&p, &g, &entry(), None, &[], 20000, &mut w);
        eprintln!("diamonds nodes={} labels={}", p.nodes.len(), w.labels);
        assert!(!w.cutoff && w.labels == 1 && r[0].mask == YES | NO);
    }
    #[test]
    fn bounded_roots() {
        struct One;
        impl Monitor for One {
            type S = ();
            fn init(&self) {}
            fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
                if c.at().block.index() == 1 {
                    Step::Yes
                } else {
                    Step::Continue(())
                }
            }
            fn at_end(&self, _: &()) -> bool {
                false
            }
        }
        let mut blocks = vec![block((1..=256).map(|i| (Case(i as u128), i)).collect())];
        blocks.extend((0..256).map(|_| block(vec![])));
        let g = graph(blocks);
        let p = product(&g, &entry(), &One, Budget { nodes: 500, labels: 1 }).unwrap();
        let mut w = Work::default();
        let rows = labels(&p, &g, &entry(), None, &[], 1, &mut w);
        assert!(
            w.cutoff && w.labels <= 1 && rows.len() == 1 && rows[0].mask == UNKNOWN,
            "rows={} labels={}",
            rows.len(),
            w.labels
        );
    }
    #[test]
    fn copy_without_intervening_kill() {
        let mut g = graph(vec![block(vec![])]);
        let x = Local::from_usize(1);
        let e = Local::from_usize(3);
        g.runtime = true;
        g.tracked.insert(e);
        g.tags.insert(e, Arc::from([0, 1, 2]));
        g.blocks[0].steps = Arc::from([cfg::Effect {
            kill: vec![e],
            assign: Some((e, Input::Scalar(x))),
            compare: None,
        }]);
        let next = KnownConsts::default().advance(&g, entry().start.at(), Normal).unwrap();
        assert_eq!(next.read(Input::Tag(e), &g).tags, g.tags.get(&e).cloned());
    }
}
