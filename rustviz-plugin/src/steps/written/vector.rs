//! A vector spelled as an empty list. Verify both the written
//! invocation and the actual generated zero-input call.
use super::*;
use crate::steps::{expansion::Tokens, history::Constructor, vectors};

// The pinned standard macro has three arms. Once the body is
// nonempty the repetition arm has exactly one top-level semicolon.
// A block in a list can contain any number of semicolons.
fn element_list(tokens: &Tokens) -> bool {
    let mut depth = 0usize;
    for (kind, _) in &tokens.body {
        match kind {
            K::OpenParen | K::OpenBrace | K::OpenBracket => depth += 1,
            K::CloseParen | K::CloseBrace | K::CloseBracket if depth > 0 => depth -= 1,
            K::Semi if depth == 0 => return false,
            _ => {}
        }
    }
    true
}

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn vector(&mut self, e: &hir::Expr<'tcx>, inv: vectors::Invocation) -> Check<Expr> {
        let tokens = Tokens::read(self.file, inv.span)?;
        if !self.bangs.remove(&tokens.bang) {
            return Err((Expansion, inv.span));
        }
        if !tokens.body.is_empty() {
            // In particular vec![s; 0] has no elements. Reserve the
            // specific notice for the comma-separated list form.
            let spelled = matches!(self.file.snippet(tokens.name), "vec" | "r#vec");
            let reason = if spelled && element_list(&tokens) {
                VectorElements
            } else {
                Expansion
            };
            return Err((reason, inv.span));
        }
        let (id, f, args) = self.generated_call(e)?;
        if f.span.ctxt().outer_expn() != inv.id
            || !vectors::is_new(self.cx, id)
            || !args.is_empty()
            || !self.types.expr_adjustments(e).is_empty()
            || !self.types.expr_adjustments(f).is_empty()
        {
            return Err((Call, inv.span));
        }
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            self.types.expr_ty(e),
            inv.span,
        )?;
        self.container(e, f, args, id)?;
        let site = self.file.written(inv.span)?;
        *self.transfers.entry(site.last).or_default() += 1;
        Ok(Expr {
            site,
            ungrouped: site,
            ty,
            form: Form::Build {
                shape: Shape {
                    head: tokens.path,
                    constructor: Constructor::EmptyVector,
                },
                fields: Vec::new(),
            },
        })
    }
}
