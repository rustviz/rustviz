//! The enclosing tests, operands and standard invocations matter
//! even when the membership walk stopped at a type further out.
use super::*;
use crate::steps::written;
use rustc_span::{ExpnId, Symbol};
use Notice::*;

#[derive(Default)]
pub(super) struct Nesting {
    pub(super) inside: Option<Notice>,
    pub(super) assignment: HashSet<hir::HirId>,
    tests: HashSet<hir::HirId>,
}

impl Nesting {
    pub(super) fn enter(&mut self, why: Notice) {
        self.inside = Some(self.inside.map_or(why, |old| old.min(why)));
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
            E::If(t, ..) | E::Match(t, _, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
                if let Some(reason) = self.nesting.inside {
                    self.record(e.span, reason)
                }
                self.nesting.tests.insert(t.hir_id);
            }
            E::Binary(..) | E::AssignOp(..)
                if self.types.type_dependent_def_id(e.hir_id).is_some() =>
            {
                ()
            }
            E::Unary(hir::UnOp::Neg | hir::UnOp::Not, _) | E::Binary(..) => {
                self.nesting.enter(CalculationChoice)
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
    }
}
