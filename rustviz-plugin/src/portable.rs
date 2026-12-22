//! Platform-independent analysis.
//!
//! The plugin analyzes the user's crate against the host's std. Most of
//! what it reads is the same on every host, but std's lock types are not:
//! on macOS (pthread-backed) `Mutex<i32>` and `Condvar` have drop glue,
//! because their OS mutex lives in a lazily allocated box
//! (`std::sys::sync::once_box::OnceBox`); on Linux and Windows (futex /
//! WaitOnAddress) they have none. `needs_drop` answers differently, MIR
//! building emits a `Drop` for `m` on macOS only, and every fact and
//! sentence that follows from either ("m acquires ownership of a
//! resource", "Its resource is dropped") changed with the host.
//!
//! Output that depends on the host is a bug: a student sees the same
//! program drawn differently in the playground (Linux) and in a local
//! build on a Mac. So the plugin analyzes every crate as on Linux and
//! Windows: an ADT of std's platform synchronization layer
//! (`std::sys::sync`: the OS mutex, condvar, rwlock, once and
//! thread-parking implementations behind `Mutex`, `RwLock`, `Condvar`,
//! `Barrier`, `Once`, ...) contributes no drop glue. What a lock
//! *contains* still counts: `Mutex<String>` needs drop everywhere, through
//! its `UnsafeCell<String>`.
//!
//! This is done where rustc computes drop glue, the `adt_drop_tys` query
//! (and its "significant" twin, which lints use), so MIR building, the
//! borrow checker's facts and every `needs_drop` the plugin asks all see
//! the same answer. The plugin never generates code, so the override
//! can't change what a program does.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::pin::Pin;
use std::rc::Rc;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, ConsumerOptions, PoloniusInput, PoloniusOutput};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::mir::Body;
use rustc_middle::ty::{self, TyCtxt, TypeVisitableExt};
use rustc_middle::util::Providers;

/// The single compiler-session bridge required by rustc's bare-`fn` query/hook
/// providers (`mir_borrowck` and `build_mir_inner_impl`), which cannot capture
/// user state. Cleared at the start of every compilation (`override_queries`)
/// and dropped by `SessionGuard` at the end of `after_analysis`, so no
/// compiler ids, spans, or borrowck bodies outlive a compilation.
#[derive(Default)]
struct CompilerSession {
  borrowck_facts: BTreeMap<u32, CapturedBody>,
  unreachable_built: BTreeMap<u32, Vec<rustc_span::Span>>,
  /// Bodies rustc itself doesn't borrow-check (`has_body`).
  unchecked: std::collections::BTreeSet<u32>,
  /// Functions RustViz panicked on (`leave_out`).
  left_out: std::collections::BTreeSet<u32>,
}

struct CapturedBody {
  facts: Pin<Box<BodyWithBorrowckFacts<'static>>>,
  full: OnceCell<Rc<PoloniusOutput>>,
}

thread_local! {
  static SESSION: RefCell<CompilerSession> = const { RefCell::new(CompilerSession {
    borrowck_facts: BTreeMap::new(),
    unreachable_built: BTreeMap::new(),
    unchecked: std::collections::BTreeSet::new(),
    left_out: std::collections::BTreeSet::new(),
  }) };
}

/// Drops all compiler-session bridge state when the compilation finishes
/// (including on unwind), while `tcx` is still live.
pub(crate) struct SessionGuard;

impl Drop for SessionGuard {
  fn drop(&mut self) {
    clear_session();
  }
}

pub(crate) fn clear_session() {
  SESSION.with(|s| {
    let mut s = s.borrow_mut();
    s.borrowck_facts.clear();
    s.unreachable_built.clear();
    s.unchecked.clear();
    s.left_out.clear();
  });
}

#[cfg(test)]
pub(crate) fn session_counts() -> (usize, usize) {
  SESSION.with(|s| {
    let s = s.borrow();
    (s.borrowck_facts.len(), s.unreachable_built.len())
  })
}

pub(crate) fn record_unreachable_built(def: LocalDefId, spans: Vec<rustc_span::Span>) {
  SESSION.with(|s| {
    s.borrow_mut().unreachable_built.insert(def.local_def_index.as_u32(), spans);
  });
}

pub(crate) fn unreachable_built_spans(def: LocalDefId) -> Vec<rustc_span::Span> {
  SESSION.with(|s| {
    s.borrow()
      .unreachable_built
      .get(&def.local_def_index.as_u32())
      .cloned()
      .unwrap_or_default()
  })
}

