//! Which loans each lifetime contains, and which variables are live, at
//! every point: the four relations of Polonius's naive analysis that RustViz
//! reads, with the same answers.
//!
//! rustc's engine is a database that joins whole relations. It lists every
//! place at every point (for its move errors, which nobody here asks for)
//! and every pair of lifetimes at every point, so a function twice as long
//! takes four times the time and memory. Here each relation is what it is, a
//! dataflow: a table goes from point to point along the control-flow graph
//! and is a new one only where something changes it. Most points share the
//! table of the point before. And what holds at every point (rustc repeats
//! such a constraint for each: a hundred `println!` in a function make some
//! hundred of them at every one of its thousands of points) is worked out
//! once for the function; only what is added somewhere goes along the graph.
//!
//! The rules are those of polonius-engine 0.13 (`initialization.rs`,
//! `liveness.rs`, `naive.rs`); the test below compares the answers.

use polonius_engine::FactTypes;
use rustc_borrowck::consumers::{BorrowIndex, PoloniusInput, RustcFacts};
use rustc_middle::mir::Local;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;

pub(super) type Origin = <RustcFacts as FactTypes>::Origin;
pub(super) type Point = <RustcFacts as FactTypes>::Point;
/// The loans of each lifetime that has any.
pub(super) type Held = BTreeMap<Origin, BTreeSet<BorrowIndex>>;

/// A table for each point that has one.
#[derive(PartialEq, Debug)]
pub(crate) struct ByPoint<T>(Vec<Option<Rc<T>>>);
impl<T> ByPoint<T> {
  pub(super) fn get(&self, at: &Point) -> Option<&T> { self.0.get(at.index())?.as_deref() }
  #[cfg(test)]
  pub(crate) fn values(&self) -> impl Iterator<Item = &T> { self.0.iter().flatten().map(|t| &**t) }
}

pub(crate) struct LoanFlow {
  pub(super) origin_contains_loan_at: ByPoint<Held>,
  /// The loans in a lifetime that is live, sorted.
  pub(crate) loan_live_at: ByPoint<Vec<BorrowIndex>>,
  /// Sorted, as the next.
  pub(super) var_live_on_entry: ByPoint<Vec<Local>>,
  pub(super) var_drop_live_on_entry: ByPoint<Vec<Local>>,
}

/// The origins required by a later read can differ from those needed
/// only to run a destructor. Keep the distinction through the join.
pub(super) struct Uses {
    read: BTreeMap<Local, Vec<Origin>>,
    drop: BTreeMap<Local, Vec<Origin>>,
}

impl Uses {
    pub fn new(input: &PoloniusInput) -> Self {
        let group = |rows: &[(Local,Origin)]| {
            let mut map=BTreeMap::<_,Vec<_>>::new();
            for &(local,region) in rows { map.entry(local).or_default().push(region); }
            map
        };
        Self {read:group(&input.use_of_var_derefs_origin),drop:group(&input.drop_of_var_derefs_origin)}
    }
}

pub(super) struct Live<'a> {
    pub slot: usize,
    pub region: usize,
    pub for_drop: bool,
    contents: Option<&'a BTreeSet<BorrowIndex>>,
}
impl Live<'_> {
    pub fn contains(&self) -> impl Iterator<Item=usize> + '_ {
        self.contents.into_iter().flatten().map(|l| l.index())
    }
}

impl LoanFlow {
    /// Each live origin of a variable, even an origin which currently
    /// contains no loan. NLL can still constrain it. Yield read after
    /// drop so that a direct use takes priority if both are present.
    pub(super) fn live<'a>(&'a self, at: Point, vars: &'a Uses) -> impl Iterator<Item=Live<'a>> {
        let held=self.origin_contains_loan_at.get(&at);
        [(self.var_drop_live_on_entry.get(&at), &vars.drop, true),
         (self.var_live_on_entry.get(&at), &vars.read, false)].into_iter().flat_map(
             move |(locals,origins,for_drop)| {
                 locals.into_iter().flatten().flat_map(move |local|
                     origins.get(local).into_iter().flatten().map(move |r| Live {
                         slot:local.index(),region:r.index(),for_drop,
                         contents:held.and_then(|map|map.get(r)),
                     }))
             })
    }
}

