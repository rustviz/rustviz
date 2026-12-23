//! RustViz 3 fact layer: what is true about each place on each source
//! row, from rustc's MIR and borrow-check facts only.
//!
//! Per body (fns, methods, closures), one pass computes:
//!
//! - ownership state per column (variable, field path, Box payload):
//!   owns / moved / maybe-moved / partly moved / unassigned
//!   (`MaybeInitializedPlaces`, `MaybeUninitializedPlaces`,
//!   `EverInitializedPlaces`);
//! - lent state per column: the loans in scope (NLL `Borrows`, the
//!   dataflow rustc's borrowck checks) whose place conflicts with the
//!   column's (rustc's own `places_conflict`), so a loan of `v[_]`, `*b`
//!   or `(o as Some).0` restricts `v`, `b`, `o`;
//! - events: init / reassign, move, copy, borrow (lender → holder, kind,
//!   two-phase, reborrow "through", macro argument), borrow end per CFG
//!   edge, re-point, drop (definite / drop flag / rest / nothing, early
//!   exits), scope end, temporary drop (lifetime-extended or not).
//!
//! Locations become rows through the row model (`rows.rs`). The HIR is
//! used for names (the 2.x column names) and to recognise early exits.
//!
//! The facts are computed on every run and feed the state table
//! (`table.rs`). `RV3_FACTS=1` also adds them to the plugin's JSON output
//! (`facts`); any other non-empty value (other than `0`) is a file to
//! write them to as well.

mod body;
pub(crate) use body::{drop_input};
pub(crate) mod availability;
pub mod claims;
pub(crate) mod semantics;
pub(crate) mod selection;
mod borrow_spelling;
mod control;
pub(crate) mod draw_model;
pub(crate) mod effects;
pub(crate) mod exec;
pub(crate) mod exits;
pub(crate) mod loops;
pub(crate) mod permission;
pub(crate) mod flow;
pub(crate) mod graph_lines;
pub(crate) mod left;
pub(crate) mod marks;
pub use control::SourceArm;
pub(crate) use control::{enclosing_arms, guarded_arm_attempt, iterator_exhaustion, location_arms};
pub(crate) mod call_relationships;
mod call_stores;
pub(crate) mod call_wording;
mod holder_path;
mod iterators;
pub(crate) mod legs;
pub(crate) mod liveness;
pub(crate) mod notes;
pub(crate) mod nll_uses;
pub(crate) mod place_wording;
pub(crate) mod places;
pub(crate) mod repoints;
pub(crate) mod slot_writes;
mod direct_holders;
pub(crate) mod graph;
mod rows;
mod runtime;
pub mod schema;
pub(crate) mod shared;
pub mod table;
pub(crate) mod value_flow;
pub(crate) mod teaching;
pub(crate) mod syntax_notes;
pub(crate) mod type_parts;

use rustc_hir::def::DefKind;
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
pub use schema::*;
pub(crate) use body::{callee_divergence, Divergence, loop_enters_pattern, reference_argument_source, resolve_temp_deref, component_dests, ComponentDest};

