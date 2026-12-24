//! Collect one set of facts per MIR body while borrow checking still
//! owns the MIR. Query providers are function pointers. The registry
//! belongs to one compiler thread and is reset at the session boundary.
use super::{
    budget::{self, Function, WhyLeftOut},
    mutability,
};
use crate::loan_flow::{self, LoanFlow};
use rustc_borrowck::consumers::{self, BodyWithBorrowckFacts, ConsumerOptions, PoloniusInput};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::{
    mir::{self, Local},
    ty::{self, TyCtxt},
    util::Providers,
};
use rustc_session::Session;
use std::{
    cell::{OnceCell, RefCell},
    collections::{HashMap, HashSet},
    pin::Pin,
    rc::Rc,
};

struct Body {
    raw: Pin<Box<BodyWithBorrowckFacts<'static>>>,
    full: OnceCell<Rc<LoanFlow>>,
    mutable: mutability::Uses,
}

#[derive(Default)]
struct Inputs {
    bodies: HashMap<LocalDefId, Body>,
    functions: HashMap<LocalDefId, Function>,
    skipped: HashSet<LocalDefId>,
    #[cfg(test)]
    built: HashMap<LocalDefId, Vec<rustc_span::Span>>,
}

thread_local! { static INPUTS: RefCell<Inputs> = RefCell::new(Inputs::default()); }

fn clear() {
    INPUTS.take();
    budget::restart();
    mutability::clear();
}

pub(crate) struct SessionGuard;
impl Drop for SessionGuard {
    fn drop(&mut self) {
        clear()
    }
}

#[cfg(test)]
pub(crate) fn session_counts() -> (usize, usize) {
    INPUTS.with_borrow(|s| (s.bodies.len(), s.built.len()))
}

#[cfg(test)]
pub(crate) fn record_unreachable_built(def: LocalDefId, spans: Vec<rustc_span::Span>) {
    INPUTS.with_borrow_mut(|s| s.built.insert(def, spans));
}

fn remember<'tcx>(
    tcx: TyCtxt<'tcx>,
    def: LocalDefId,
    mut facts: BodyWithBorrowckFacts<'tcx>,
    caught: &[rustc_span::Span],
) {
    let root = budget::owner(tcx, def);
    let mutable = mutability::record(tcx, &facts.body, caught);
    if let Some(f) = facts.input_facts.as_deref_mut() {
        loan_flow::once(f)
    }
    // SAFETY: pin the allocation, never replace it and expose it only
    // through `facts` with this compiler's lifetime. The session guard
    // clears the registry before this thread can serve another compiler.
    let raw = Box::pin(unsafe {
        std::mem::transmute::<BodyWithBorrowckFacts<'tcx>, BodyWithBorrowckFacts<'static>>(facts)
    });
    INPUTS.with_borrow_mut(|s| {
        s.bodies.entry(def).or_insert_with(|| {
            if let Some(f) = raw.input_facts.as_deref() {
                s.functions.entry(root).or_default().include(f);
            }
            Body {
                raw,
                mutable,
                full: OnceCell::new(),
            }
        });
    });
}

/// Do not ask for the quadratic region input of an unrelated source
/// file when drawing the crate root. A file selected with --file can
/// be any compiled module.
fn options<const ALL: bool>(tcx: TyCtxt<'_>, def: LocalDefId) -> ConsumerOptions {
    let file = |d| {
        tcx.sess
            .source_map()
            .lookup_byte_offset(tcx.def_span(d).source_callsite().lo())
            .sf
            .start_pos
    };
    if ALL || file(def) == file(rustc_hir::def_id::CRATE_DEF_ID) {
        ConsumerOptions::PoloniusInputFacts
    } else {
        ConsumerOptions::RegionInferenceContext
    }
}

fn capture<const ALL: bool>(
    tcx: TyCtxt<'_>,
    def: LocalDefId,
) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'_> {
    let original = rustc_interface::DEFAULT_QUERY_PROVIDERS
        .queries
        .mir_borrowck;
    // Do not submit invalid bodies or custom MIR for a later phase.
    let skip = {
        let b = tcx.mir_promoted(def).0.borrow();
        b.tainted_by_errors.is_some() || b.should_skip()
    };
    if skip {
        INPUTS.with_borrow_mut(|s| s.skipped.insert(def));
        return original(tcx, def);
    }
    let (all, caught) = mutability::observe(|| {
        consumers::get_bodies_with_borrowck_facts(tcx, def, options::<ALL>(tcx, def))
    });
    #[expect(clippy::iter_over_hash_type, reason = "independent entries by body")]
    for (d, f) in all {
        remember(tcx, d, f, &caught)
    }
    // Only the first pass replays the user's actual lint level.
    mutability::observe(|| original(tcx, def)).0
}

pub(crate) fn has_body(tcx: TyCtxt<'_>, def: LocalDefId) -> bool {
    if matches!(
        tcx.def_kind(def),
        rustc_hir::def::DefKind::SyntheticCoroutineBody
    ) || tcx.hir_maybe_body_owned_by(def).is_none()
    {
        return false;
    }
    let root = budget::owner(tcx, def);
    let _ = tcx.mir_borrowck(root);
    INPUTS.with_borrow(|s| !s.skipped.contains(&root))
}

pub(crate) fn captured(def: LocalDefId) -> bool {
    INPUTS.with_borrow(|s| s.bodies.contains_key(&def))
}

