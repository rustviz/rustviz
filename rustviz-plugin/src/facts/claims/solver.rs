//! Reachability in the finite product. Before the observation we may skip
//! any matching visit and select a later one. Only selected visits produce
//! answers. A second pass labels the mixed parts of the solved product.
use super::*;
use cfg::{Graph, Input};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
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

/// Typed MIR locals are the keys. A pending link to a discriminant is
/// invalidated by writes to either side. No facts flow through aliases.
#[derive(Clone, Debug, Default, Hash, Eq, PartialEq)]
struct KnownConsts {
    values: BTreeMap<Local, u128>,
    origins: BTreeMap<Local, Local>,
}
impl KnownConsts {
    fn read(&self, v: Input) -> Option<u128> {
        match v {
            Input::Scalar(l) | Input::Tag(l) => self.values.get(&l).copied(),
            Input::Literal(i) => Some(i),
        }
    }
    fn advance(&self, g: &Graph, l: Location, v: BranchValue) -> Option<Self> {
        if !g.runtime {
            return Some(Self::default());
        }
        let b = g.block(l);
        let e = &b.steps[l.statement_index];
        let mut next = self.clone();
        if l.statement_index + 1 == b.steps.len() {
            if let Some(op) = b.switch {
                if let Some(i) = self.read(op) {
                    let expected = if b.cases.contains(&i) { Case(i) } else { Otherwise };
                    if v != expected {
                        return None;
                    }
                }
                let learned = match (op, v) {
                    (Input::Scalar(k), Otherwise)
                        if g.booleans.contains(&k) && b.cases.len() == 1 && b.cases[0] <= 1 =>
                    {
                        Case(1 - b.cases[0])
                    }
                    _ => v,
                };
                if let (Input::Scalar(k), Case(i)) = (op, learned) {
                    if g.tracked.contains(&k) {
                        next.values.insert(k, i);
                        if let Some(&src) = self.origins.get(&k) {
                            next.values.insert(src, i);
                        }
                    }
                }
            }
        }
        for k in &e.kill {
            next.values.remove(k);
            next.origins.retain(|d, s| d != k && s != k);
        }
        if let Some((dst, src)) = e.assign {
            if g.tracked.contains(&dst) {
                if let Some(n) = self.read(src) {
                    next.values.insert(dst, n);
                } else if let Input::Tag(k) | Input::Scalar(k) = src {
                    if g.tracked.contains(&k) && !e.kill.contains(&k) {
                        next.origins.insert(dst, k);
                    }
                }
            }
        }
        Some(next)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Obs {
    pub start: Cut,
    pub incoming: Option<Location>,
    pub stops: Vec<Cut>,
}
impl Obs {
    pub(super) fn valid(&self, g: &Graph) -> bool {
        let at = self.start.at();
        g.valid(at)
            && self.stops.iter().all(|c| g.valid(c.at()))
            && self.incoming.is_none_or(|p| g.valid(p) && g.edges(p).any(|(_, to)| to == at))
    }
    fn matches(&self, l: Location, via: Option<(Location, BranchValue)>) -> bool {
        l == self.start.at() && self.incoming.is_none_or(|p| via.is_some_and(|(x, _)| p == x))
    }
}
pub(super) fn observations(w: &MarkWitness) -> Vec<Obs> {
    match w {
        MarkWitness::Point(c) => vec![Obs { start: *c, incoming: None, stops: vec![] }],
        MarkWitness::Edge(p, l) => vec![Obs { start: Cut::Before(*l), incoming: Some(*p), stops: vec![] }],
        MarkWitness::Span { from, to } if !to.is_empty() => {
            from.iter().map(|c| Obs { start: *c, incoming: None, stops: to.clone() }).collect()
        }
        MarkWitness::Span { .. } => vec![],
        MarkWitness::Union(ws) => ws.iter().flat_map(observations).collect(),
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
}

fn product<M: Monitor>(g: &Graph, obs: &Obs, m: &M, budget: Budget) -> Option<Product<M::S>> {
    let start = Key {
        at: rustc_middle::mir::START_BLOCK.start_location(),
        via: None,
        ph: Phase::Before,
        state: State::Live(m.init()),
        known: KnownConsts::default(),
    };
    let mut ids = HashMap::from([(start.clone(), 0)]);
    let mut keys = vec![start];
    let mut nodes = vec![];
    while nodes.len() < keys.len() {
        if keys.len() > budget.nodes {
            return None;
        }
        let k = keys[nodes.len()].clone();
        let at = k.at;
        let mut n = Node::default();
        if k.ph != Phase::Before {
            if let State::Live(s) = &k.state {
                n.fallback = verdict(m.at_end(s))
            }
        }
        let can_select = k.ph == Phase::Before && obs.matches(at, k.via);
        for select in [false, true].into_iter().filter(|s| !*s || can_select) {
            if can_select && !select && g.inner(at.block).is_none() {
                continue; // the cut cannot recur
            }
            let active = select || k.ph != Phase::Before;
            let span = !obs.stops.is_empty();
            let ph = if select {
                if span && matches!(obs.start, Cut::AfterNormal(_)) {
                    Phase::Before
                } else {
                    Phase::Inside
                }
            } else if k.ph == Phase::Inside && obs.stops.contains(&Cut::Before(at)) {
                Phase::After
            } else {
                k.ph
            };
            let next_ph = if active
                && (!span
                    || ph == Phase::After
                    || obs.stops.contains(&Cut::AfterNormal(at))
                    || obs.stops.contains(&Cut::At(at)))
            {
                Phase::After
            } else if active {
                Phase::Inside
            } else {
                Phase::Before
            };
            let state = match &k.state {
                State::Done(b) => State::Done(*b),
                State::Live(s) => match m.step(at, k.via, ph, s) {
                    Step::Yes => State::Done(YES),
                    Step::No => State::Done(NO),
                    Step::Continue(s) => State::Live(s),
                },
            };
            let needs_return = select && matches!(obs.start, Cut::AfterNormal(_));
            if let State::Done(b) = state {
                if active && !needs_return {
                    n.end |= b;
                    continue;
                }
            }
            let mut terminal = true;
            for (value, to) in g.edges(at) {
                terminal = false;
                if needs_return && matches!(value, Unwind | Imaginary) {
                    continue;
                }
                let Some(known) = k.known.advance(g, at, value) else { continue };
                let next = Key { at: to, via: Some((at, value)), ph: next_ph, state: state.clone(), known };
                let id = *ids.entry(next.clone()).or_insert_with(|| {
                    keys.push(next);
                    keys.len() - 1
                });
                n.edges.push(ArcStep { to: id, value, select });
            }
            if active && terminal && !needs_return {
                n.end |= match state {
                    State::Done(b) => b,
                    State::Live(s) => verdict(m.at_end(&s)),
                };
            }
        }
        nodes.push(n)
    }
    // A cycle before selection is not an observation. Once selected an
    // infinite undecided suffix witnesses at_end. Seed one per DFS backedge.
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
            1 if keys[i].ph != Phase::Before => {
                if let State::Live(s) = &keys[e.to].state {
                    nodes[i].cycle |= verdict(m.at_end(s))
                }
            }
            _ => {}
        }
    }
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
    Some(Product { keys, nodes, postorder })
}

impl<S> Product<S> {
    // In an acyclic body, ignore a decision whose feasible alternatives
    // all converge at the very same product node before the next split.
    // This avoids expanding 2^k irrelevant diamonds ahead of a real test.
    // Keep the full graph for refinement and event replay.
    fn collapse(&mut self) {
        let mut representative: Vec<_> = (0..self.nodes.len()).collect();
        for &i in &self.postorder {
            if self.nodes[i].end != 0 {
                continue;
            }
            let mut next =
                self.nodes[i].edges.iter().filter(|e| self.nodes[e.to].mask != 0).map(|e| representative[e.to]);
            if let Some(first) = next.next() {
                if next.all(|other| other == first) {
                    representative[i] = first;
                }
            }
        }
        for (i, &id) in representative.iter().enumerate() {
            if i != id {
                self.nodes[i].edges = vec![ArcStep { to: id, value: Normal, select: false }];
            }
        }
    }
}

/// Labels never participate in product-state equality. Keep only the
/// innermost enclosing loop. Leave its guards behind on outer re-entry.
#[derive(Clone, Debug, Default, Hash, Eq, PartialEq)]
struct History {
    guards: Vec<Guard>,
    back: bool,
    ahead: u8,
    events: BTreeSet<u32>,
}
impl History {
    fn edge(&mut self, g: &Graph, lp: Option<LoopId>, at: Location, to: Location, v: BranchValue, before: bool) {
        if at.block == to.block && at.statement_index < to.statement_index {
            return;
        }
        let b = g.block(at);
        let inner = g.inner(at.block);
        if let Some(l) = lp {
            let members = &g.loops[&l];
            if before && !members.contains(&at.block) && members.contains(&to.block) {
                self.back = false;
                self.events.clear();
                self.guards.retain(|x| matches!(x, Guard::Edge { epoch: Epoch::Outside, .. }));
            }
            // Reaching an inner loop again via an outer backedge starts an
            // unrelated invocation, even if its header number is the same.
            if !before && !members.contains(&at.block) {
                self.ahead = 2;
            }
            if members.contains(&at.block) && to.block == l.0 {
                if before {
                    self.back = true;
                    self.events.clear();
                    self.guards.retain_mut(|guard| match guard {
                        Guard::Edge { epoch: Epoch::Outside, .. } => true,
                        Guard::Edge { epoch, .. } if *epoch == Epoch::In(l, Visit::Current) => {
                            *epoch = Epoch::In(l, Visit::Prev);
                            true
                        }
                        _ => false,
                    });
                    self.guards.push(Guard::LatchAgain { lp: l, visit: Visit::Prev });
                } else {
                    if self.ahead < 2 {
                        self.guards.push(Guard::LatchAgain {
                            lp: l,
                            visit: if self.ahead == 0 { Visit::Current } else { Visit::Next },
                        })
                    }
                    self.ahead = (self.ahead + 1).min(2);
                }
                return;
            }
        }
        if b.exits.len() < 2 {
            return;
        }
        let epoch = match inner {
            None => Epoch::Outside,
            Some(l) if Some(l) == lp && self.ahead < 2 => {
                let visit = if self.ahead == 0 { Visit::Current } else { Visit::Next };
                if b.exits.iter().any(|(_, t)| *t == l.0) && !g.loops[&l].contains(&to.block) {
                    self.guards.push(Guard::LatchExit { lp: l, visit, at, value: v });
                    return;
                }
                Epoch::In(l, visit)
            }
            _ => return,
        };
        self.guards.push(Guard::Edge { at, value: v, epoch })
    }
}
pub(super) struct Row {
    pub guards: Vec<Guard>,
    pub mask: u8,
    pub events: BTreeSet<u32>,
}
/// A full replay (used by refine and event rebase) retains decisions even
/// beyond a uniform answer. A query needs only its mixed subtrees.
fn labels<S>(p: &Product<S>, g: &Graph, obs: &Obs, events: Option<&[Obs]>, limit: usize) -> Option<Vec<Row>> {
    let mut rows = vec![];
    let lp = g.inner(obs.start.at().block);
    let mut stack = vec![(0, History::default(), false)];
    let mut seen = HashSet::new();
    let mut active = HashSet::new();
    while let Some((i, mut h, leave)) = stack.pop() {
        let n = &p.nodes[i];
        let k = &p.keys[i];
        if leave {
            active.remove(&(i, h));
            continue;
        }
        if n.mask == 0 {
            continue;
        }
        if !seen.insert((i, h.clone())) {
            if k.ph != Phase::Before && active.contains(&(i, h.clone())) {
                // An infinite walk in the labeled product: the cycle can repeat
                // without changing any label. at_end is invariant around it.
                rows.push(Row { guards: h.guards, events: h.events, mask: n.fallback });
            }
            continue;
        }
        if seen.len() > limit {
            return None;
        }
        active.insert((i, h.clone()));
        stack.push((i, h.clone(), true));
        if let Some(events) = events {
            for (j, event) in events.iter().enumerate() {
                if h.ahead == 0 && event.matches(k.at, k.via) && !matches!(event.start, Cut::AfterNormal(_)) {
                    h.events.insert(j as u32);
                }
            }
        }
        let complete = events.is_none() && (i == 0 || k.ph != Phase::Before) && n.mask.count_ones() == 1;
        if n.end != 0 || complete {
            let mut gs = h.guards.clone();
            if k.ph == Phase::Before && !complete {
                if let Some(l) = lp {
                    gs.insert(0, if h.back { Guard::EnteredBackedge(l) } else { Guard::EnteredInitial(l) })
                }
            }
            rows.push(Row { guards: gs, events: h.events.clone(), mask: if complete { n.mask } else { n.end } });
            if complete {
                continue;
            }
        }
        for e in n.edges.iter().rev() {
            if p.nodes[e.to].mask == 0 {
                continue;
            }
            let mut next = h.clone();
            if e.select {
                if let Some(l) = lp {
                    next.guards.insert(0, if h.back { Guard::EnteredBackedge(l) } else { Guard::EnteredInitial(l) })
                }
            }
            if let Some(events) = events {
                for (j, event) in events.iter().enumerate() {
                    if h.ahead == 0 && event.start == Cut::AfterNormal(k.at) && !matches!(e.value, Imaginary | Unwind) {
                        next.events.insert(j as u32);
                    }
                }
            }
            if events.is_some() || n.edges.len() > 1 || !g.loops.is_empty() {
                next.edge(g, lp, k.at, p.keys[e.to].at, e.value, k.ph == Phase::Before && !e.select);
            }
            stack.push((e.to, next, false))
        }
    }
    Some(rows)
}

struct Trace;
impl Monitor for Trace {
    type S = ();
    fn init(&self) {}
    fn step(&self, _: Location, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
        Step::Continue(())
    }
    fn at_end(&self, _: &()) -> bool {
        true
    }
}
pub(super) fn replay(cfg: &Cfg, o: &Obs, events: &[Obs]) -> Option<Vec<Row>> {
    let b = Budget::default();
    if !o.valid(&cfg.0) || !cfg.0.reducible() {
        return None;
    }
    labels(&product(&cfg.0, o, &Trace, b)?, &cfg.0, o, Some(events), b.labels)
}
/// A missing graph or unresolved mark is unknown. A valid unreachable
/// observation has empty support. A cutoff cannot become a universal.
pub fn solve<M: Monitor>(facts: &BodyFacts, dom: &Domain, m: &M, budget: Budget) -> Support {
    let Some(cfg) = facts.cfgs[dom.view as usize].as_ref() else { return Support::unresolved() };
    if dom.body != BodyId::new(facts.def_id, facts.func.clone()) {
        return Support::unresolved();
    }
    let obs = observations(&dom.witness);
    if obs.is_empty() {
        return Support::unresolved();
    }
    let mut out = Support::new(cfg, dom);
    for (i, o) in obs.iter().enumerate() {
        let id = i as u32;
        if !o.valid(&cfg.0) {
            out.push(id, vec![], UNKNOWN);
            continue;
        }
        let Some(mut p) = product(&cfg.0, o, m, budget) else {
            out.cutoffs += 1;
            out.push(id, vec![], UNKNOWN);
            continue;
        };
        if p.nodes[0].mask == YES | NO && cfg.0.loops.is_empty() {
            p.collapse();
        }
        match p.nodes[0].mask {
            0 => {}
            YES | NO => out.push(id, vec![], p.nodes[0].mask),
            mixed if !cfg.0.reducible() => out.push(id, vec![], mixed),
            _ => {
                if let Some(rows) = labels(&p, &cfg.0, o, None, budget.labels) {
                    out.partition(id, &rows)
                } else {
                    out.cutoffs += 1;
                    out.push(id, vec![], UNKNOWN)
                }
            }
        }
    }
    out
}

// Enumeration shares only the CFG feasibility policy, never product
// states, verdicts or guard construction.
#[cfg(test)]
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Feasibility(KnownConsts);
#[cfg(test)]
impl Feasibility {
    pub fn block(&self, g: &Graph, bb: BasicBlock, v: BranchValue) -> Option<Self> {
        let mut next = self.0.clone();
        let steps = g.blocks[bb.index()].steps.len();
        for i in 0..steps {
            next =
                next.advance(g, Location { block: bb, statement_index: i }, if i + 1 == steps { v } else { Normal })?;
        }
        Some(Self(next))
    }
}
