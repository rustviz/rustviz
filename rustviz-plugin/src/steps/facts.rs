//! Restrict the request for additional compiler output. The
//! ordinary borrow check runs in both cases, with its own lints.
use super::{LocalDefId, Span, TyCtxt};
use rustc_middle::{mir::StatementKind, util::Providers};
use rustc_session::Session;
use std::{cell::RefCell, collections::HashMap};

thread_local! {
    // The same lifetime as rustc_utils' cache for these queries.
    // Keep only a location, never a borrowed compiler object.
    static HINTS: RefCell<HashMap<LocalDefId,Span>> = RefCell::default();
}

pub(crate) fn override_queries(_: &Session, providers: &mut Providers) {
    providers.queries.mir_borrowck = collect;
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
                    matches!(s.kind, StatementKind::BackwardIncompatibleDropHint { .. })
                        .then_some(s.source_info.span)
                })
        });
    HINTS.with_borrow_mut(|h| match hint {
        Some(span) => h.insert(root, span),
        None => h.remove(&root),
    });
    checker(tcx.sess, hint.is_some())(tcx, root)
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
    HINTS.with_borrow(|h| h.get(&root).copied())
}