/// Rows of (key, value) pairs, the values of a key together.
struct Index<T> { from: Vec<u32>, all: Vec<T> }
impl<T: Copy + Ord> Index<T> {
  fn new(n: usize, pairs: impl Iterator<Item = (usize, T)>) -> Self {
    let mut pairs: Vec<(usize, T)> = pairs.collect();
    pairs.sort_unstable();
    pairs.dedup();
    let mut from = vec![0; n + 1];
    for (k, _) in &pairs { from[k + 1] += 1; }
    for k in 0..n { from[k + 1] += from[k]; }
    Index { from, all: pairs.into_iter().map(|p| p.1).collect() }
  }
  fn of(&self, key: usize) -> &[T] { &self.all[self.from[key] as usize..self.from[key + 1] as usize] }
}

/// The points in an order that goes with the edges, and a queue of them.
struct Order { rank: Vec<u32>, at: Vec<u32> }
impl Order {
  /// Reverse postorder over `next`; points no other leads to come first.
  fn new(n: usize, next: &Index<u32>, before: &Index<u32>) -> Self {
    let (mut seen, mut post) = (vec![false; n], Vec::with_capacity(n));
    for root in (0..n).filter(|p| before.of(*p).is_empty()).chain(0..n) {
      if std::mem::replace(&mut seen[root], true) { continue; }
      let mut stack = vec![(root, 0)];
      while let Some((p, i)) = stack.last_mut() {
        match next.of(*p).get(*i) {
          Some(&to) => { *i += 1; if !std::mem::replace(&mut seen[to as usize], true) { stack.push((to as usize, 0)); } }
          None => { post.push(*p as u32); stack.pop(); }
        }
      }
    }
    post.reverse();
    let mut rank = vec![0; n];
    for (i, p) in post.iter().enumerate() { rank[*p as usize] = i as u32; }
    Order { rank, at: post }
  }
  /// `step` at every point, and again wherever a point that leads there
  /// changed (`step` says whether its own did).
  fn settle(&self, back: bool, to: &Index<u32>, mut step: impl FnMut(usize) -> bool) {
    let n = self.at.len();
    let key = |p: u32| if back { self.rank[p as usize] } else { n as u32 - self.rank[p as usize] };
    let mut waits = vec![true; n];
    let mut queue: BinaryHeap<(u32, u32)> = (0..n as u32).map(|p| (key(p), p)).collect();
    while let Some((_, p)) = queue.pop() {
      if !std::mem::take(&mut waits[p as usize]) { continue; }
      super::budget::Work::Loans.charge(1);
      if step(p as usize) { for &q in to.of(p as usize) { if !std::mem::replace(&mut waits[q as usize], true) { queue.push((key(q), q)); } } }
    }
  }
}

/// The union of what several points hand on, and one more. `None`: nothing.
fn merge<T: Copy + Ord>(parts: &[&Rc<Vec<T>>], more: &[T]) -> Option<Rc<Vec<T>>> {
  if let [first, rest @ ..] = parts {
    if more.iter().all(|x| first.binary_search(x).is_ok()) && rest.iter().all(|r| Rc::ptr_eq(r, first) || r == first) { return Some(Rc::clone(first)); }
  }
  let mut all: Vec<T> = parts.iter().flat_map(|p| p.iter().copied()).chain(more.iter().copied()).collect();
  all.sort_unstable();
  all.dedup();
  (!all.is_empty()).then(|| Rc::new(all))
}

/// `all` without what `out` is true of, shared if that is nothing.
fn without<T: Copy>(all: &Rc<Vec<T>>, out: impl Fn(&T) -> bool) -> Option<Rc<Vec<T>>> {
  if !all.iter().any(&out) { return Some(Rc::clone(all)); }
  let left: Vec<T> = all.iter().copied().filter(|x| !out(x)).collect();
  (!left.is_empty()).then(|| Rc::new(left))
}

fn same<T: PartialEq>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
  match (a, b) { (None, None) => true, (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b, _ => false }
}

pub(super) type Pair = (Origin, Origin);

/// Each constraint between two lifetimes, wherever it holds. (rustc writes one
/// that holds everywhere down again for every point: read once here.)
pub(super) fn anywhere(base: &[(Origin, Origin, Point)]) -> impl Iterator<Item = Pair> + '_ {
  base.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)).map(|run| (run[0].0, run[0].1))
}

/// In place of a point: the constraint holds at every one.
const EVERYWHERE: Point = Point::MAX;

