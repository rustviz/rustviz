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
use crate::loan_flow::LoanFlow;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, ConsumerOptions, PoloniusInput};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt};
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
  /// Whether a function (by its root body) is `too_large`.
  too_large: BTreeMap<u32, bool>,
  /// Functions left out of the page, and why (`leave_out`).
  left_out: BTreeMap<u32, WhyLeftOut>,
  /// The types that a pattern opens an `impl Trait` as, by the name they have
  /// in a `PlaceId` (`name_opened`).
  opened: BTreeMap<String, ty::Ty<'static>>,
}

/// Why a function has no drawing though the others do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WhyLeftOut {
  /// RustViz panicked on it.
  Failed,
  /// It is `too_large`, or turned out to be (`TooLarge`).
  TooLarge,
  /// `crate::refuse`'s reason.
  Refused(String),
}

struct CapturedBody {
  facts: Pin<Box<BodyWithBorrowckFacts<'static>>>,
  full: OnceCell<Rc<LoanFlow>>,
  /// The variables whose `mut` nothing needs (`crate::used_mut`).
  unused_mut: std::collections::BTreeSet<rustc_middle::mir::Local>,
  /// `nll_uses`.
  uses: OnceCell<Option<Rc<crate::facts::nll_uses::NllUses>>>,
  /// `in_pass`.
  in_pass: OnceCell<Rc<crate::facts::exec::Reach>>,
}

thread_local! {
  static SESSION: RefCell<CompilerSession> = const { RefCell::new(CompilerSession {
    borrowck_facts: BTreeMap::new(),
    unreachable_built: BTreeMap::new(),
    unchecked: std::collections::BTreeSet::new(),
    too_large: BTreeMap::new(),
    left_out: BTreeMap::new(),
    opened: BTreeMap::new(),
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
  crate::used_mut::clear();
  SESSION.with(|s| {
    let mut s = s.borrow_mut();
    s.borrowck_facts.clear();
    s.unreachable_built.clear();
    s.unchecked.clear();
    s.too_large.clear();
    s.left_out.clear();
    s.opened.clear();
  });
}

/// `match foo { Some(x) => .. }` with `foo: impl Copy`: MIR has a step that
/// says which type `foo` is looked at as from there on, and nothing else in
/// the place says it. A `PlaceId` holds no compiler types; it gets a name for
/// this one, and `opened` gives the type back.
pub(crate) fn name_opened<'tcx>(tcx: TyCtxt<'tcx>, ty: ty::Ty<'tcx>) -> String {
  let ty = tcx.erase_and_anonymize_regions(ty);
  let name = format!("{:032x}", tcx.type_id_hash(ty));
  // SAFETY: as for the bodies in `mir_borrowck`: `opened` casts back within
  // the session, and the map is cleared at its end.
  let kept: ty::Ty<'static> = unsafe { std::mem::transmute(ty) };
  SESSION.with(|s| { s.borrow_mut().opened.entry(name.clone()).or_insert(kept); });
  name
}

/// The type `name_opened` gave this name.
pub(crate) fn opened<'tcx>(_: TyCtxt<'tcx>, name: &str) -> Option<ty::Ty<'tcx>> {
  let kept = SESSION.with(|s| s.borrow().opened.get(name).copied())?;
  // SAFETY: it came from this session's `tcx` (`name_opened`).
  Some(unsafe { std::mem::transmute::<ty::Ty<'static>, ty::Ty<'tcx>>(kept) })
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
  // The facts of a function of 1,000 lines can take 2 GB while rustc writes
  // them down. One in another file is never drawn: of it only the MIR is read.
  let options = if elsewhere(tcx, def_id) { ConsumerOptions::RegionInferenceContext } else { ConsumerOptions::PoloniusInputFacts };
  let (bodies_with_facts, caught) = crate::used_mut::catching(|| rustc_borrowck::consumers::get_bodies_with_borrowck_facts(
    tcx,
    def_id,
    options,
  ));
  #[expect(clippy::iter_over_hash_type, reason = "inserting each distinct LocalDefId into a BTreeMap; order does not matter")]
  for (def_id, mut body_with_facts) in bodies_with_facts {
    let unused_mut = crate::used_mut::give_back(tcx, &body_with_facts.body, &caught);
    if let Some(input) = &mut body_with_facts.input_facts { crate::loan_flow::once(input); }
    // SAFETY: `get_body_with_borrowck_facts` casts `'static` back to `'tcx`
    // within the same compiler session, and `SESSION` is cleared when the
    // session ends (and before any subsequent compilation starts).
    let body_with_facts: BodyWithBorrowckFacts<'static> =
      unsafe { std::mem::transmute(body_with_facts) };
    SESSION.with(|s| {
      s.borrow_mut()
        .borrowck_facts
        .entry(def_id.local_def_index.as_u32())
        .or_insert_with(|| CapturedBody { facts: Box::pin(body_with_facts), full: OnceCell::new(), unused_mut, uses: OnceCell::new(), in_pass: OnceCell::new() });
    });
  }
  let mut providers = Providers::default();
  rustc_borrowck::provide(&mut providers.queries);
  // (Its `unused_mut` was told above.)
  crate::used_mut::catching(|| (providers.queries.mir_borrowck)(tcx, def_id)).0
}

