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
    prefix: HashSet<hir::HirId>,
}

impl Nesting {
    fn enter(&mut self, why: Notice) {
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
                self.nesting.test(t, matches!(e.kind, E::If(..)));
            }
            E::Unary(hir::UnOp::Not, _) if !self.nesting.prefix.remove(&e.hir_id) => {
                self.record(e.span, NotPosition)
            }
            E::Unary(hir::UnOp::Neg, _) => self.nesting.enter(CalculationChoice),
            E::Binary(..) => self.nesting.enter(CalculationChoice),
            E::Assign(_, rhs, _) | E::AssignOp(_, _, rhs) => {
                if matches!(e.kind, E::AssignOp(..)) {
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
