//! Walk-free syntax-context annotations and body notes derived directly from
//! `tcx`, HIR, MIR, borrowck facts, and [`BodyModel`].
//!
//! Replaces the 2.x walk's `SingleBody::annotations` channel (`annotations.rs`).
//! Every teaching clause ingredient (implicit borrows, deep derefs, call
//! signature ties, `for`-loop heads, `?`-operator moves, `break` alternatives,
//! constructor copies, carried struct fields, macro/callee names, and body
//! notes) is computed here without running `ExprVisitor`.

use rustc_span::{
    hygiene::{ExpnKind, MacroKind},
    Span,
};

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