/// The pairs that are there at every one of the `n` points, and the others.
/// (rustc writes a constraint that holds everywhere down for one point after
/// the other. One written differently counts as local: slower, not wrong.)
pub(super) fn everywhere(base: &[(Origin, Origin, Point)], n: usize) -> (BTreeSet<Pair>, Vec<(Origin, Origin, Point)>) {
  let (mut all, mut rest) = (BTreeSet::new(), vec![]);
  for run in base.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
    let whole = run[0].2 == EVERYWHERE || n > 1 && run.len() == n && run.windows(2).all(|w| w[0].2 < w[1].2);
    if whole { all.insert((run[0].0, run[0].1)); } else { rest.extend_from_slice(run); }
  }
  rest.retain(|(a, b, _)| !all.contains(&(*a, *b)));
  (all, rest)
}

/// Writes each constraint that holds everywhere down once. (A function of 200
/// lines has seven million lines of them, and some hundred constraints.)
pub(super) fn once(input: &mut PoloniusInput) {
  let (all, mut rest) = everywhere(&input.subset_base, points(input));
  rest.extend(all.into_iter().map(|(a, b)| (a, b, EVERYWHERE)));
  rest.shrink_to_fit();
  input.subset_base = rest;
}

/// How many points the function has. (Each is on an edge: an instruction has
/// one from its start to its middle.)
fn points(input: &PoloniusInput) -> usize {
  input.cfg_edge.iter().flat_map(|e| [e.0.index(), e.1.index()])
    .chain(input.subset_base.iter().map(|s| s.2).filter(|p| *p != EVERYWHERE).map(|p| p.index())).chain(input.loan_issued_at.iter().map(|l| l.2.index()))
    .chain([&input.var_used_at, &input.var_dropped_at, &input.var_defined_at].into_iter().flatten().map(|v| v.1.index()))
    .chain([&input.path_assigned_at_base, &input.path_moved_at_base].into_iter().flatten().map(|v| v.1.index()))
    .chain(input.loan_killed_at.iter().map(|k| k.1.index()))
    .max().map_or(0, |p| p + 1)
}

/// Which lifetimes have to outlive which in the whole function: closed, so
/// `a`'s row has all it reaches, through others too.
struct Outlives { of: Vec<Origin>, words: usize, rows: Vec<u64> }
impl Outlives {
  fn new(pairs: &BTreeSet<Pair>) -> Self {
    let of: Vec<Origin> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect::<BTreeSet<_>>().into_iter().collect();
    let words = of.len().div_ceil(64);
    let mut m = Outlives { words, rows: vec![0; words * of.len()], of };
    for (a, b) in pairs { let (a, b) = (m.place(*a).unwrap(), m.place(*b).unwrap()); m.add(a, b); }
    m
  }
  fn place(&self, o: Origin) -> Option<usize> { self.of.binary_search(&o).ok() }
  fn row(&self, a: usize) -> &[u64] { &self.rows[a * self.words..(a + 1) * self.words] }
  fn has(&self, a: usize, b: usize) -> bool { self.row(a)[b / 64] >> (b % 64) & 1 != 0 }
  /// `a` has to outlive `b`, and with it all that reaches `a` all that `b` reaches.
  fn add(&mut self, a: usize, b: usize) {
    if a == b || self.has(a, b) { return; }
    let mut more = self.row(b).to_vec();
    more[b / 64] |= 1 << (b % 64);
    for i in 0..self.of.len() {
      if i == a || self.has(i, a) { for (w, m) in more.iter().enumerate() { self.rows[i * self.words + w] |= m; } }
    }
  }
  /// The same lifetime, or one that has to outlive the other everywhere.
  fn reaches(&self, a: Origin, b: Origin) -> bool { a == b || self.place(a).zip(self.place(b)).is_some_and(|(a, b)| self.has(a, b)) }
  fn reached(&self, a: Origin) -> impl Iterator<Item = Origin> + '_ {
    self.place(a).into_iter().flat_map(|a| ones(self.row(a))).map(|i| self.of[i])
  }
}

