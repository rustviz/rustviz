//! rustc knows which mutable bindings need `mut`. It exposes the
//! complement as a lint. Observe it for the checker, then re-emit at
//! the source's own level. Nothing in the drawing reads diagnostics.
use rustc_errors::{DiagDecorator, DiagInner, ErrorGuaranteed, MultiSpan};
use rustc_hir::{HirId, CRATE_HIR_ID, CRATE_OWNER_ID};
use rustc_middle::lint::{
    emit_lint_base, reveal_actual_level, LevelAndSource, LintLevelSource, ShallowLintLevelMap,
};
use rustc_middle::mir::{Body, ClearCrossCrate, Local, VarDebugInfoContents};
use rustc_middle::ty::TyCtxt;
use rustc_session::lint::{
    builtin::{UNUSED_MUT, WARNINGS},
    Level, LintId,
};
use rustc_span::Span;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

type Emit<'a> = &'a mut dyn FnMut(DiagInner) -> Option<ErrorGuaranteed>;
type Track = fn(DiagInner, Emit<'_>) -> Option<ErrorGuaranteed>;

pub(super) type Uses = HashMap<Local, bool>;

thread_local! {
    static PRIOR: Cell<Option<Track>> = const {Cell::new(None)};
    static OBSERVED: RefCell<Option<Vec<Span>>> = const {RefCell::new(None)};
    static OWN: RefCell<HashMap<HirId,LevelAndSource>> = RefCell::new(HashMap::new());
}

pub(super) fn clear() {
    OWN.with_borrow_mut(HashMap::clear);
}

fn track(diag: DiagInner, emit: Emit<'_>) -> Option<ErrorGuaranteed> {
    // The name field of IsLint is private on this toolchain.
    if diag
        .is_lint
        .as_ref()
        .is_some_and(|l| format!("{l:?}").contains("\"unused_mut\""))
        && OBSERVED.with_borrow_mut(|pending| {
            let Some(spans) = pending else { return false };
            spans.extend(diag.span.primary_spans().iter().copied());
            true
        })
    {
        return None;
    }
    match PRIOR.get() {
        Some(old) => old(diag, emit),
        None => emit(diag),
    }
}

struct Restore {
    hook: &'static Track,
    outer: Option<Vec<Span>>,
    prior: Option<Track>,
}
impl Drop for Restore {
    fn drop(&mut self) {
        OBSERVED.set(self.outer.take());
        PRIOR.set(self.prior);
        rustc_errors::TRACK_DIAGNOSTIC.swap(self.hook);
    }
}

/// Nested providers and unwinding must restore the enclosing observer.
pub(super) fn observe<T>(check: impl FnOnce() -> T) -> (T, Vec<Span>) {
    let hook = rustc_errors::TRACK_DIAGNOSTIC.swap(&(track as Track));
    let _restore = Restore {
        hook,
        outer: OBSERVED.replace(Some(vec![])),
        prior: PRIOR.get(),
    };
    if !std::ptr::fn_addr_eq(*hook, track as Track) {
        PRIOR.set(Some(*hook));
    }
    (check(), OBSERVED.take().unwrap_or_default())
}

/// `shallow_lint_levels_on` with `unused_mut` on everywhere, whatever an
/// attribute or `-A warnings` says.
///
/// "On" is `Deny` with the source of a `--force-warn`: rustc lowers it neither
/// for `allow(warnings)` nor for a lint cap. The level `ForceWarn` itself would
/// also hide the levels of the attributes further in (rustc's `insert_spec`),
/// and `record` needs those. A `forbid` stays: it is on, and rustc
/// complains about an `allow` inside it.
///
/// (The unit tests run many sessions in one process, and each one sets the
/// hook `observe` uses: there a lint can slip through. The plugin has one
/// session per process. So in unit tests it is a warning, not an error.)
pub(super) fn levels(
    owner: rustc_hir::OwnerId,
    mut map: ShallowLintLevelMap,
) -> ShallowLintLevelMap {
    let lint = LintId::of(UNUSED_MUT);
    let on = LevelAndSource {
        level: if cfg!(test) {
            Level::ForceWarn
        } else {
            Level::Deny
        },
        lint_id: None,
        src: LintLevelSource::CommandLine(
            rustc_span::Symbol::intern("unused_mut"),
            Level::ForceWarn,
        ),
    };
    let mut own = vec![];
    let given: Vec<_> = map
        .specs
        .iter()
        .filter(|(_, s)| s.contains_key(&lint))
        .map(|(id, _)| *id)
        .collect();
    for id in given {
        if let Some(level) = map.specs.get_mut(&id).and_then(|s| s.get_mut(&lint)) {
            own.push((id, *level));
            if level.level != Level::Forbid {
                *level = on;
            }
        }
    }
    if owner == CRATE_OWNER_ID {
        map.specs
            .get_mut_or_insert_default(CRATE_HIR_ID.local_id)
            .entry(lint)
            .or_insert(on);
    }
    OWN.with(|o| {
        o.borrow_mut().extend(own.into_iter().map(|(id, l)| {
            (
                HirId {
                    owner,
                    local_id: id,
                },
                l,
            )
        }))
    });
    map
}

/// The level the program gives the lint at this node.
fn own_level(tcx: TyCtxt<'_>, at: HirId) -> LevelAndSource {
    let up = || std::iter::once(at).chain(tcx.hir_parent_id_iter(at));
    let of = |found: Option<LevelAndSource>| {
        found.map_or((None, LintLevelSource::Default), |l| {
            (Some((l.level, l.lint_id)), l.src)
        })
    };
    // (Asked first: the levels of an owner are noted down when rustc makes them.)
    let warnings = || {
        of(up().find_map(|id| {
            tcx.shallow_lint_levels_on(id.owner)
                .specs
                .get(&id.local_id)?
                .get(&LintId::of(WARNINGS))
                .copied()
        }))
    };
    for id in up() {
        let _ = tcx.shallow_lint_levels_on(id.owner);
    }
    let (level, mut src) = of(OWN.with(|o| up().find_map(|id| o.borrow().get(&id).copied())));
    let (level, lint_id) =
        reveal_actual_level(level, &mut src, tcx.sess, LintId::of(UNUSED_MUT), |_| {
            warnings()
        });
    LevelAndSource {
        level,
        lint_id,
        src,
    }
}

fn lint_root(body: &Body<'_>, local: Local) -> Option<HirId> {
    match &body.source_scopes[body.local_decls[local].source_info.scope].local_data {
        ClearCrossCrate::Set(d) => Some(d.lint_root),
        ClearCrossCrate::Clear => None,
    }
}

/// The body's variables the lint named, and the warning for the user.
pub(super) fn record(tcx: TyCtxt<'_>, body: &Body<'_>, caught: &[Span]) -> Uses {
    let unused: BTreeSet<Local> = body
        .mut_vars_and_args_iter()
        .filter(|l| caught.contains(&body.local_decls[*l].source_info.span))
        .collect();
    for l in &unused {
        let (Some(root), span) = (lint_root(body, *l), body.local_decls[*l].source_info.span)
        else {
            continue;
        };
        let word = tcx.sess.source_map().span_until_non_whitespace(span);
        emit_lint_base(
            tcx.sess,
            UNUSED_MUT,
            own_level(tcx, root),
            Some(MultiSpan::from(span)),
            DiagDecorator(move |d| {
                d.primary_message("variable does not need to be mutable");
                d.span_suggestion_short(
                    word,
                    "remove this `mut`",
                    "",
                    rustc_errors::Applicability::MachineApplicable,
                );
            }),
        );
    }
    // Keep the first debug name of each local. A projection can have
    // its own name, but supplies no answer about the mutability of the root.
    let mut named = HashMap::new();
    for info in &body.var_debug_info {
        if let VarDebugInfoContents::Place(place) = info.value {
            if let Some(local) = place.as_local() {
                named.entry(local).or_insert(info.name);
            }
        }
    }
    named
        .into_iter()
        .filter_map(|(l, name)| {
            let decl = &body.local_decls[l];
            (decl.mutability.is_mut()
                && decl.is_user_variable()
                && !name.as_str().starts_with('_')
                && decl.source_info.span.desugaring_kind().is_none())
            .then(|| (l, !unused.contains(&l)))
        })
        .collect()
}
