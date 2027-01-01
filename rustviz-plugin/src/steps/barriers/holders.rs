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

    // A direct argument can be a complete decision. Beneath a
    // non-decision argument that privilege is gone, including in
    // further calls. A decision argument may itself have decisions
    // in its result positions.
    pub(super) fn arguments(&mut self, args: &'tcx [hir::Expr<'tcx>], receiver: bool) {
        let reference = receiver || args.iter().any(|a| self.types.expr_ty_adjusted(a).is_ref());
        let outer = self.part;
        for a in args {
            let direct = branch(a);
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
        }
        self.part = outer;
    }
}