/// The pairs at one point beside those of the whole function, and how they lead
/// on to each other. A way through some of them is told by where it ends: many
/// pairs have the same second lifetime.
struct Added<'a> {
  whole: &'a Outlives,
  /// The second lifetimes of the pairs, and where each is in `whole`.
  ends: Vec<(Origin, Option<usize>)>,
  /// Each first lifetime of a pair, and a bit for each of its ends.
  starts: Vec<(Origin, Option<usize>, Vec<u64>)>,
  /// Per end, all the ends of the ways on from there, itself too.
  on: Vec<Vec<u64>>,
}
impl<'a> Added<'a> {
  /// (`pairs`: sorted.)
  fn new(whole: &'a Outlives, pairs: &[Pair]) -> Self {
    let of: Vec<Origin> = pairs.iter().map(|p| p.1).collect::<BTreeSet<_>>().into_iter().collect();
    let words = of.len().div_ceil(64);
    let starts: Vec<_> = pairs.chunk_by(|x, y| x.0 == y.0).map(|run| {
      let mut to = vec![0u64; words];
      for p in run { if let Ok(i) = of.binary_search(&p.1) { to[i / 64] |= 1 << (i % 64); } }
      (run[0].0, whole.place(run[0].0), to)
    }).collect();
    let ends = of.into_iter().map(|o| (o, whole.place(o))).collect();
    let mut added = Added { whole, ends, starts, on: vec![] };
    let direct: Vec<Vec<u64>> = added.ends.iter().map(|e| added.first(e.0, e.1)).collect();
    let mut steps = 0;
    added.on = (0..direct.len()).map(|i| {
      let (mut seen, mut work) = (vec![0u64; words], vec![i]);
      seen[i / 64] |= 1 << (i % 64);
      while let Some(i) = work.pop() {
        steps += words;
        for w in 0..words {
          let new = direct[i][w] & !seen[w];
          seen[w] |= new;
          work.extend(bits(w, new));
        }
      }
      seen
    }).collect();
    super::budget::Work::Reach.charge(pairs.len() + steps);
    added
  }
  /// The ends of the pairs that this lifetime reaches by what holds in the
  /// whole function.
  fn first(&self, a: Origin, place: Option<usize>) -> Vec<u64> {
    let mut out = vec![0; self.ends.len().div_ceil(64)];
    for (o, at, to) in &self.starts {
      if a == *o || place.zip(*at).is_some_and(|(a, b)| self.whole.has(a, b)) { for (x, y) in out.iter_mut().zip(to) { *x |= y; } }
    }
    out
  }
  /// The ends of all ways from this lifetime that take some of the pairs.
  fn from(&self, a: Origin, place: Option<usize>) -> Vec<usize> {
    let mut all = self.first(a, place);
    for i in ones(&all.clone()) { for (x, y) in all.iter_mut().zip(&self.on[i]) { *x |= y; } }
    ones(&all).collect()
  }
  /// All that this lifetime has to outlive here.
  fn reached(&self, a: Origin) -> BTreeSet<Origin> {
    self.whole.reached(a).chain(self.from(a, self.whole.place(a)).into_iter().flat_map(|i| std::iter::once(self.ends[i].0).chain(self.whole.reached(self.ends[i].0)))).collect()
  }
  /// The pairs that go on to a point where these lifetimes are live, but for
  /// those that are there anyway.
  fn among(&self, alive: &[Origin]) -> Vec<Pair> {
    let mut out = vec![];
    let at: Vec<Option<usize>> = alive.iter().map(|o| self.whole.place(*o)).collect();
    for (&a, &here) in alive.iter().zip(&at) {
      let ways = self.from(a, here);
      if ways.is_empty() { continue; }
      super::budget::Work::Reach.charge(alive.len() + ways.len() * self.whole.words);
      let mut row = vec![0u64; self.whole.words];
      for p in ways.iter().filter_map(|&i| self.ends[i].1) { row[p / 64] |= 1 << (p % 64); for (x, y) in row.iter_mut().zip(self.whole.row(p)) { *x |= y; } }
      for (&b, &there) in alive.iter().zip(&at) {
        if a == b || here.zip(there).is_some_and(|(a, b)| self.whole.has(a, b)) { continue; }
        let is = match there { Some(b) => row[b / 64] >> (b % 64) & 1 != 0, None => ways.binary_search_by_key(&b, |&i| self.ends[i].0).is_ok() };
        if is { out.push((a, b)); }
      }
    }
    out
  }
}

/// The places of the ones.
fn ones(row: &[u64]) -> impl Iterator<Item = usize> + '_ { row.iter().enumerate().flat_map(|(w, row)| bits(w, *row)) }

/// The places of the ones in word `w`.
fn bits(w: usize, mut word: u64) -> impl Iterator<Item = usize> {
  std::iter::from_fn(move || { if word == 0 { return None; } let i = word.trailing_zeros(); word &= word - 1; Some(w * 64 + i as usize) })
}

