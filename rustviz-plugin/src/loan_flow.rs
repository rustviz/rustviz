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
//! table of the point before.
//!
//! The rules are those of polonius-engine 0.13 (`initialization.rs`,
//! `liveness.rs`, `naive.rs`); the test below compares the answers.

use polonius_engine::FactTypes;
use rustc_borrowck::consumers::{BorrowIndex, PoloniusInput, RustcFacts};
use rustc_middle::mir::Local;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;

pub(crate) type Origin = <RustcFacts as FactTypes>::Origin;
pub(crate) type Point = <RustcFacts as FactTypes>::Point;
/// The loans of each lifetime that has any.
pub(crate) type Held = BTreeMap<Origin, BTreeSet<BorrowIndex>>;

/// A table for each point that has one.
#[derive(PartialEq, Debug)]
pub(crate) struct ByPoint<T>(Vec<Option<Rc<T>>>);
impl<T> ByPoint<T> {
  pub(crate) fn get(&self, at: &Point) -> Option<&T> { self.0.get(at.index())?.as_deref() }
  #[cfg(test)]
  pub(crate) fn values(&self) -> impl Iterator<Item = &T> { self.0.iter().flatten().map(|t| &**t) }
  /// In the order of the points.
  pub(crate) fn iter(&self) -> impl Iterator<Item = (Point, &Rc<T>)> {
    self.0.iter().enumerate().filter_map(|(p, t)| Some((Point::from_usize(p), t.as_ref()?)))
  }
}

