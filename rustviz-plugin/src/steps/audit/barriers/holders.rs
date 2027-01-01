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
        let mut below = Vec::new();
        for (id, parent) in self.tcx.hir_parent_iter(child) {
            // A written endpoint reaches the brackets through an
            // expression field and the generated range constructor.
            below.push(child);
            if child == self.body.value.hir_id {
                break;
            }
            let within = child;
            child = id;
            let Node::Expr(call) = parent else { continue };
            if call.span.from_expansion() {
                continue;
            }
            self.enclosing(e.span, call, within);
            let Some(application) = super::super::application::Application::find(self.types, call)
            else {
                continue;
            };
            let Some(arg) = application
                .arguments
                .iter()
                .find(|x| below.contains(&x.hir_id))
            else {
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
            } else if arg.hir_id == e.hir_id {
                if application.takes_reference(self.types) {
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