pub(super) fn solve(input: &PoloniusInput) -> LoanFlow {
  with_labels(input, &[])
}

/// Follow additional origin labels through exactly the same constraints.
/// A label can't change liveness, introduce an invalidation, or enter
/// borrowck's conflict set.
pub(super) fn with_labels(input: &PoloniusInput, labels: &[(Origin, BorrowIndex, Point)]) -> LoanFlow {
  let n = points(input);
  let next = Index::new(n, input.cfg_edge.iter().map(|e| (e.0.index(), e.1.index() as u32)));
  let before = Index::new(n, input.cfg_edge.iter().map(|e| (e.1.index(), e.0.index() as u32)));
  let order = Order::new(n, &next, &before);
  let at = |facts: &[(Local, Point)]| Index::new(n, facts.iter().map(|&(v, p)| (p.index(), v)));

  // Variables that are read later.
  let (used, defined) = (at(&input.var_used_at), at(&input.var_defined_at));
  let mut live: Vec<Option<Rc<Vec<Local>>>> = vec![None; n];
  order.settle(true, &before, |p| {
    let own = defined.of(p);
    let on: Vec<_> = next.of(p).iter().filter_map(|&q| without(live[q as usize].as_ref()?, |v| own.binary_search(v).is_ok())).collect();
    let new = merge(&on.iter().collect::<Vec<_>>(), used.of(p));
    let changed = !same(&live[p], &new);
    if changed { live[p] = new; }
    changed
  });

  // Variables that are dropped later and may have a value then.
  let mut drops: Vec<Option<Rc<Vec<Local>>>> = vec![None; n];
  if !input.var_dropped_at.is_empty() {
    let has = Initialized::new(n, input, &order, &next, &before);
    let dropped = at(&input.var_dropped_at);
    let ends: Vec<Vec<Local>> = (0..n).map(|p| dropped.of(p).iter().copied().filter(|v| before.of(p).iter().any(|&q| has.on_exit(*v, q as usize))).collect()).collect();
    order.settle(true, &before, |p| {
      let own = defined.of(p);
      let on: Vec<_> = next.of(p).iter().filter_map(|&q| without(drops[q as usize].as_ref()?, |v| own.binary_search(v).is_ok() || !has.on_exit(*v, p))).collect();
      let new = merge(&on.iter().collect::<Vec<_>>(), &ends[p]);
      let changed = !same(&drops[p], &new);
      if changed { drops[p] = new; }
      changed
    });
  }

  // The lifetimes in the types of those, and the caller's.
  let locals = live.iter().chain(&drops).flatten().flat_map(|v| v.last()).map(|v| v.index() + 1).max().unwrap_or(0);
  let types = |pairs: &[(Local, Origin)]| Index::new(locals, pairs.iter().filter(|p| p.0.index() < locals).map(|&(v, o)| (v.index(), o)));
  let (by_use, by_drop) = (types(&input.use_of_var_derefs_origin), types(&input.drop_of_var_derefs_origin));
  let mut alive: Vec<Rc<Vec<Origin>>> = Vec::with_capacity(n);
  let none = Rc::new(Vec::new());
  for p in 0..n {
    if p > 0 && same(&live[p], &live[p - 1]) && same(&drops[p], &drops[p - 1]) && in_graph(p, &next, &before) == in_graph(p - 1, &next, &before) { alive.push(Rc::clone(&alive[p - 1])); continue; }
    let mut all: Vec<Origin> = live[p].iter().flat_map(|v| v.iter()).flat_map(|v| by_use.of(v.index())).copied()
      .chain(drops[p].iter().flat_map(|v| v.iter()).flat_map(|v| by_drop.of(v.index())).copied()).collect();
    if in_graph(p, &next, &before) { all.extend(input.universal_region.iter().copied()); }
    all.sort_unstable();
    all.dedup();
    alive.push(if all.is_empty() { Rc::clone(&none) } else { Rc::new(all) });
  }
  let is_alive = |p: usize, o: &Origin| alive[p].binary_search(o).is_ok();

  // Which lifetime has to outlive which: said for the whole function, at the
  // point, or before it and both are live since. Kept of the last: pairs
  // that, with the first, lead to all the others.
  let (always, sometimes) = everywhere(&input.subset_base, n);
  let whole = Outlives::new(&always);
  let said = Index::new(n, sometimes.iter().filter(|s| !whole.reaches(s.0, s.1)).map(|&(a, b, p)| (p.index(), (a, b))));
  let mut kept: Vec<Option<Rc<Vec<Pair>>>> = vec![None; n];
  let here = |kept: &Option<Rc<Vec<Pair>>>, p: usize| {
    let mut all: Vec<Pair> = kept.iter().flat_map(|k| k.iter().copied()).chain(said.of(p).iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    all
  };
  order.settle(false, &next, |p| {
    let on: Vec<Rc<Vec<Pair>>> = before.of(p).iter().filter_map(|&q| {
      let q = q as usize;
      if said.of(q).is_empty() && kept[q].as_ref()?.iter().all(|(a, b)| is_alive(p, a) && is_alive(p, b)) { return kept[q].clone(); }
      let on = Added::new(&whole, &here(&kept[q], q)).among(&alive[p]);
      (!on.is_empty()).then(|| Rc::new(on))
    }).collect();
    let new = merge(&on.iter().collect::<Vec<_>>(), &[]);
    let changed = !same(&kept[p], &new);
    if changed { kept[p] = new; }
    changed
  });

  // The loans go where the lifetimes that contain them go.
  let issued = Index::new(n, input.loan_issued_at.iter().chain(labels).map(|&(o, l, p)| (p.index(), (o, l))));
  let killed = Index::new(n, input.loan_killed_at.iter().map(|&(l, p)| (p.index(), l)));
  let mut held: Vec<Option<Rc<Held>>> = vec![None; n];
  order.settle(false, &next, |p| {
    let quiet = said.of(p).is_empty() && issued.of(p).is_empty();
    let on: Vec<(&Rc<Held>, usize)> = before.of(p).iter().filter_map(|&q| Some((held[q as usize].as_ref()?, q as usize))).collect();
    let shared = match on[..] {
      [(from, q)] if quiet && said.of(q).is_empty() && issued.of(q).is_empty() && killed.of(q).is_empty()
        && Rc::ptr_eq(&alive[p], &alive[q]) && same(&kept[p], &kept[q]) => Some(Rc::clone(from)),
      _ => None,
    };
    let new = shared.or_else(|| {
      let mut own = Held::new();
      for (from, q) in &on {
        let gone = killed.of(*q);
        for (o, ls) in from.iter().filter(|(o, _)| is_alive(p, o)) {
          let mut left = ls.iter().filter(|l| gone.binary_search(l).is_err()).peekable();
          if left.peek().is_some() { own.entry(*o).or_default().extend(left); }
        }
      }
      for (o, l) in issued.of(p) { own.entry(*o).or_default().insert(*l); }
      let mut all = own.clone();
      if !own.is_empty() {
        let added = Added::new(&whole, &here(&kept[p], p));
        for (o, ls) in &own { for b in added.reached(*o) { if b != *o { all.entry(b).or_default().extend(ls.iter().copied()); } } }
      }
      match on.first() { Some((from, _)) if ***from == all => Some(Rc::clone(from)), _ => (!all.is_empty()).then(|| Rc::new(all)) }
    });
    let changed = !same(&held[p], &new);
    if changed { held[p] = new; }
    changed
  });
  let mut loans: Vec<Option<Rc<Vec<BorrowIndex>>>> = Vec::with_capacity(n);
  for p in 0..n {
    if p > 0 && held[p].is_some() && same(&held[p], &held[p - 1]) && Rc::ptr_eq(&alive[p], &alive[p - 1]) { loans.push(loans[p - 1].clone()); continue; }
    let all: BTreeSet<BorrowIndex> = held[p].iter().flat_map(|h| h.iter()).filter(|(o, _)| is_alive(p, o)).flat_map(|(_, ls)| ls.iter().copied()).collect();
    loans.push((!all.is_empty()).then(|| Rc::new(all.into_iter().collect())));
  }
  LoanFlow { origin_contains_loan_at: ByPoint(held), loan_live_at: ByPoint(loans), var_live_on_entry: ByPoint(live), var_drop_live_on_entry: ByPoint(drops) }
}

/// (The caller's lifetimes are live at every point an edge touches.)
fn in_graph(p: usize, next: &Index<u32>, before: &Index<u32>) -> bool { !next.of(p).is_empty() || !before.of(p).is_empty() }

/// Whether some part of a variable may have a value when a point is left.
/// Asked only of the variables that are dropped.
struct Initialized { place: BTreeMap<Local, usize>, words: usize, bits: Vec<u64> }
impl Initialized {
  fn new(n: usize, input: &PoloniusInput, order: &Order, next: &Index<u32>, before: &Index<u32>) -> Self {
    let dropped: BTreeSet<Local> = input.var_dropped_at.iter().map(|d| d.0).collect();
    let paths = input.child_path.iter().flat_map(|c| [c.0, c.1]).chain(input.path_is_var.iter().map(|v| v.0)).map(|p| p.index() + 1).max().unwrap_or(0);
    let children = Index::new(paths, input.child_path.iter().map(|&(child, parent)| (parent.index(), child)));
    // Each move path in a dropped variable, and its variable.
    let mut of = vec![None; paths];
    let mut asked = 0;
    let mut whose: Vec<(usize, Local)> = vec![];
    for &(root, v) in input.path_is_var.iter().filter(|v| dropped.contains(&v.1)) {
      let mut work = vec![root];
      while let Some(p) = work.pop() {
        if of[p.index()].is_none() { of[p.index()] = Some(asked); asked += 1; }
        whose.push((of[p.index()].unwrap(), v));
        work.extend(children.of(p.index()));
      }
    }
    let words = asked.div_ceil(64);
    let all = |facts: &[(_, Point)]| -> BTreeMap<usize, Vec<u64>> {
      let mut out: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
      for &(path, at) in facts {
        let path: rustc_mir_dataflow::move_paths::MovePathIndex = path;
        let mut work = vec![path];
        while let Some(p) = work.pop() {
          if p.index() >= paths { continue; }
          if let Some(i) = of[p.index()] { out.entry(at.index()).or_insert_with(|| vec![0; words])[i / 64] |= 1 << (i % 64); }
          work.extend(children.of(p.index()));
        }
      }
      out
    };
    let (assigned, moved) = (all(&input.path_assigned_at_base), all(&input.path_moved_at_base));
    let mut paths_at = vec![0u64; n * words];
    order.settle(false, next, |p| {
      let mut now = vec![0u64; words];
      for &q in before.of(p) { for w in 0..words { now[w] |= paths_at[q as usize * words + w]; } }
      if let Some(m) = moved.get(&p) { for w in 0..words { now[w] &= !m[w]; } }
      if let Some(a) = assigned.get(&p) { for w in 0..words { now[w] |= a[w]; } }
      let old = &mut paths_at[p * words..(p + 1) * words];
      let changed = *old != now[..];
      old.copy_from_slice(&now);
      changed
    });
    // From parts to variables.
    let place: BTreeMap<Local, usize> = dropped.into_iter().enumerate().map(|(i, v)| (v, i)).collect();
    let vars = place.len().div_ceil(64);
    let mut bits = vec![0u64; n * vars];
    let whose: Vec<(usize, usize)> = whose.into_iter().map(|(p, v)| (p, place[&v])).collect();
    for p in 0..n {
      for &(path, v) in &whose { if paths_at[p * words + path / 64] >> (path % 64) & 1 != 0 { bits[p * vars + v / 64] |= 1 << (v % 64); } }
    }
    Initialized { place, words: vars, bits }
  }
  fn on_exit(&self, v: Local, p: usize) -> bool {
    self.place.get(&v).is_some_and(|&i| self.bits[p * self.words + i / 64] >> (i % 64) & 1 != 0)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use polonius_engine::{Algorithm, Output};

  /// The input as rustc wrote it, for its own engine.
  pub(crate) fn in_full(input: &PoloniusInput) -> PoloniusInput {
    let n = points(input);
    let mut full = input.clone();
    full.subset_base = input.subset_base.iter().flat_map(|&(a, b, at)| {
      let (first, end) = if at == EVERYWHERE { (0, n) } else { (at.index(), at.index() + 1) };
      (first..end).map(move |p| (a, b, Point::from_usize(p)))
    }).collect();
    full
  }

  /// The same answers as the engine's.
  pub(crate) fn compare(input: &PoloniusInput) {
    let (theirs, ours) = (Output::compute(input, Algorithm::Naive, true), solve(input));
    let points = input.cfg_edge.iter().flat_map(|e| [e.0, e.1]).map(|p| p.index()).max().unwrap_or(0) + 3;
    for p in (0..points).map(Point::from_usize) {
      let sorted = |v: Option<&Vec<Local>>| v.map(|v| { let mut v = v.clone(); v.sort(); v });
      assert_eq!(theirs.origin_contains_loan_at.get(&p), ours.origin_contains_loan_at.get(&p), "loans at {p:?} of {input:?}");
      assert_eq!(theirs.loan_live_at.get(&p).map(|v| { let mut v = v.clone(); v.sort(); v }).as_ref(), ours.loan_live_at.get(&p), "live loans at {p:?} of {input:?}");
      assert_eq!(sorted(theirs.var_live_on_entry.get(&p)).as_ref(), ours.var_live_on_entry.get(&p), "live at {p:?} of {input:?}");
      assert_eq!(sorted(theirs.var_drop_live_on_entry.get(&p)).as_ref(), ours.var_drop_live_on_entry.get(&p), "live for a drop at {p:?} of {input:?}");
    }
  }

  /// Small random functions: any edges, loops and dead code too.
  #[test]
  fn same_answers_as_polonius() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut below = |n: usize| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 11) as usize % n };
    for round in 0..4000 {
      let (points, origins, loans, vars, paths) = (2 + below(9), 1 + below(6), 1 + below(4), 1 + below(4), 1 + below(6));
      let mut input = PoloniusInput::default();
      for p in 1..points { if below(8) != 0 { input.cfg_edge.push((Point::from_usize(p - 1), Point::from_usize(p))); } }
      for _ in 0..below(4) { input.cfg_edge.push((Point::from_usize(below(points)), Point::from_usize(below(points)))); }
      if input.cfg_edge.is_empty() { input.cfg_edge.push((Point::from_usize(0), Point::from_usize(1))); }
      macro_rules! some { ($most:expr, $to:ident, $make:expr) => { for _ in 0..below($most) { let x = $make; input.$to.push(x); } } }
      if below(2) == 0 { for _ in 0..1 + below(4) { let (a, b) = (Origin::from_usize(below(origins)), Origin::from_usize(below(origins))); let n = below(4); input.subset_base.extend((0..points - n % 2).map(|p| (a, b, Point::from_usize(p)))); } }
      some!(12, subset_base, (Origin::from_usize(below(origins)), Origin::from_usize(below(origins)), Point::from_usize(below(points))));
      some!(5, loan_issued_at, (Origin::from_usize(below(origins)), BorrowIndex::from_usize(below(loans)), Point::from_usize(below(points))));
      some!(3, loan_killed_at, (BorrowIndex::from_usize(below(loans)), Point::from_usize(below(points))));
      some!(6, var_used_at, (Local::from_usize(below(vars)), Point::from_usize(below(points))));
      some!(4, var_defined_at, (Local::from_usize(below(vars)), Point::from_usize(below(points))));
      some!(4, var_dropped_at, (Local::from_usize(below(vars)), Point::from_usize(below(points))));
      some!(7, use_of_var_derefs_origin, (Local::from_usize(below(vars)), Origin::from_usize(below(origins))));
      some!(5, drop_of_var_derefs_origin, (Local::from_usize(below(vars)), Origin::from_usize(below(origins))));
      if below(3) == 0 { input.universal_region.push(Origin::from_usize(below(origins))); }
      let path = rustc_mir_dataflow::move_paths::MovePathIndex::from_usize;
      // (Each part after its whole, so there is no ring.)
      for p in 0..paths { if p < vars && p < 3 { input.path_is_var.push((path(p), Local::from_usize(p))); } else if p > 0 { input.child_path.push((path(p), path(below(p)))); } }
      some!(6, path_assigned_at_base, (path(below(paths)), Point::from_usize(below(points))));
      some!(5, path_moved_at_base, (path(below(paths)), Point::from_usize(below(points))));
      compare(&input);
      // Written down once, all is the same. (Here every point is on an edge,
      // as rustc's are.)
      input.cfg_edge.push((Point::from_usize(points - 1), Point::from_usize(below(points))));
      let mut short = input.clone();
      once(&mut short);
      if round % 2 == 0 { assert!(short.subset_base.len() <= input.subset_base.len()); }
      let (ours, again) = (solve(&input), solve(&short));
      assert!(ours.origin_contains_loan_at == again.origin_contains_loan_at && ours.loan_live_at == again.loan_live_at, "{input:?}");
      compare(&in_full(&short));
    }
  }
}
