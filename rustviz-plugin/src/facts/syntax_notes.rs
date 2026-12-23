//! Walk-free syntax-context annotations and body notes derived directly from
//! `tcx`, HIR, MIR, borrowck facts, and [`BodyModel`].
//!
//! Replaces the 2.x walk's `SingleBody::annotations` channel (`annotations.rs`).
//! Every teaching clause ingredient (implicit borrows, deep derefs, call
//! signature ties, `for`-loop heads, `?`-operator moves, `break` alternatives,
//! constructor copies, carried struct fields, macro/callee names, and body
//! notes) is computed here without running `ExprVisitor`.


use rustc_hir::{
    self as hir, HirId,
};
use rustc_middle::ty::TyCtxt;
use rustc_span::{
    hygiene::{ExpnKind, MacroKind},
    Span,
};


/// A fact effect's HIR id and its parents up to the enclosing written
/// statement (or body). Macro-expanded statements don't stop the search.
pub(crate) fn effect_ancestors(tcx: TyCtxt<'_>, hir: HirId) -> Vec<HirId> {
    let written_stmt = |id: HirId, node: hir::Node<'_>| {
        matches!(node, hir::Node::Stmt(_) | hir::Node::LetStmt(_))
            && !tcx.hir_span(id).from_expansion()
    };
    let mut out = vec![hir];
    if written_stmt(hir, tcx.hir_node(hir)) {
        return out;
    }
    for (parent, node) in tcx.hir_parent_iter(hir) {
        if parent.owner != hir.owner {
            break;
        }
        out.push(parent);
        if written_stmt(parent, node)
            || matches!(
                node,
                hir::Node::Item(_) | hir::Node::ImplItem(_) | hir::Node::TraitItem(_)
            )
        {
            break;
        }
    }
    out
}

/// Outermost user-written bang macro name (with `!`) that expanded to `span`.
pub(crate) fn user_macro_name(span: Span) -> Option<String> {
    let mut span = span;
    let mut name = None;
    while span.from_expansion() {
        let data = span.ctxt().outer_expn_data();
        if let Some(n) = bang_macro_name(&data.kind) {
            name = Some(format!("{n}!"));
        }
        span = data.call_site;
    }
    name
}

fn bang_macro_name(kind: &ExpnKind) -> Option<String> {
    match kind {
        ExpnKind::Macro(MacroKind::Bang, sym) => {
            Some(sym.as_str().rsplit("::").next().unwrap_or("").to_owned())
        }
        _ => None,
    }
}

