use super::*;
use hir::HirId;
use Notice::*;

pub(super) fn binding(p: &hir::Pat<'_>) -> Option<HirId> {
    match p.kind {
        P::Binding(_, id, _, None) => Some(id),
        _ => None,
    }
}

fn branch(e: &hir::Expr<'_>) -> bool {
    !e.span.from_expansion()
        && matches!(
            e.kind,
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix)
        )
}

impl<'tcx> Search<'_, 'tcx> {
    fn local(&self, e: &hir::Expr<'_>) -> Option<HirId> {
        if let E::Path(p) = e.kind {
            if let Res::Local(id) = self.types.qpath_res(&p, e.hir_id) {
                return Some(id);
            }
        }
        None
    }

    pub(super) fn binding(&mut self, l: &hir::LetStmt<'_>) {
        if !matches!(l.source, hir::LocalSource::Normal) || l.pat.span.from_expansion() {
            return;
        }
        let P::Binding(_, id, _, None) = l.pat.kind else {
            return;
        };
        if l.init.is_some() {
            self.initialized.insert(id);
        }
    }

    pub(super) fn address(&mut self, e: &hir::Expr<'_>) {
        match e.kind {
            E::Assign(lhs, _, _)
                if self.types.expr_ty(lhs).is_ref()
                    && self
                        .local(lhs)
                        .is_some_and(|id| self.initialized.contains(&id)) =>
            {
                self.record(lhs.span, SecondReference)
            }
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
    fn arguments(
        &mut self,
        args: impl Iterator<Item = &'tcx hir::Expr<'tcx>> + Clone,
        index: bool,
    ) {
        let reference = index
            || args
                .clone()
                .any(|a| self.types.expr_ty_adjusted(a).is_ref());
        let outer = self.part;
        for a in args {
            let direct = branch(a);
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
