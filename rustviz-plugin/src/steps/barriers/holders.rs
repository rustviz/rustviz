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

    // A tuple constructor uses call syntax too. Its operands
    // still fill fields of a product, with the field restrictions.
    fn ordinary(&self, e: &hir::Expr<'_>) -> bool {
        if e.span.from_expansion() {
            return false;
        }
        match e.kind {
            E::MethodCall(..) => true,
            E::Call(f, _) => matches!(self.types.expr_ty(f).kind(), ty::FnDef(id, _)
                if matches!(self.tcx.def_kind(*id), DefKind::Fn | DefKind::AssocFn)),
            _ => false,
        }
    }

    // A decision can fill a whole argument, also in a call
    // supplying the next call. Crossing part of an argument such
    // as an addition or a block still rules out the choice.
    fn arguments(&mut self, args: impl Iterator<Item = &'tcx hir::Expr<'tcx>>, index: bool) {
        use crate::steps::roles::Role;
        let outer = self.part;
        for a in args {
            let direct = branch(a);
            let role = self.positions.edges.get(&a.hir_id).map(|edge| edge.role);
            let reference = index
                || (self.types.expr_ty_adjusted(a).is_ref()
                    && matches!(role, Some(Role::Receiver)));
            let enclosing = self.nesting.inside;
            if !direct || reference || self.types.expr_ty(a).is_unit() {
                match role {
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
            let call = matches!(role, Some(Role::Argument(_) | Role::MethodArgument(_)))
                && self.ordinary(a)
                && matches!(self.tcx.parent_hir_node(a.hir_id), hir::Node::Expr(e) if self.ordinary(e));
            self.part = outer || !(direct || call);
            self.visit_expr(a);
            self.nesting.inside = enclosing;
        }
        self.part = outer;
    }
}
