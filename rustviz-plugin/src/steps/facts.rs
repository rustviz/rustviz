//! Restrict the request for additional compiler output. The
//! ordinary borrow check runs in both cases, with its own lints.
use super::{audit, LocalDefId, Span, TyCtxt};
use rustc_middle::{mir::StatementKind, util::Providers};
use rustc_session::Session;
use std::{cell::RefCell, collections::HashMap};

struct Hint {
    at: Span,
    evidence: Option<audit::DropHint>,
}

thread_local! {
    // The same lifetime as rustc_utils' cache for these queries.
    // No borrowed compiler object survives this query.
    static HINTS: RefCell<HashMap<LocalDefId,Hint>> = RefCell::default();
}

pub(crate) fn override_queries(_: &Session, providers: &mut Providers) {
    super::loops::compiler::construction::observe(providers);
    providers.queries.mir_borrowck = collect;
    providers.queries.check_expectations = finish_lints;
}

// On this pin, producing code asks for these checks on every
// nontrivial body. A metadata build can leave them to later queries.
// A private copy for checking a particular drawing must never be
// what decides whether rustc diagnoses the original program.
//
// Run before rustc judges lint expectations. An expected arithmetic
// overflow should fulfill its expectation even in an omitted body.
fn finish_lints(tcx: TyCtxt<'_>, filter: Option<rustc_span::Symbol>) {
    if !tcx.sess.opts.output_types.should_codegen() {
        for id in tcx.hir_body_owners() {
            if !tcx.is_trivial_const(id) {
                tcx.ensure_ok().mir_drops_elaborated_and_const_checked(id);
            }
        }
    }
    let mut standard = rustc_middle::query::Providers::default();
    rustc_lint::provide(&mut standard);
    (standard.check_expectations)(tcx, filter)
}

fn collect(
    tcx: TyCtxt<'_>,
    root: LocalDefId,
) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'_> {
    // The fact consumer processes a type-check root together with
    // its nested bodies. Inspect exactly these bodies before their
    // MIR is taken. On this pin the invalidation pass declares a
    // compatibility hint impossible even on pre-2024 MIR.
    let hint = tcx
        .nested_bodies_within(root)
        .iter()
        .chain(std::iter::once(root))
        .find_map(|id| {
            let body = tcx.mir_promoted(id).0.borrow();
            body.basic_blocks
                .iter()
                .flat_map(|b| &b.statements)
                .find_map(|s| {
                    matches!(s.kind, StatementKind::BackwardIncompatibleDropHint { .. }).then(
                        || Hint {
                            at: s.source_info.span,
                            evidence: audit::DropHint::capture(id, s),
                        },
                    )
                })
        });
    let skip = hint.is_some();
    HINTS.with_borrow_mut(|h| match hint {
        Some(why) => h.insert(root, why),
        None => h.remove(&root),
    });
    checker(tcx.sess, skip)(tcx, root)
}

// Do not keep a second provider table on the query stack while
// checking a body, which can in turn demand other bodies.
type Borrowck =
    for<'a> fn(TyCtxt<'a>, LocalDefId) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'a>;

fn checker(session: &Session, has_hint: bool) -> Borrowck {
    let mut providers = Providers::default();
    if has_hint {
        rustc_borrowck::provide(&mut providers.queries);
    } else {
        rustc_utils::mir::borrowck_facts::override_queries(session, &mut providers);
    }
    providers.queries.mir_borrowck
}

pub(super) fn drop_hint(tcx: TyCtxt<'_>, id: LocalDefId) -> Option<Span> {
    let root = tcx.typeck_root_def_id_local(id);
    let _ = tcx.mir_borrowck(root);
    HINTS.with_borrow(|h| h.get(&root).map(|hint| hint.at))
}

pub(super) fn evidence(root: LocalDefId) -> Option<audit::DropHint> {
    HINTS.with_borrow(|h| h.get(&root).and_then(|hint| hint.evidence))
}