pub(crate) fn is_vec_expansion(tcx: TyCtxt<'_>, expansion: rustc_span::hygiene::ExpnId) -> bool {
    expansion.expn_data().macro_def_id.is_some_and(|id| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_macro"), id))
}

/// `RV3_FACTS` is set (and not `0`).
pub fn enabled() -> bool {
    std::env::var_os("RV3_FACTS").is_some_and(|v| !v.is_empty() && v != "0")
}

/// A written static item owns the result of its own initializer. The
/// address temporaries in methods that refer to it have other owners.
pub(crate) fn declared_static(tcx: TyCtxt<'_>, d: rustc_span::def_id::LocalDefId) -> Option<rustc_span::Ident> {
    if !matches!(tcx.def_kind(d), DefKind::Static { nested: false, .. }) ||
        tcx.def_span(d).from_expansion() {
        return None;
    }
    let node = tcx.hir_node_by_def_id(d);
    let name = node.ident()?;
    (matches!(node, rustc_hir::Node::Item(_)) && !name.span.from_expansion()).then_some(name)
}

/// The fn, method and closure bodies in the visualized file the fact
/// layer covers, in source order (a closure after the body it is in).
/// The drawing (`plugin.rs`) draws the same bodies, minus closures.
pub fn body_owners(tcx: TyCtxt<'_>, in_target: &dyn Fn(Span) -> bool) -> Vec<rustc_span::def_id::LocalDefId> {
    let mut owners = written_bodies(tcx, in_target);
    owners.retain(|d| crate::portable::left_out(tcx, *d).is_none());
    owners
}

/// `body_owners` and the functions left out of the page (`portable::left_out`).
pub(crate) fn written_bodies(tcx: TyCtxt<'_>, in_target: &dyn Fn(Span) -> bool) -> Vec<rustc_span::def_id::LocalDefId> {
    let mut owners: Vec<_> = tcx
        .hir_body_owners()
        .filter(|d| crate::portable::has_body(tcx, *d))
        .filter(|d| matches!(tcx.def_kind(*d), DefKind::Fn | DefKind::AssocFn | DefKind::Closure) ||
            declared_static(tcx, *d).is_some() ||
            matches!(tcx.def_kind(*d),DefKind::Const{..}|DefKind::AssocConst{..}|DefKind::Static{..}) &&
                crate::portable::get_body_with_borrowck_facts(tcx,*d).body.local_decls.iter().any(|decl|
                    decl.is_user_variable() && !decl.source_info.span.from_expansion()))
        .filter(|d| {
            let sp = tcx.def_span(*d);
            !sp.from_expansion() && in_target(sp)
        })
        .collect();
    owners.sort_by_key(|d| {
        let sp = tcx.def_span(*d);
        (tcx.is_closure_like(d.to_def_id()), sp.lo())
    });
    owners
}

/// The functions a macro of this crate writes (`macro_rules! make { () => { fn f() {} } }`),
/// with the place of its call. They get no place on the page: their code stands in
/// the macro. (A function handed to a macro is the reader's own.)
pub(crate) fn written_by_a_macro(tcx: TyCtxt<'_>, in_target: &dyn Fn(Span) -> bool) -> Vec<(rustc_span::def_id::LocalDefId, Span)> {
    let own = |s: Span| s.macro_backtrace().any(|m| matches!(m.kind, rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, _)) && m.macro_def_id.is_some_and(|d| d.is_local()));
    let mut all: Vec<_> = tcx.hir_body_owners().filter(|d| matches!(tcx.def_kind(*d), DefKind::Fn | DefKind::AssocFn))
        .map(|d| (d, tcx.def_span(d))).filter(|(_, s)| own(*s)).map(|(d, s)| (d, s.source_callsite())).filter(|(_, s)| in_target(*s)).collect();
    all.sort_by_key(|(_, s)| s.lo());
    all
}

/// Whether a function the reader wrote declares a variable through a macro
/// of its own crate (`macro_rules! make { () => { let x = 0; } }`). Such a
/// variable gets no column (`places::Names`), nor does one a library macro
/// makes for itself (`dbg!`), which is nobody's business here.
pub(crate) fn has_macro_made_variable(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> bool {
    use rustc_hir::intravisit::{self, Visitor};
    struct Made(bool);
    impl<'tcx> Visitor<'tcx> for Made {
        fn visit_pat(&mut self, p: &'tcx rustc_hir::Pat<'tcx>) {
            // (The name of a variable rustc adds, `val` of a `?`, was never
            // written anywhere: its span is a dummy.)
            self.0 |= matches!(p.kind, rustc_hir::PatKind::Binding(_, _, name, _) if !name.span.is_dummy())
                && p.span.from_expansion() && p.span.desugaring_kind().is_none()
                && p.span.ctxt().outer_expn_data().macro_def_id.is_some_and(|m| m.is_local());
            intravisit::walk_pat(self, p);
        }
    }
    let mut made = Made(false);
    made.visit_body(tcx.hir_body_owned_by(def_id));
    made.0
}

/// Whether `def_id` is async code, or a closure in it: the body of an
/// `async` block, closure or fn, or the async fn itself, whose own body
/// only moves its parameters into the future. A fn item in async code is
/// an ordinary fn. V2 draws none of the inside (README.md); what an
/// `async` block captures is the business of the body it is written in.
pub(crate) fn in_async(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> bool {
    let mut d = def_id.to_def_id();
    while tcx.is_closure_like(d) {
        let Some(rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Closure(c), .. })) = tcx.hir_get_if_local(d) else {
            return false;
        };
        if c.kind != rustc_hir::ClosureKind::Closure {
            return true;
        }
        d = tcx.parent(d);
    }
    matches!(tcx.def_kind(d), DefKind::Fn | DefKind::AssocFn) && tcx.asyncness(d).is_async()
}

