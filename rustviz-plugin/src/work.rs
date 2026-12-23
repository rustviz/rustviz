//! How much work a function takes, counted while it is done.
//!
//! How long a function takes can't be told from its size: one `match` with
//! nested or-patterns makes more code than two hundred lines of `let`. So
//! whatever grows with the function counts its steps here, and a function
//! that has used up its share is left out (`TooLarge`). A count is the same
//! in every run and on every machine, unlike a time: so is the page.
//!
//! A new loop over a function's points, columns or ways needs nothing if it
//! walks the graph through `facts::graph`. Otherwise it counts its own steps.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// What is counted.
#[derive(Clone, Copy)]
pub(crate) enum Work {
  /// A look at the ways into or out of a block.
  Graph,
  /// A column's state at a point (`StateEval::state_at`).
  State,
  /// A column's cell, looked up at a point.
  Cell,
  /// An observation of a place (`SiteArena`).
  Site,
  /// A location on the way of a definition, and of a value to come.
  Definitions,
  Ahead,
  /// A step back to where a reference comes from.
  Origin,
  /// A straight piece on a way the texts follow.
  Ways,
  /// A word of the table of which blocks come behind which.
  Reach,
  /// A reaching definition at a block (`Flow`).
  Values,
  /// A point in a round of `loan_flow`.
  Loans,
  /// A column's line at a point (`graph_lines`).
  Line,
  /// A leg compared with another.
  Legs,
}

/// What a step of each kind takes, in 10 ns: fitted to the times of 366
/// programs, the release build on one core of an M-series Mac. (It gives the
/// times of those over half a second within a factor of 1.6.)
const fn cost(kind: Work) -> u64 {
  match kind {
    Work::Graph | Work::State | Work::Site | Work::Definitions => 10,
    Work::Cell => 130,
    Work::Ahead => 35,
    Work::Origin => 90,
    Work::Ways => 3,
    Work::Reach => 1,
    Work::Values => 11,
    Work::Loans => 280,
    Work::Line => 80,
    Work::Legs => 28,
  }
}

/// A function's share: about four and a half seconds. (The costs above were
/// fitted while the old plan was still made for the page. Without it a step
/// takes a third less.)
const MAX_STEPS: u64 = 600_000_000;

thread_local! {
  /// What the functions not worked on now have used.
  static USED: RefCell<BTreeMap<u32, u64>> = const { RefCell::new(BTreeMap::new()) };
  /// The function worked on, and what it has used.
  static NOW: Cell<(Option<u32>, u64)> = const { Cell::new((None, 0)) };
  /// (`RV3_MAX_STEPS`: a smaller share, for tests. The checks that write
  /// down more than the page needs have none.)
  static SHARE: u64 = if crate::facts::enabled() || crate::facts::claims::export() { u64::MAX }
    else { std::env::var("RV3_MAX_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(MAX_STEPS) };
}

/// The function worked on has taken this many steps more.
pub(crate) fn work(kind: Work, steps: usize) {
  let (function, used) = NOW.get();
  if function.is_none() { return; }
  let used = used + cost(kind) * steps as u64;
  NOW.set((function, used));
  if used > SHARE.with(|s| *s) { std::panic::panic_any(crate::TooLarge) }
}

/// The function worked on from here on: its closures count as part of it.
pub(super) fn on(body: Option<rustc_hir::def_id::LocalDefId>) {
  let root = body.map(|b| rustc_middle::ty::tls::with_opt(|tcx|
    tcx.map_or(b, |tcx| tcx.typeck_root_def_id(b.to_def_id()).expect_local())).local_def_index.as_u32());
  USED.with_borrow_mut(|all| {
    if let (Some(before), used) = NOW.get() { all.insert(before, used); }
    NOW.set((root, root.and_then(|r| all.get(&r).copied()).unwrap_or(0)));
  });
}

/// The page is made anew, without a function: the others start again.
pub(super) fn restart() {
  USED.with_borrow_mut(BTreeMap::clear);
  NOW.set((None, 0));
}