fn mir_borrowck(
  tcx: TyCtxt<'_>,
  def_id: LocalDefId,
) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'_> {
  // What rustc's own query skips: a body that failed earlier checks, and
  // custom MIR (`#[custom_mir]`) written for a phase after borrow checking.
  let skipped = {
    let body = tcx.mir_promoted(def_id).0.borrow();
    body.tainted_by_errors.is_some() || body.should_skip()
  };
  if skipped {
    SESSION.with(|s| s.borrow_mut().unchecked.insert(def_id.local_def_index.as_u32()));
    return (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.mir_borrowck)(tcx, def_id);
  }
  let bodies_with_facts = rustc_borrowck::consumers::get_bodies_with_borrowck_facts(
    tcx,
    def_id,
    ConsumerOptions::PoloniusInputFacts,
  );
  #[expect(clippy::iter_over_hash_type, reason = "inserting each distinct LocalDefId into a BTreeMap; order does not matter")]
  for (def_id, body_with_facts) in bodies_with_facts {
    // SAFETY: `get_body_with_borrowck_facts` casts `'static` back to `'tcx`
    // within the same compiler session, and `SESSION` is cleared when the
    // session ends (and before any subsequent compilation starts).
    let body_with_facts: BodyWithBorrowckFacts<'static> =
      unsafe { std::mem::transmute(body_with_facts) };
    SESSION.with(|s| {
      s.borrow_mut()
        .borrowck_facts
        .entry(def_id.local_def_index.as_u32())
        .or_insert_with(|| CapturedBody { facts: Box::pin(body_with_facts), full: OnceCell::new() });
    });
  }
  let mut providers = Providers::default();
  rustc_borrowck::provide(&mut providers.queries);
  (providers.queries.mir_borrowck)(tcx, def_id)
}

/// The type of `field` in a value of its struct or enum with arguments
/// `args`, as `body` sees it. A field can be declared with a type the
/// program only names (`offsets: <Global<[u32; 2]> as DataBind>::Data`):
/// a place made with that name panics in `Place::ty` at the next step
/// (`d.offsets[0]`), so resolve it as rustc does for its own places.
pub(crate) fn field_ty<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, field: &ty::FieldDef, args: ty::GenericArgsRef<'tcx>) -> ty::Ty<'tcx> {
  let declared = field.ty(tcx, args);
  if !declared.has_aliases() { return declared; }
  let env = ty::TypingEnv::non_body_analysis(tcx, body.source.def_id());
  tcx.try_normalize_erasing_regions(env, ty::Unnormalized::new(declared)).unwrap_or(declared)
}

/// Whether `def_id` has a body `get_body_with_borrowck_facts` can give:
/// not an `extern` block's fn, a trait's required method, a body rustc
/// makes itself (an async closure's by-move twin), or one it doesn't
/// borrow-check. `is_mir_available` is true for some of these.
pub(crate) fn has_body(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  if matches!(tcx.def_kind(def_id), rustc_hir::def::DefKind::SyntheticCoroutineBody) || tcx.hir_maybe_body_owned_by(def_id).is_none() {
    return false;
  }
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  let _ = tcx.mir_borrowck(root);
  !SESSION.with(|s| s.borrow().unchecked.contains(&root.local_def_index.as_u32()))
}

/// Gets the MIR body and Polonius borrowck facts captured by `override_queries`
/// for `def_id` within the current compiler session.
pub(crate) fn get_body_with_borrowck_facts<'tcx>(
  tcx: TyCtxt<'tcx>,
  def_id: LocalDefId,
) -> &'tcx BodyWithBorrowckFacts<'tcx> {
  let key = def_id.local_def_index.as_u32();
  let present = SESSION.with(|s| s.borrow().borrowck_facts.contains_key(&key));
  if !present {
    let checkable_def_id = if tcx.is_typeck_child(def_id.to_def_id()) {
      tcx.local_parent(def_id)
    } else {
      def_id
    };
    let _ = tcx.mir_borrowck(checkable_def_id);
  }
  SESSION.with(|s| {
    let borrow = s.borrow();
    let entry = borrow.borrowck_facts.get(&key).unwrap_or_else(|| {
      panic!(
        "mir_borrowck override should have stored body for item: {def_id:?}. \
         Are you sure you registered portable::override_queries?"
      )
    });
    let ptr: *const BodyWithBorrowckFacts<'static> = &*entry.facts;
    // SAFETY: `entry.facts` is pinned on the heap, never removed
    // or overwritten during this compiler session, and `SESSION` outlives
    // all `'tcx` borrows in `after_analysis` (cleared only when `SessionGuard`
    // drops or when the next compilation's `override_queries` runs).
    unsafe {
      std::mem::transmute::<
        &'_ BodyWithBorrowckFacts<'static>,
        &'tcx BodyWithBorrowckFacts<'tcx>,
      >(&*ptr)
    }
  })
}

/// The most work of `polonius_work` a function may ask for. At this size
/// rustc's Polonius engine alone needs 15 to 20 s of a release build. The
/// examples of rustc's books stay under 0.6 million, and RustViz's own
/// 7,430 programs under 5.1 million.
const MAX_POLONIUS_WORK: usize = 15_000_000;

/// What predicts the time of a solve best: the engine asks for every place
/// at every point whether it may be initialized, and relates lifetimes.
fn polonius_work(input: &PoloniusInput) -> usize {
  input.cfg_edge.len() * (input.path_is_var.len() + input.child_path.len()) + 2 * input.subset_base.len()
}