pub(crate) struct LoanFlow {
  pub(crate) origin_contains_loan_at: ByPoint<Held>,
  /// The loans in a lifetime that is live, sorted.
  pub(crate) loan_live_at: ByPoint<Vec<BorrowIndex>>,
  /// Sorted, as the next.
  pub(crate) var_live_on_entry: ByPoint<Vec<Local>>,
  pub(crate) var_drop_live_on_entry: ByPoint<Vec<Local>>,
}
impl LoanFlow {
  pub(crate) fn loans_in_scope_at(&self, at: Point) -> &[BorrowIndex] { self.loan_live_at.get(&at).map_or(&[], |l| l) }
  /// Polonius's error: a use that conflicts with a loan while it is live.
  pub(crate) fn refuses(&self, input: &PoloniusInput, at: Point, loan: BorrowIndex) -> bool {
    self.loans_in_scope_at(at).contains(&loan) && input.loan_invalidated_at.contains(&(at, loan))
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

/// Which lifetimes have to outlive which, at one point: closed, so `a`'s row
/// lists all it reaches, through others too.
#[derive(Default, PartialEq)]
struct Outlives { of: Vec<Origin>, words: usize, rows: Vec<u64> }
impl Outlives {
  fn place(&self, o: Origin) -> Option<usize> { self.of.binary_search(&o).ok() }
  fn has(&self, a: usize, b: usize) -> bool { self.rows[a * self.words + b / 64] >> (b % 64) & 1 != 0 }
  fn reached(&self, a: usize) -> impl Iterator<Item = Origin> + '_ {
    self.rows[a * self.words..(a + 1) * self.words].iter().enumerate().flat_map(|(w, bits)| {
      let mut bits = *bits;
      std::iter::from_fn(move || { if bits == 0 { return None; } let i = bits.trailing_zeros(); bits &= bits - 1; Some(w * 64 + i as usize) })
    }).map(|i| self.of[i])
  }
  /// The same among these lifetimes alone. (It stays closed.)
  fn only(&self, of: Vec<Origin>) -> Self {
    let words = of.len().div_ceil(64);
    let mut out = Outlives { words, rows: vec![0; words * of.len()], of };
    let old: Vec<Option<usize>> = out.of.iter().map(|o| self.place(*o)).collect();
    for (a, i) in old.iter().enumerate() {
      let Some(i) = *i else { continue };
      for (b, j) in old.iter().enumerate() { if j.is_some_and(|j| self.has(i, j)) { out.rows[a * words + b / 64] |= 1 << (b % 64); } }
    }
    out
  }
  /// `a` has to outlive `b`, and with it all that reaches `a` all that `b` reaches.
  fn add(&mut self, a: usize, b: usize) {
    if a == b || self.has(a, b) { return; }
    let mut more = self.rows[b * self.words..(b + 1) * self.words].to_vec();
    more[b / 64] |= 1 << (b % 64);
    for i in 0..self.of.len() {
      if i == a || self.has(i, a) { for (w, m) in more.iter().enumerate() { self.rows[i * self.words + w] |= m; } }
    }
  }
}

pub(crate) fn solve(input: &PoloniusInput) -> LoanFlow {
  let n = input.cfg_edge.iter().flat_map(|e| [e.0.index(), e.1.index()])
    .chain(input.subset_base.iter().map(|s| s.2.index())).chain(input.loan_issued_at.iter().map(|l| l.2.index()))
    .chain([&input.var_used_at, &input.var_dropped_at, &input.var_defined_at].into_iter().flatten().map(|v| v.1.index()))
    .chain([&input.path_assigned_at_base, &input.path_moved_at_base].into_iter().flatten().map(|v| v.1.index()))
    .chain(input.loan_killed_at.iter().map(|k| k.1.index()))
    .max().map_or(0, |p| p + 1);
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

  // Which lifetime has to outlive which: said at the point, or before it and
  // both are live since.
  let said = Index::new(n, input.subset_base.iter().filter(|s| s.0 != s.1).map(|&(a, b, p)| (p.index(), (a, b))));
  let mut outlives: Vec<Option<Rc<Outlives>>> = vec![None; n];
  order.settle(false, &next, |p| {
    let on: Vec<Rc<Outlives>> = before.of(p).iter().filter_map(|&q| {
      let from = outlives[q as usize].as_ref()?;
      if from.of.iter().all(|o| is_alive(p, o)) { return Some(Rc::clone(from)); }
      let left: Vec<Origin> = from.of.iter().copied().filter(|o| is_alive(p, o)).collect();
      (left.len() > 1).then(|| Rc::new(from.only(left)))
    }).collect();
    let here = said.of(p);
    let has_all = |m: &Outlives| here.iter().all(|(a, b)| m.place(*a).zip(m.place(*b)).is_some_and(|(a, b)| m.has(a, b)));
    let new = match &on[..] {
      [] if here.is_empty() => None,
      [first, rest @ ..] if rest.iter().all(|r| Rc::ptr_eq(r, first) || r == first) && has_all(first) => Some(Rc::clone(first)),
      _ => {
        let mut of: Vec<Origin> = on.iter().flat_map(|m| m.of.iter().copied()).chain(here.iter().flat_map(|(a, b)| [*a, *b])).collect();
        of.sort_unstable();
        of.dedup();
        let most = on.iter().max_by_key(|m| m.of.len());
        let mut m = most.map_or_else(|| Outlives { of: vec![], words: 0, rows: vec![] }, |m| Outlives { of: m.of.clone(), words: m.words, rows: m.rows.clone() }).only(of);
        for other in on.iter().filter(|o| !most.is_some_and(|m| Rc::ptr_eq(m, o))) {
          for (i, a) in other.of.iter().enumerate() {
            let a = m.of.binary_search(a).unwrap();
            for b in other.reached(i) { let b = m.of.binary_search(&b).unwrap(); m.add(a, b); }
          }
        }
        for (a, b) in here { let (a, b) = (m.of.binary_search(a).unwrap(), m.of.binary_search(b).unwrap()); m.add(a, b); }
        Some(Rc::new(m))
      }
    };
    let changed = !same(&outlives[p], &new);
    if changed { outlives[p] = new; }
    changed
  });

  // The loans go where the lifetimes that contain them go.
  let issued = Index::new(n, input.loan_issued_at.iter().map(|&(o, l, p)| (p.index(), (o, l))));
  let killed = Index::new(n, input.loan_killed_at.iter().map(|&(l, p)| (p.index(), l)));
  let mut held: Vec<Option<Rc<Held>>> = vec![None; n];
  order.settle(false, &next, |p| {
    let on: Vec<(Rc<Held>, bool)> = before.of(p).iter().filter_map(|&q| {
      let from = held[q as usize].as_ref()?;
      let gone = killed.of(q as usize);
      let closed = same(&outlives[q as usize], &outlives[p]);
      let touched = !gone.is_empty() && from.values().any(|ls| gone.iter().any(|l| ls.contains(l)));
      if !touched && from.keys().all(|o| is_alive(p, o)) { return Some((Rc::clone(from), closed)); }
      let left: Held = from.iter().filter(|(o, _)| is_alive(p, o)).filter_map(|(o, ls)| {
        let ls: BTreeSet<BorrowIndex> = if touched { ls.iter().filter(|l| gone.binary_search(l).is_err()).copied().collect() } else { ls.clone() };
        (!ls.is_empty()).then_some((*o, ls))
      }).collect();
      // (A lifetime that isn't live here can still get its loans here.)
      (!left.is_empty()).then(|| (Rc::new(left), false))
    }).collect();
    let here = issued.of(p);
    let has_all = |m: &Held| here.iter().all(|(o, l)| m.get(o).is_some_and(|ls| ls.contains(l)));
    let m = outlives[p].as_deref();
    let closed = |t: &Held| m.is_none_or(|m| t.iter().all(|(o, ls)| m.place(*o).is_none_or(|a| m.reached(a).all(|b| t.get(&b).is_some_and(|x| ls.is_subset(x))))));
    let new = match &on[..] {
      [] if here.is_empty() => None,
      [(first, done), rest @ ..] if rest.iter().all(|r| Rc::ptr_eq(&r.0, first) || r.0 == *first) && has_all(first) && (*done || closed(first)) => Some(Rc::clone(first)),
      _ => {
        let mut own: Held = match &on[..] { [] => Held::new(), [(first, _), rest @ ..] => {
          let mut all = (**first).clone();
          for (r, _) in rest { for (o, ls) in &**r { all.entry(*o).or_default().extend(ls.iter().copied()); } }
          all
        } };
        for (o, l) in here { own.entry(*o).or_default().insert(*l); }
        if let Some(m) = m {
          let mut all = own.clone();
          for (o, ls) in &own { if let Some(a) = m.place(*o) { for b in m.reached(a) { all.entry(b).or_default().extend(ls.iter().copied()); } } }
          own = all;
        }
        Some(Rc::new(own))
      }
    };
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
      let _ = round;
      compare(&input);
    }
  }
}