/// The default drawing inlines directly nested plain closures. V2 also
/// draws closures nested in those. Each frame keeps its own body identity.
pub(crate) fn draws_inline(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> bool {
    let d = def_id.to_def_id();
    if tcx.def_kind(d)==DefKind::Closure {
        if in_async(tcx,def_id) {return false}
        if tcx.opt_parent(d).is_some_and(|parent|tcx.def_kind(parent)==DefKind::Closure){
            return matches!(tcx.hir_node_by_def_id(def_id),rustc_hir::Node::Expr(rustc_hir::Expr{kind:rustc_hir::ExprKind::Closure(c),..})
                if c.kind==rustc_hir::ClosureKind::Closure)
        }
    }
    tcx.def_kind(d) == DefKind::Closure
        && matches!(tcx.hir_node_by_def_id(def_id), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Closure(c), .. })
            if c.kind == rustc_hir::ClosureKind::Closure)
        && tcx.opt_parent(d).is_some_and(|p| matches!(tcx.def_kind(p), DefKind::Fn | DefKind::AssocFn))
}

/// Facts of every body `body_owners` lists. A body the fact layer panics
/// on is recorded in `errors` (the drawing then fails, naming it).
pub fn collect_crate(
    tcx: TyCtxt<'_>,
    in_target: &dyn Fn(Span) -> bool,
    bindings: &crate::expr_visitor_utils::BindingNameCache,
) -> CrateFacts {
    let mut bodies = Vec::new();
    let mut errors = Vec::new();
    for def_id in body_owners(tcx, in_target) {
        let func = tcx.def_path_str(def_id.to_def_id());
        crate::working_on(Some(def_id));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::maybe_fail("facts", &func);
            let bwf = crate::portable::get_body_with_borrowck_facts(tcx, def_id);
            let facts = body::body_facts(tcx, bwf, func.clone(), bindings);
            crate::fact_map::compare(tcx, bwf, &facts);
            facts
        }));
        match r {
            Ok(b) => bodies.push(b),
            // (No failure: the function is left out, `leaving_out_failures`.)
            Err(e) if e.is::<crate::TooLarge>() => std::panic::resume_unwind(e),
            Err(e) => errors.push(crate::BodyFailure::caught(&func, &*e)),
        }
    }
    crate::working_on(None);
    CrateFacts { version: VERSION, bodies, errors }
}

/// Build the envelope before rendering. Write it only after both sidecars have attached.
pub fn dump(facts: &CrateFacts) -> Option<serde_json::Value> {
    if enabled() {
        serde_json::to_value(facts).ok()
    } else {
        Some(serde_json::json!({}))
    }
}
pub(crate) fn write_dump(v: &serde_json::Value) {
    if let Some(path) = std::env::var_os("RV3_FACTS").filter(|p| enabled() && p != "1") {
        let written = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
            .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()));
        if let Err(e) = written {
            eprintln!("rustviz: couldn't write the RV3_FACTS dump to {:?}: {}", path, e);
        }
    }
}

#[cfg(test)]
mod scope_tests;