pub(crate) fn facts<'tcx>(tcx: TyCtxt<'tcx>, def: LocalDefId) -> &'tcx BodyWithBorrowckFacts<'tcx> {
    if !captured(def) {
        let _ = tcx.mir_borrowck(budget::owner(tcx, def));
    }
    INPUTS.with_borrow(|s| {
        let p: *const BodyWithBorrowckFacts<'static> = &*s.bodies[&def].raw;
        // SAFETY: the allocation from `remember` stays pinned even
        // when more queries insert into the registry. The compiler
        // that owns this thread's registry supplies the lifetime.
        unsafe { &*p.cast::<BodyWithBorrowckFacts<'tcx>>() }
    })
}

pub(crate) fn uses_mut(body: &mir::Body<'_>, local: Local) -> Option<bool> {
    let def = body.source.def_id().expect_local();
    INPUTS.with_borrow(|s| s.bodies.get(&def)?.mutable.get(&local).copied())
}

/// Altering even one use or one drop changes liveness. Only the exact
/// input recorded for this body can share the corresponding solve.
pub(crate) fn full_polonius(def: DefId, input: &PoloniusInput) -> Rc<LoanFlow> {
    let solve = || Rc::new(loan_flow::solve(input));
    INPUTS.with_borrow(|s| {
        let original = def.as_local().and_then(|d| s.bodies.get(&d)).filter(|b| {
            b.raw
                .input_facts
                .as_deref()
                .is_some_and(|f| std::ptr::eq(f, input))
        });
        original.map_or_else(solve, |b| Rc::clone(b.full.get_or_init(solve)))
    })
}

pub(crate) fn leave_out(tcx: TyCtxt<'_>, def: LocalDefId, why: WhyLeftOut) -> bool {
    let root = budget::owner(tcx, def);
    INPUTS.with_borrow_mut(|s| s.functions.entry(root).or_default().omit(why))
}

pub(crate) fn left_out(tcx: TyCtxt<'_>, def: LocalDefId) -> Option<WhyLeftOut> {
    let root = budget::owner(tcx, def);
    omission(tcx, root)
}

/// The same owner determines both whether the function fits and which
/// function pays for the work of a closure inside it.
pub(crate) fn begin(tcx: TyCtxt<'_>, def: LocalDefId) -> Option<WhyLeftOut> {
    let root = budget::owner(tcx, def);
    budget::start(def, root);
    omission(tcx, root)
}

fn omission(tcx: TyCtxt<'_>, root: LocalDefId) -> Option<WhyLeftOut> {
    let _ = tcx.mir_borrowck(root);
    INPUTS.with_borrow(|s| s.functions.get(&root).and_then(Function::reason))
}

pub(crate) fn install<const ALL: bool>(_: &Session, providers: &mut Providers) {
    clear();
    providers.queries.mir_borrowck = capture::<ALL>;
    // The session isolation test populates both compiler caches.
    #[cfg(test)]
    {
        // (The code no edge reaches, from MIR as built: `mir_built`'s
        // `SimplifyCfg` removes it before the borrow checker sees the body.)
        providers.hooks.build_mir_inner_impl = |tcx, def| {
            let built = (rustc_interface::DEFAULT_QUERY_PROVIDERS
                .hooks
                .build_mir_inner_impl)(tcx, def);
            let live = rustc_middle::mir::traversal::reachable_as_bitset(&built);
            let spans = built
                .basic_blocks
                .iter_enumerated()
                .filter(|(bb, _)| !live.contains(*bb))
                .flat_map(|(_, data)| {
                    data.statements
                        .iter()
                        .map(|s| s.source_info.span)
                        .chain(data.terminator.iter().map(|t| t.source_info.span))
                })
                .collect();
            record_unreachable_built(def, spans);
            built
        };
    }
    // While the lint `tail_expr_drop_order` is on (`#![deny(..)]` in the
    // crate, before edition 2024), MIR carries a `BackwardIncompatibleDropHint`
    // for it, on which rustc's own Polonius fact generation panics. Without
    // the lint there is no such statement; nothing else in MIR changes.
    providers.queries.lints_that_dont_need_to_run = |tcx, ()| {
        let mut lints = (rustc_interface::DEFAULT_QUERY_PROVIDERS
            .queries
            .lints_that_dont_need_to_run)(tcx, ());
        lints.insert(rustc_session::lint::LintId::of(
            rustc_session::lint::builtin::TAIL_EXPR_DROP_ORDER,
        ));
        lints
    };
    providers.queries.shallow_lint_levels_on = |tcx, owner| {
        mutability::levels(
            owner,
            (rustc_interface::DEFAULT_QUERY_PROVIDERS
                .queries
                .shallow_lint_levels_on)(tcx, owner),
        )
    };
    providers.queries.adt_drop_tys = |tcx, def_id| {
        if is_platform_sync(tcx, def_id) {
            return Ok(ty::List::empty());
        }
        (rustc_interface::DEFAULT_QUERY_PROVIDERS
            .queries
            .adt_drop_tys)(tcx, def_id)
    };
    providers.queries.adt_significant_drop_tys = |tcx, def_id| {
        if is_platform_sync(tcx, def_id) {
            return Ok(ty::List::empty());
        }
        (rustc_interface::DEFAULT_QUERY_PROVIDERS
            .queries
            .adt_significant_drop_tys)(tcx, def_id)
    };
}

/// `def_id` is defined in std's platform synchronization layer
/// (`std::sys::sync::...`), whose drop glue differs between hosts.
fn is_platform_sync(tcx: TyCtxt<'_>, def_id: DefId) -> bool {
    if def_id.is_local() || tcx.crate_name(def_id.krate).as_str() != "std" {
        return false;
    }
    let path = tcx.def_path(def_id);
    let mut names = path.data.iter().filter_map(|d| d.data.get_opt_name());
    matches!((names.next(), names.next()), (Some(a), Some(b)) if a.as_str() == "sys" && b.as_str() == "sync")
}
