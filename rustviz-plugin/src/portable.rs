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

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};

/// The `override_queries` every driver in the plugin installs:
/// `rustc_utils`' borrowck-facts capture plus the portable drop glue.
pub fn override_queries(session: &rustc_session::Session, providers: &mut rustc_middle::util::Providers) {
  rustc_utils::mir::borrowck_facts::override_queries(session, providers);
  // (The code no edge reaches, from MIR as built: `mir_built`'s
  // `SimplifyCfg` removes it before the borrow checker sees the body,
  // `facts::notes::record_built`.)
  providers.hooks.build_mir_inner_impl = |tcx, def| {
    let built = (rustc_interface::DEFAULT_QUERY_PROVIDERS.hooks.build_mir_inner_impl)(tcx, def);
    crate::facts::notes::record_built(tcx, def, &built);
    built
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
