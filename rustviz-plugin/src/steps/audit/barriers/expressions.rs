//! Consumers come from HIR parents. Look through expansions only
//! when a compiler identity relates them to the written envelope.
use super::*;
use crate::steps::{audit::choices, lowered::invocation};
use rustc_span::{ExpnId, Symbol};
use Notice::*;

impl Index<'_, '_> {
    pub(super) fn enclosing(&mut self, site: Span, outer: &hir::Expr<'_>, child: hir::HirId) {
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
            E::Binary(..) | E::Unary(hir::UnOp::Neg, _) => self.add(CalculationChoice, site),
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

    fn prefix(&self, e: &hir::Expr<'_>) -> bool {
        let mut value = e.hir_id;
        for (id, node) in self.tcx.hir_parent_iter(value) {
            let Node::Expr(parent) = node else {
                return false;
            };
            match parent.kind {
                E::Unary(hir::UnOp::Not, _) => value = id,
                E::If(test, ..) => return !parent.span.from_expansion() && test.hir_id == value,
                _ => return false,
            }
        }
        false
    }

    pub(super) fn expression(&mut self, e: &hir::Expr<'_>) {
        match e.kind {
            E::Unary(hir::UnOp::Not, _) if !self.prefix(e) => self.add(NotPosition, e.span),
            E::Binary(op, x, y) => {
                if op.node.is_comparison()
                    && self.types.type_dependent_def_id(e.hir_id).is_some()
                    && [x, y].iter().all(|arg| {
                        let mut t = self.types.expr_ty(arg);
                        while let ty::Ref(_, inner, _) = *t.kind() {
                            t = inner
                        }
                        match t.kind() {
                            ty::Str => true,
                            ty::Adt(d, _) => Some(d.did()) == self.tcx.lang_items().string(),
                            _ => false,
                        }
                    })
                {
                    self.add(StringComparison, e.span)
                }
            }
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
        if let Some((kind, at)) = choices::vector(self.tcx, self.types, self.file, self.at, e) {
            self.add(kind, at)
        }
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
        // A generated tuple of addresses supplies the arguments.
        // A nested expression within one such address is insufficient.
        let E::AddrOf(_, _, arg) = e.kind else {
            return;
        };
        let Node::Expr(parent) = self.tcx.parent_hir_node(e.hir_id) else {
            return;
        };
        if !matches!(parent.kind, E::Tup(_))
            || parent.span.ctxt() != e.span.ctxt()
            || arg.span.from_expansion()
            || matches!(
                arg.kind,
                E::Path(..) | E::Field(..) | E::Call(..) | E::MethodCall(..)
            )
        {
            return;
        }
        let args = parent.span.ctxt().outer_expn_data().call_site;
        let nesting = args.ctxt().outer_expn_data();
        if let Ok(inv) = invocation::Invocation::read(self.tcx, nesting.call_site) {
            if inv.arguments(self.tcx, parent.span).is_ok() {
                self.add(FormatArgument, inv.span)
            }
        }
    }
}
