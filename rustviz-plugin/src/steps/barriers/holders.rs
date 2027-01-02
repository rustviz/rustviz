use super::*;
use Notice::*;

fn branch(e: &hir::Expr<'_>) -> bool {
    !e.span.from_expansion()
        && matches!(
            e.kind,
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix)
        )
}

impl<'tcx> Search<'_, 'tcx> {
    pub(super) fn address(&mut self, e: &hir::Expr<'_>) {
        match e.kind {
            E::If(..) if self.part => self.record(e.span, IfArgument),
            E::Match(..) if self.part && branch(e) => self.record(e.span, MatchArgument),
            _ => {}
        }
    }

    pub(super) fn operation(&mut self, call: crate::steps::written::Application<'tcx>) {
        use crate::steps::written::Application::*;
        match call {
            Function(path, args) => {
                self.visit_expr(path);
                self.arguments(args.iter(), false);
            }
            Method(object, args) => {
                self.arguments(std::iter::once(object).chain(args), false);
            }
            Index {
                object,
                key,
                bounds,
                ..
            } => {
                let first = std::iter::once(object);
                if let Some(fields) = bounds {
                    self.arguments(first.chain(fields.iter().map(|f| f.expr)), true);
                } else {
                    self.arguments(first.chain([key]), true);
                }
            }
        }
    }

    // A direct argument can be a complete decision. Beneath a
    // non-decision argument that privilege is gone, including in
    // further calls. A decision argument may itself have decisions
    // in its result positions.
    fn arguments(&mut self, args: impl Iterator<Item = &'tcx hir::Expr<'tcx>>, index: bool) {
        let mut held = index;
        let outer = self.part;
        for a in args {
            let direct = branch(a);
            let reference = held
                || (self.types.expr_ty_adjusted(a).is_ref()
                    && matches!(
                        self.positions.edges.get(&a.hir_id).map(|edge| edge.role),
                        Some(crate::steps::roles::Role::Receiver)
                    ));
            held |= self.types.expr_ty_adjusted(a).is_ref();
            let enclosing = self.nesting.inside;
            if !direct || reference || self.types.expr_ty(a).is_unit() {
                use crate::steps::roles::Role;
                match self.positions.edges.get(&a.hir_id).map(|edge| edge.role) {
                    Some(Role::Receiver) => self.nesting.enter(ReceiverChoice),
                    Some(Role::Key | Role::Bound) => self.nesting.enter(IndexChoice),
                    Some(Role::Object) => self.nesting.enter(IndexedChoice),
                    _ => {}
                }
            }
            if direct {
                if reference {
                    self.record(
                        a.span,
                        if matches!(a.kind, E::If(..)) {
                            IfWithReference
                        } else {
                            MatchWithReference
                        },
                    );
                } else if self.types.expr_ty(a).is_unit() {
                    self.record(a.span, UnitArgument);
                }
            }
            self.part = outer || !direct;
            self.visit_expr(a);
            self.nesting.inside = enclosing;
        }
        self.part = outer;
    }
}
