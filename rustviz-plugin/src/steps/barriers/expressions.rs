//! The enclosing tests, operands and standard invocations matter
//! even when the membership walk stopped at a type further out.
use super::*;
use crate::steps::{expansion, formatting, vectors, written};
use rustc_lexer::{LiteralKind, TokenKind as K};
use rustc_span::{ExpnId, Symbol};
use Notice::*;

#[derive(Default)]
pub(super) struct Nesting {
    pub(super) inside: Option<Notice>,
    pub(super) assignment: HashSet<hir::HirId>,
    tests: HashSet<hir::HirId>,
    prefix: HashSet<hir::HirId>,
}

impl Nesting {
    pub(super) fn enter(&mut self, why: Notice) {
        self.inside = Some(self.inside.map_or(why, |old| old.min(why)));
    }
    fn test(&mut self, t: &hir::Expr<'_>, conditional: bool) {
        self.tests.insert(t.hir_id);
        if conditional {
            let mut e = t;
            while let E::Unary(hir::UnOp::Not, inner) = e.kind {
                self.prefix.insert(e.hir_id);
                e = inner;
            }
        }
    }
}

impl Search<'_, '_> {
    pub(super) fn nest(&mut self, e: &hir::Expr<'_>) {
        use crate::steps::roles::Role;
        // Keep the restriction throughout the child, including
        // statements inside a block. The destination of an
        // assignment is a different child from the value stored.
        if let Some(edge) = self.positions.edges.get(&e.hir_id) {
            let parent = self.tcx.parent_hir_node(e.hir_id);
            match (edge.role, parent) {
                (Role::Field, hir::Node::ExprField(field)) => {
                    if matches!(self.tcx.parent_hir_node(field.hir_id), hir::Node::Expr(p) if !p.span.from_expansion())
                    {
                        self.nesting.enter(FieldChoice);
                    }
                }
                (Role::Tuple(_), hir::Node::Expr(p)) if !p.span.from_expansion() => {
                    self.nesting.enter(FieldChoice)
                }

                _ => {}
            }
        }
        if self.nesting.assignment.remove(&e.hir_id) {
            self.nesting.enter(AssignmentValue)
        }
        if self.nesting.tests.remove(&e.hir_id) {
            self.nesting.enter(TestChoice)
        }
        if e.span.from_expansion() {
            return;
        }
        match e.kind {
            E::Loop(control, _, hir::LoopSource::While, _) => {
                if let Some(hir::Expr {
                    kind: E::If(test, ..),
                    ..
                }) = control.expr
                {
                    self.nesting.test(test, true);
                }
            }
            E::If(t, ..) | E::Match(t, _, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
                if let Some(reason) = self.nesting.inside {
                    self.record(e.span, reason)
                }
                self.nesting.test(t, matches!(e.kind, E::If(..)));
            }
            E::Unary(hir::UnOp::Not, _) if !self.nesting.prefix.remove(&e.hir_id) => {
                self.record(e.span, NotPosition)
            }
            E::Unary(hir::UnOp::Neg, _) => self.nesting.enter(CalculationChoice),
            E::Binary(op, l, r) => {
                self.nesting.enter(CalculationChoice);
                use hir::BinOpKind::*;
                let text = |x: &hir::Expr<'_>| {
                    let t = self.types.expr_ty(x).peel_refs();
                    t.is_str()
                        || matches!(t.kind(), ty::Adt(adt, _) if self.tcx.is_lang_item(adt.did(),hir::LangItem::String))
                };
                if matches!(op.node, Eq | Ne | Lt | Le | Gt | Ge)
                    && self.types.type_dependent_def_id(e.hir_id).is_some()
                    && text(l)
                    && text(r)
                {
                    self.record(e.span, StringComparison)
                }
            }
            E::Assign(_, rhs, _) | E::AssignOp(_, _, rhs) => {
                // In a compound update the whole right operand can
                // supply its chosen number before the target read.
                if matches!(e.kind, E::AssignOp(..))
                    && !matches!(
                        rhs.kind,
                        E::If(..)
                            | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix)
                    )
                {
                    self.nesting.enter(CalculationChoice)
                }
                if let E::Block(b, None) = rhs.kind {
                    if self.file.written(b.span).is_ok_and(|s| {
                        let t = self.file.snippet(s);
                        t.starts_with('{') && t.ends_with('}')
                    }) {
                        self.record(rhs.span, BlockAssignment)
                    }
                }
            }
            E::MethodCall(name, ..)
                if name.ident.as_str() == "is_empty"
                    && self
                        .types
                        .type_dependent_def_id(e.hir_id)
                        .is_some_and(|d| !d.is_local()) =>
            {
                self.record(name.ident.span, EmptyTest)
            }
            E::Call(f, _) => {
                if let E::Path(ref q) = f.kind {
                    if let Res::Def(DefKind::Fn, d) = self.types.qpath_res(q, f.hir_id) {
                        if written::standard_drop(self.tcx, q, d) {
                            self.record(f.span, DropCall)
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn expansion(&mut self, e: &hir::Expr<'_>) {
        let at = e.span;
        if let Some(d) = at.source_callee() {
            if d.parent == ExpnId::root()
                && d.macro_def_id.is_some_and(|id| {
                    !id.is_local()
                        && self
                            .tcx
                            .is_diagnostic_item(Symbol::intern("unreachable_macro"), id)
                })
                && self.types.expr_ty(e).is_never()
            {
                self.record(d.call_site, Unreachable)
            }
        }
        if !self.expanded.insert(at.ctxt().outer_expn()) {
            return;
        }
        let Ok(inv) = expansion::Invocation::read(self.tcx, at) else {
            return;
        };
        let span = inv.span();
        let Ok(tokens) = expansion::Tokens::read(self.file, span) else {
            return;
        };
        match inv {
            expansion::Invocation::Vector(_) => match vectors::contents(self.file, &tokens) {
                Some(vectors::Contents::List) => self.record(span, VectorElements),
                Some(vectors::Contents::Repeat) => self.record(span, VectorRepeat),
                None => {}
            },
            expansion::Invocation::Format(_) => {
                let [(
                    K::Literal {
                        kind: LiteralKind::Str { .. } | LiteralKind::RawStr { .. },
                        ..
                    },
                    _,
                ), rest @ ..] = tokens.body.as_slice()
                else {
                    return;
                };
                if formatting::Tokens::names(self.file, rest).is_none_or(|names| {
                    names
                        .iter()
                        .any(|&s| matches!(self.file.snippet(s), "true" | "false"))
                }) {
                    self.record(span, FormatArgument);
                }
            }
        }
    }
}