/// Whether the function `def_id` is in, closures included, is too large to
/// draw. Its facts would take minutes and more memory than there is, so the
/// function is left out and the page says so (`TOO_LARGE`). Known before
/// the first solve. (`RV3_MAX_WORK`: a smaller bound, for tests.)
pub(crate) fn too_large(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  let bound = std::env::var("RV3_MAX_WORK").ok().and_then(|v| v.parse().ok()).unwrap_or(MAX_POLONIUS_WORK);
  let root = tcx.typeck_root_def_id(def_id.to_def_id());
  let _ = tcx.mir_borrowck(root.expect_local());
  SESSION.with(|s| s.borrow().borrowck_facts.iter().any(|(&index, body)| {
    let id = LocalDefId { local_def_index: rustc_span::def_id::DefIndex::from_u32(index) };
    tcx.typeck_root_def_id(id.to_def_id()) == root
      && body.facts.input_facts.as_deref().is_some_and(|input| polonius_work(input) > bound)
  }))
}

/// From now on, leave out the function `def_id` is in, closures included
/// (`facts::body_owners`); false if it already is.
pub(crate) fn leave_out(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  SESSION.with(|s| s.borrow_mut().left_out.insert(root.local_def_index.as_u32()))
}

/// Whether the function `def_id` is in was left out.
pub(crate) fn left_out(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  SESSION.with(|s| s.borrow().left_out.contains(&root.local_def_index.as_u32()))
}

/// The full Polonius relations on rustc's unmodified input. Both the
/// renderer and the verifier read these compiler relations. Each tests
/// its own claims. Never reuse a solve for an input with
/// a changed drop, use or loan, even for the same function.
pub(crate) fn full_polonius(def: DefId, input: &PoloniusInput) -> Rc<PoloniusOutput> {
  use polonius_engine::{Algorithm, Output};
  let solve = || Rc::new(Output::compute(input, Algorithm::Naive, true));
  // With only one consumer, release each result at the end of that body.
  if !crate::text_oracle::v2::enabled() { return solve(); }
  SESSION.with(|s| {
    let session = s.borrow();
    let body = def.as_local().and_then(|id| session.borrowck_facts.get(&id.local_def_index.as_u32()));
    match body {
      Some(body) if body.facts.input_facts.as_deref().is_some_and(|raw| std::ptr::eq(raw, input)) =>
        Rc::clone(body.full.get_or_init(solve)),
      _ => solve(),
    }
  })
}

/// The `override_queries` every driver in the plugin installs:
/// session-scoped borrowck-facts capture, unreachable-built MIR spans,
/// plus the portable drop glue.
pub fn override_queries(_session: &rustc_session::Session, providers: &mut Providers) {
  clear_session();
  providers.queries.mir_borrowck = mir_borrowck;
  // (The code no edge reaches, from MIR as built: `mir_built`'s
  // `SimplifyCfg` removes it before the borrow checker sees the body,
  // `facts::notes::record_built`.)
  providers.hooks.build_mir_inner_impl = |tcx, def| {
    let built = (rustc_interface::DEFAULT_QUERY_PROVIDERS.hooks.build_mir_inner_impl)(tcx, def);
    crate::facts::notes::record_built(tcx, def, &built);
    built
  };
  // While the lint `tail_expr_drop_order` is on (`#![deny(..)]` in the
  // crate, before edition 2024), MIR carries a `BackwardIncompatibleDropHint`
  // for it, on which rustc's own Polonius fact generation panics. Without
  // the lint there is no such statement; nothing else in MIR changes.
  providers.queries.lints_that_dont_need_to_run = |tcx, ()| {
    let mut lints = (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.lints_that_dont_need_to_run)(tcx, ());
    lints.insert(rustc_session::lint::LintId::of(rustc_session::lint::builtin::TAIL_EXPR_DROP_ORDER));
    lints
  };
  providers.queries.adt_drop_tys = |tcx, def_id| {
    if is_platform_sync(tcx, def_id) {
      return Ok(ty::List::empty());
    }
    (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_drop_tys)(tcx, def_id)
  };
  providers.queries.adt_significant_drop_tys = |tcx, def_id| {
    if is_platform_sync(tcx, def_id) {
      return Ok(ty::List::empty());
    }
    (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_significant_drop_tys)(tcx, def_id)
  };
}

/// `def_id` is defined in std's platform synchronization layer
/// (`std::sys::sync::...`), whose drop glue differs between hosts.
pub fn is_platform_sync(tcx: TyCtxt<'_>, def_id: DefId) -> bool {
  if def_id.is_local() || tcx.crate_name(def_id.krate).as_str() != "std" {
    return false;
  }
  let path = tcx.def_path(def_id);
  let mut names = path.data.iter().filter_map(|d| d.data.get_opt_name());
  matches!((names.next(), names.next()), (Some(a), Some(b)) if a.as_str() == "sys" && b.as_str() == "sync")
}
