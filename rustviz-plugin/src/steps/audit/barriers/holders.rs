use super::*;
use Notice::*;

fn decision(e: &hir::Expr<'_>) -> bool {
    match e.kind {
        E::If(..) | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
            !e.span.from_expansion()
        }
        _ => false,
    }
}

impl<'tcx> Index<'_, 'tcx> {
    pub(super) fn operand(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if decision(e) {
            self.consumer(e);
        }
    }

    fn consumer(&mut self, e: &hir::Expr<'_>) {
        let conditional = matches!(e.kind, E::If(..));
        let mut child = e.hir_id;
        for (id, parent) in self.tcx.hir_parent_iter(child) {
            if child == self.body.value.hir_id {
                break;
            }
            let within = child;
            child = id;
            let Node::Expr(call) = parent else { continue };
            if call.span.from_expansion() {
                if call
                    .span
                    .is_desugaring(rustc_span::DesugaringKind::WhileLoop)
                {
                    self.enclosing(e.span, call, within);
                }
                continue;
            }
            self.enclosing(e.span, call, within);
            let (args, receiver) = match call.kind {
                E::Call(_, args) => (args, None),
                E::MethodCall(_, base, args, _) => (args, Some(base)),
                _ => continue,
            };
            let Some(arg) = args.iter().find(|x| x.hir_id == within) else {
                continue;
            };
            if !decision(arg) {
                self.add(
                    if conditional {
                        IfArgument
                    } else {
                        MatchArgument
                    },
                    e.span,
                );
            } else if within == e.hir_id {
                if args
                    .iter()
                    .chain(receiver)
                    .any(|a| self.types.expr_ty_adjusted(a).is_ref())
                {
                    self.add(
                        if conditional {
                            IfWithReference
                        } else {
                            MatchWithReference
                        },
                        e.span,
                    );
                } else if self.types.expr_ty(e).is_unit() {
                    self.add(UnitArgument, e.span)
                }
            }
        }
    }
}