/// The caller named the file to draw (`--file`).
pub(crate) static ANY_FILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the function stands in another file than the one that is drawn. (One
/// that a macro makes stands where the macro is called.)
fn elsewhere(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  let file = |span: rustc_span::Span| tcx.sess.source_map().lookup_byte_offset(span.source_callsite().lo()).sf.start_pos;
  !ANY_FILE.load(std::sync::atomic::Ordering::Relaxed) && file(tcx.def_span(def_id)) != file(tcx.def_span(rustc_hir::def_id::CRATE_DEF_ID))
}

/// Whether the borrow checker found a use for the `mut` of this variable.
/// `None`: it never says (a name that starts with `_`), or there is no `mut`.
pub(crate) fn uses_its_mut(body: &rustc_middle::mir::Body<'_>, local: rustc_middle::mir::Local) -> Option<bool> {
  let decl = &body.local_decls[local];
  let name = body.var_debug_info.iter().find(|v| matches!(v.value, rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local)))?.name;
  if decl.mutability.is_not() || !decl.is_user_variable() || name.as_str().starts_with('_') || decl.source_info.span.desugaring_kind().is_some() { return None; }
  let key = body.source.def_id().expect_local().local_def_index.as_u32();
  SESSION.with(|s| s.borrow().borrowck_facts.get(&key).map(|b| !b.unused_mut.contains(&local)))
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

/// Only bodies actually submitted to borrowck have a table. In particular
/// some type-level constants don't have their own borrow-checked MIR.
pub(crate) fn captured(def: LocalDefId) -> bool {
    SESSION.with(|s| s.borrow().borrowck_facts.contains_key(&def.local_def_index.as_u32()))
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

/// The most `body_work` a function may ask for. (Our own programs stay under
/// 5 million, three hundred lines under 45 million. rustc's tests have an
/// expression ten thousand levels deep, with 4,600 million.)
const MAX_BODY_WORK: usize = 400_000_000;

/// What the borrow checker's own analyses take, known before the first of
/// ours: every variable and field of one, at every point of the function.
/// (What we do with it counts itself, `work`.)
fn body_work(input: &PoloniusInput) -> usize {
  input.cfg_edge.len() * (input.path_is_var.len() + input.child_path.len()) + input.subset_base.len()
}

/// Whether the function `def_id` is in, closures included, is too large to
/// draw, known before anything is worked out about it. The function is left
/// out and the page says so (`WhyLeftOut::TooLarge`). (`RV3_MAX_WORK`: a smaller bound, for tests.)
fn too_large(tcx: TyCtxt<'_>, def_id: LocalDefId) -> bool {
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  let key = root.local_def_index.as_u32();
  if let Some(known) = SESSION.with(|s| s.borrow().too_large.get(&key).copied()) { return known; }
  let bound = std::env::var("RV3_MAX_WORK").ok().and_then(|v| v.parse().ok()).unwrap_or(MAX_BODY_WORK);
  let _ = tcx.mir_borrowck(root);
  SESSION.with(|s| {
    let session = &mut *s.borrow_mut();
    // (The solves of a function's closures are all kept until it is drawn.)
    let work: usize = session.borrowck_facts.iter().filter(|(index, _)| {
      let id = LocalDefId { local_def_index: rustc_span::def_id::DefIndex::from_u32(**index) };
      tcx.typeck_root_def_id(id.to_def_id()) == root.to_def_id()
    }).filter_map(|(_, body)| body.facts.input_facts.as_deref()).map(body_work).sum();
    let large = work > bound;
    session.too_large.insert(key, large);
    large
  })
}

/// From now on, leave out the function `def_id` is in, closures included
/// (`facts::body_owners`); false if it already is.
pub(crate) fn leave_out(tcx: TyCtxt<'_>, def_id: LocalDefId, why: WhyLeftOut) -> bool {
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  SESSION.with(|s| s.borrow_mut().left_out.insert(root.local_def_index.as_u32(), why).is_none())
}

/// Why the function `def_id` is in is left out, if it is.
pub(crate) fn left_out(tcx: TyCtxt<'_>, def_id: LocalDefId) -> Option<WhyLeftOut> {
  let root = tcx.typeck_root_def_id(def_id.to_def_id()).expect_local();
  SESSION.with(|s| s.borrow().left_out.get(&root.local_def_index.as_u32()).cloned())
    .or_else(|| too_large(tcx, def_id).then_some(WhyLeftOut::TooLarge))
}

/// `NllUses` of a body, built once: a function has hundreds of borrow ends
/// that ask, and each building reads all of the borrow checker's input.
pub(crate) fn nll_uses(bwf: &BodyWithBorrowckFacts<'_>) -> Option<Rc<crate::facts::nll_uses::NllUses>> {
  let key = bwf.body.source.def_id().expect_local().local_def_index.as_u32();
  SESSION.with(|s| {
    s.borrow().borrowck_facts.get(&key).filter(|b| std::ptr::eq(&*b.facts as *const _ as *const (), bwf as *const _ as *const ()))
      .map(|b| b.uses.get_or_init(|| crate::facts::nll_uses::NllUses::new(bwf).map(Rc::new)).clone())
  }).unwrap_or_else(|| crate::facts::nll_uses::NllUses::new(bwf).map(Rc::new))
}

/// Which blocks a body gets to from which within one pass of every loop,
/// worked out once.
pub(crate) fn in_pass(body: &rustc_middle::mir::Body<'_>) -> Rc<crate::facts::exec::Reach> {
  let key = body.source.def_id().as_local().map(|d| d.local_def_index.as_u32());
  SESSION.with(|s| {
    key.and_then(|k| s.borrow().borrowck_facts.get(&k).filter(|b| std::ptr::eq(&b.facts.body as *const _ as *const (), body as *const _ as *const ()))
      .map(|b| b.in_pass.get_or_init(|| Rc::new(crate::facts::exec::Reach::in_pass(body))).clone()))
  }).unwrap_or_else(|| Rc::new(crate::facts::exec::Reach::in_pass(body)))
}

/// The Polonius relations we read (`loan_flow`) on rustc's unmodified input. Both the
/// renderer and the verifier read these compiler relations. Each tests
/// its own claims. Never reuse a solve for an input with
/// a changed drop, use or loan, even for the same function.
pub(crate) fn full_polonius(def: DefId, input: &PoloniusInput) -> Rc<LoanFlow> {
  let solve = || Rc::new(crate::loan_flow::solve(input));
  // With only one consumer, release each result at the end of that body.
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
  providers.queries.shallow_lint_levels_on = |tcx, owner| {
    crate::used_mut::levels(owner, (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.shallow_lint_levels_on)(tcx, owner))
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
