//! A direct invocation has a resolved definition and a written
//! envelope. Both readers account for the bang of each envelope.
use super::{formatting, vectors, Check, File, Reason::Expansion, Site, Span, TyCtxt};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::BytePos;

// A vector has complete expressions at the boundary of its
// generated array or as arguments of from_elem. This traversal is
// only for lexical visitors, which have no interest in the box.
// A formatting invocation re-enters written producers under the tuple. Keep all
// generated bindings, calls and blocks out of the lexical visitors.
// The two readers separately establish which operands are legal.
pub(super) fn visit_written_inputs<'tcx>(
    outer: &'tcx hir::Expr<'tcx>,
    visitor: &mut impl Visitor<'tcx, Result = ()>,
) {
    if let Some(input) = assertion_input(outer) {
        visitor.visit_expr(input);
        return;
    }
    if let E::Call(_, args) = outer.kind {
        let inputs = match args {
            [hir::Expr {
                kind:
                    E::Call(
                        _,
                        [_, hir::Expr {
                            kind: E::Array(items),
                            ..
                        }],
                    ),
                ..
            }] => Some(*items),
            [_, _] => Some(args),
            _ => None,
        };
        if let Some(inputs) = inputs {
            for input in inputs {
                visitor.visit_expr(input);
            }
            return;
        }
    }
    struct Roots<'a, V>(&'a mut V);
    impl<'tcx, V: Visitor<'tcx, Result = ()>> Visitor<'tcx> for Roots<'_, V> {
        fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
            if e.span.from_expansion() {
                // A direct macro operand has an expanded root of
                // its own, even though its invocation was written.
                if let E::AddrOf(_, _, arg) = e.kind {
                    if arg.span.from_expansion()
                        && !arg.span.ctxt().outer_expn_data().call_site.from_expansion()
                        && matches!(arg.kind, E::Call(..))
                    {
                        self.0.visit_expr(arg);
                        return;
                    }
                }
                intravisit::walk_expr(self, e);
            } else if matches!(
                e.kind,
                E::Call(..)
                    | E::If(..)
                    | E::Match(..)
                    | E::Block(_, None)
                    | E::Path(..)
                    | E::Lit(_)
                    | E::MethodCall(..)
                    | E::Binary(..)
                    | E::AddrOf(..)
                    | E::Index(..)
                    | E::Unary(hir::UnOp::Neg | hir::UnOp::Not, _)
                    | E::Tup(..)
                    | E::Struct(..)
            ) {
                self.0.visit_expr(e);
            }
        }

        fn visit_ty(&mut self, _: &'tcx hir::Ty<'tcx, hir::AmbigArg>) {}
        fn visit_path(&mut self, _: &hir::Path<'tcx>, _: hir::HirId) {}
    }
    intravisit::walk_expr(&mut Roots(visitor), outer);
}

#[derive(Clone, Copy)]
pub(super) struct Comparison {
    pub def: hir::def_id::DefId,
    pub span: Span,
    pub equal: bool,
}

impl Comparison {
    fn read(tcx: TyCtxt<'_>, at: Span) -> Option<Self> {
        let data = at.ctxt().outer_expn_data();
        let def = data.macro_def_id?;
        if def.is_local()
            || tcx.crate_name(def.krate).as_str() != "core"
            || data.call_site.from_expansion()
            || !vectors::written_parent(tcx, data.parent)
        {
            return None;
        }
        let equal = match tcx.get_diagnostic_name(def)?.as_str() {
            "assert_eq_macro" => true,
            "assert_ne_macro" => false,
            _ => return None,
        };
        Some(Self {
            def,
            span: data.call_site,
            equal,
        })
    }
}

// The compiler supplies the negation and the failure arm. Give
// lexical visitors the original condition, including any written !.
pub(super) fn assertion_input<'tcx>(outer: &hir::Expr<'tcx>) -> Option<&'tcx hir::Expr<'tcx>> {
    let E::If(test, _, None) = outer.kind else {
        return None;
    };
    let E::Unary(hir::UnOp::Not, input) = test.kind else {
        return None;
    };
    (outer.span.from_expansion()
        && test.span.ctxt() == outer.span.ctxt()
        && !input.span.from_expansion())
    .then_some(input)
}

pub(super) fn assertion(tcx: TyCtxt<'_>, span: Span) -> Option<Span> {
    let data = span.ctxt().outer_expn_data();
    let def = data.macro_def_id?;
    (!def.is_local()
        && tcx.crate_name(def.krate).as_str() == "core"
        && tcx.is_diagnostic_item(rustc_span::Symbol::intern("assert_macro"), def)
        && !data.call_site.from_expansion()
        && vectors::written_parent(tcx, data.parent))
    .then_some(data.call_site)
}

pub(super) enum Invocation {
    Check(Span),
    Comparison(Comparison),
    Format(formatting::Invocation),
    Vector(vectors::Invocation),
}

impl Invocation {
    pub fn read(tcx: TyCtxt<'_>, span: Span) -> Check<Self> {
        if let Some(site) = assertion(tcx, span) {
            Ok(Self::Check(site))
        } else if let Some(c) = Comparison::read(tcx, span) {
            Ok(Self::Comparison(c))
        } else if let Some(v) = vectors::Invocation::read(tcx, span)? {
            Ok(Self::Vector(v))
        } else {
            formatting::Invocation::read(tcx, span).map(Self::Format)
        }
    }

    pub fn span(&self) -> Span {
        match self {
            Self::Comparison(c) => c.span,
            Self::Check(span) => *span,
            Self::Format(f) => f.span,
            Self::Vector(v) => v.span,
        }
    }
}

pub(super) struct Tokens {
    pub path: Site,
    pub bang: BytePos,
    pub body: Vec<(K, Span)>,
}

impl Tokens {
    pub fn read(file: &File, span: Span) -> Check<Self> {
        let range = file.written(span)?;
        let mut at = span.lo();
        let mut words = Vec::new();
        for t in tokenize(file.snippet(range), FrontmatterAllowed::No) {
            let start = at;
            at = at + BytePos(t.len);
            if !matches!(
                t.kind,
                K::Whitespace
                    | K::LineComment { doc_style: None }
                    | K::BlockComment {
                        doc_style: None,
                        ..
                    }
            ) {
                words.push((t.kind, span.with_lo(start).with_hi(at)));
            }
        }
        let error = (Expansion, span);
        let i = words.iter().position(|(k, _)| *k == K::Bang).ok_or(error)?;
        let (path, tail) = words.split_at(i);
        if !matches!(path.last(), Some((K::Ident | K::RawIdent, _)))
            || path
                .iter()
                .any(|(k, _)| !matches!(k, K::Ident | K::RawIdent | K::Colon))
        {
            return Err(error);
        }
        let [(_, bang), (open, _), .., (close, _)] = tail else {
            return Err(error);
        };
        if !matches!(
            (open, close),
            (K::OpenParen, K::CloseParen)
                | (K::OpenBrace, K::CloseBrace)
                | (K::OpenBracket, K::CloseBracket)
        ) {
            return Err(error);
        }
        let path = file.written(path[0].1.to(*bang))?;
        let bang = bang.lo();
        words.pop();
        words.drain(..i + 2);
        Ok(Self {
            path,
            bang,
            body: words,
        })
    }
}
