//! Consumers come from HIR parents. Look through expansions only
//! when a compiler identity relates them to the written envelope.
use super::*;
use crate::steps::audit::choices;
use rustc_span::{ExpnId, Symbol};
use Notice::*;

impl Index<'_, '_> {
    pub(super) fn enclosing(&mut self, site: Span, outer: &hir::Expr<'_>, child: hir::HirId) {
        if matches!(outer.kind, E::Binary(..) | E::AssignOp(..))
            && self.types.type_dependent_def_id(outer.hir_id).is_some()
        {
            return;
        }
        match outer.kind {
            E::Match(t, _, hir::MatchSource::Normal | hir::MatchSource::Postfix) | E::If(t, ..)
                if t.hir_id == child =>
            {
                self.add(TestChoice, site)
            }
            E::AssignOp(_, _, v)
                if !matches!(
                    v.kind,
                    E::If(..)
                        | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix)
                ) =>
            {
                self.add(CalculationChoice, site)
            }
            E::Binary(..) | E::Unary(hir::UnOp::Neg | hir::UnOp::Not, _) => {
                self.add(CalculationChoice, site)
            }
            E::Struct(_, fields, _) if fields.iter().any(|f| f.hir_id == child) => {
                self.add(FieldChoice, site)
            }
            E::Tup(_) => self.add(FieldChoice, site),
            E::Assign(_, rhs, _) if rhs.hir_id == child => {
                if let Node::LetStmt(l) = self.tcx.parent_hir_node(outer.hir_id) {
                    if l.init.is_some_and(|v| v.hir_id == outer.hir_id) {
                        self.add(AssignmentValue, site)
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn expression(&mut self, e: &hir::Expr<'_>) {
        match e.kind {
            E::AssignOp(..) if self.types.type_dependent_def_id(e.hir_id).is_some() => (),
            E::Assign(_, v, _) | E::AssignOp(_, _, v) => {
                if let E::Block(b, None) = v.kind {
                    if !b.span.from_expansion()
                        && (self.at)(b.span)
                            .and_then(|s| fragment(self.file, s))
                            .is_some_and(|t| {
                                t.strip_prefix('{')
                                    .and_then(|s| s.strip_suffix('}'))
                                    .is_some()
                            })
                    {
                        self.add(BlockAssignment, v.span)
                    }
                }
            }
            E::Call(f, _) if choices::drop_call(self.tcx, self.types, self.file, self.at, f) => {
                self.add(DropCall, f.span)
            }
            _ => {}
        }
    }

    pub(super) fn expansion(&mut self, e: &hir::Expr<'_>) {
        if self.types.expr_ty(e).is_never() {
            let mut span = e.span;
            while !span.ctxt().is_root() {
                let here = span.ctxt().outer_expn_data();
                span = here.call_site;
                if here.parent == ExpnId::root()
                    && here.macro_def_id.is_some_and(|d| {
                        !d.is_local()
                            && self
                                .tcx
                                .get_diagnostic_item(Symbol::intern("unreachable_macro"))
                                == Some(d)
                    })
                {
                    self.add(Unreachable, span)
                }
            }
        }
    }
}
