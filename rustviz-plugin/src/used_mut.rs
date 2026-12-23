//! Which `mut` nothing needs, from the borrow checker itself.
//!
//! rustc keeps the set of variables whose `mut` is used (`used_mut`) to
//! itself; the one thing it tells is the lint `unused_mut`, on each variable
//! that isn't in it. So the lint is always on while the plugin runs
//! (`levels`), what it says is caught here, and whoever compiles the program
//! gets the warning as if nothing had happened (`give_back`): at the level
//! the source and the command line ask for, or not at all.
use rustc_errors::{DiagDecorator, DiagInner, ErrorGuaranteed, MultiSpan};
use rustc_hir::{HirId, CRATE_HIR_ID, CRATE_OWNER_ID};
use rustc_middle::lint::{emit_lint_base, reveal_actual_level, LevelAndSource, LintLevelSource, ShallowLintLevelMap};
use rustc_middle::mir::{Body, ClearCrossCrate, Local};
use rustc_middle::ty::TyCtxt;
use rustc_session::lint::{builtin::{UNUSED_MUT, WARNINGS}, Level, LintId};
use rustc_span::Span;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

type Emit<'a> = &'a mut dyn FnMut(DiagInner) -> Option<ErrorGuaranteed>;
type Track = fn(DiagInner, Emit<'_>) -> Option<ErrorGuaranteed>;

thread_local! {
  static BEFORE: Cell<Option<Track>> = const { Cell::new(None) };
  /// The lint speaks: into this list, not to the user. (`None`: as always.)
  static CAUGHT: RefCell<Option<Vec<Span>>> = const { RefCell::new(None) };
  /// The levels the program itself gives the lint, by owner and node.
  static OWN: RefCell<BTreeMap<(u32, u32), LevelAndSource>> = const { RefCell::new(BTreeMap::new()) };
}

pub(crate) fn clear() { OWN.with(|o| o.borrow_mut().clear()); }

fn track(diag: DiagInner, emit: Emit<'_>) -> Option<ErrorGuaranteed> {
  let ours = diag.is_lint.as_ref().is_some_and(|l| format!("{l:?}").contains("\"unused_mut\""));
  let caught = ours && CAUGHT.with(|c| c.borrow_mut().as_mut().map(|c| c.extend(diag.span.primary_spans().iter().copied())).is_some());
  if caught { return None; }
  match BEFORE.with(Cell::get) { Some(before) => before(diag, emit), None => emit(diag) }
}

/// Runs the borrow checker; returns the variables (by their span) whose `mut` it
/// calls unused.
pub(crate) fn catching<T>(run: impl FnOnce() -> T) -> (T, Vec<Span>) {
  let before: &'static Track = rustc_errors::TRACK_DIAGNOSTIC.swap(&(track as Track));
  if !std::ptr::fn_addr_eq(*before, track as Track) { BEFORE.with(|b| b.set(Some(*before))); }
  let outer = CAUGHT.with(|c| c.replace(Some(vec![])));
  let result = run();
  let caught = CAUGHT.with(|c| c.replace(outer)).unwrap_or_default();
  rustc_errors::TRACK_DIAGNOSTIC.swap(before);
  (result, caught)
}

/// `shallow_lint_levels_on` with `unused_mut` on everywhere, whatever an
/// attribute or `-A warnings` says.
///
/// "On" is `Deny` with the source of a `--force-warn`: rustc lowers it neither
/// for `allow(warnings)` nor for a lint cap. The level `ForceWarn` itself would
/// also hide the levels of the attributes further in (rustc's `insert_spec`),
/// and `give_back` needs those. A `forbid` stays: it is on, and rustc
/// complains about an `allow` inside it.
///
/// (The unit tests run many sessions in one process, and each one sets the
/// hook `catching` uses: there a lint can slip through. The plugin has one
/// session per process. So in unit tests it is a warning, not an error.)
pub(crate) fn levels(owner: rustc_hir::OwnerId, mut map: ShallowLintLevelMap) -> ShallowLintLevelMap {
  let lint = LintId::of(UNUSED_MUT);
  let on = LevelAndSource { level: if cfg!(test) { Level::ForceWarn } else { Level::Deny }, lint_id: None, src: LintLevelSource::CommandLine(rustc_span::Symbol::intern("unused_mut"), Level::ForceWarn) };
  let mut own = vec![];
  let given: Vec<_> = map.specs.iter().filter(|(_, s)| s.contains_key(&lint)).map(|(id, _)| *id).collect();
  for id in given {
    if let Some(level) = map.specs.get_mut(&id).and_then(|s| s.get_mut(&lint)) {
      own.push((id.as_u32(), *level));
      if level.level != Level::Forbid { *level = on; }
    }
  }
  if owner == CRATE_OWNER_ID { map.specs.get_mut_or_insert_default(CRATE_HIR_ID.local_id).entry(lint).or_insert(on); }
  OWN.with(|o| o.borrow_mut().extend(own.into_iter().map(|(id, l)| ((owner.def_id.local_def_index.as_u32(), id), l))));
  map
}

/// The level the program gives the lint at this node.
fn own_level(tcx: TyCtxt<'_>, at: HirId) -> LevelAndSource {
  let up = || std::iter::once(at).chain(tcx.hir_parent_id_iter(at));
  let of = |found: Option<LevelAndSource>| found.map_or((None, LintLevelSource::Default), |l| (Some((l.level, l.lint_id)), l.src));
  // (Asked first: the levels of an owner are noted down when rustc makes them.)
  let warnings = || of(up().find_map(|id| tcx.shallow_lint_levels_on(id.owner).specs.get(&id.local_id)?.get(&LintId::of(WARNINGS)).copied()));
  for id in up() { let _ = tcx.shallow_lint_levels_on(id.owner); }
  let (level, mut src) = of(OWN.with(|o| up().find_map(|id| o.borrow().get(&(id.owner.def_id.local_def_index.as_u32(), id.local_id.as_u32())).copied())));
  let (level, lint_id) = reveal_actual_level(level, &mut src, tcx.sess, LintId::of(UNUSED_MUT), |_| warnings());
  LevelAndSource { level, lint_id, src }
}

fn lint_root(body: &Body<'_>, local: Local) -> Option<HirId> {
  match &body.source_scopes[body.local_decls[local].source_info.scope].local_data { ClearCrossCrate::Set(d) => Some(d.lint_root), ClearCrossCrate::Clear => None }
}

/// The body's variables the lint named, and the warning for the user.
pub(crate) fn give_back(tcx: TyCtxt<'_>, body: &Body<'_>, caught: &[Span]) -> BTreeSet<Local> {
  let unused: BTreeSet<Local> = body.mut_vars_and_args_iter().filter(|l| caught.contains(&body.local_decls[*l].source_info.span)).collect();
  for l in &unused {
    let (Some(root), span) = (lint_root(body, *l), body.local_decls[*l].source_info.span) else { continue };
    let word = tcx.sess.source_map().span_until_non_whitespace(span);
    emit_lint_base(tcx.sess, UNUSED_MUT, own_level(tcx, root), Some(MultiSpan::from(span)), DiagDecorator(move |d| {
      d.primary_message("variable does not need to be mutable");
      d.span_suggestion_short(word, "remove this `mut`", "", rustc_errors::Applicability::MachineApplicable);
    }));
  }
  unused
}
