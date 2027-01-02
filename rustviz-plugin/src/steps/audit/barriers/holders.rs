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
                // Stop at the actual input of the standard macro.
                // An outer application consumes the finished vector.
                let from_vec = call
                    .span
                    .ctxt()
                    .outer_expn_data()
                    .macro_def_id
                    .is_some_and(|d| {
                        self.tcx
                            .get_diagnostic_item(rustc_span::Symbol::intern("vec_macro"))
                            == Some(d)
                    });
                if from_vec
                    && matches!(call.kind, E::Array(..) | E::Call(..))
                    && matches!(self.tcx.hir_node(within), Node::Expr(v)
                        if decision(v) && !self.types.expr_ty(v).is_unit())
                {
                    break;
                }
                continue;
            }
            self.enclosing(e.span, call, within);
            let Some(application) = super::super::application::Application::find(self.types, call)
            else {
                continue;
            };
            let Some(arg) = application.operands().find(|x| below.contains(&x.hir_id)) else {
                continue;
            };
            let restricted = application.restricted_position(self.types, arg);
            if !decision(arg) || restricted || self.types.expr_ty(arg).is_unit() {
                use super::super::application::Head;
                let prefix = application.prefix.hir_id == arg.hir_id;
                match application.head {
                    Head::Method(_) if prefix => self.add(ReceiverChoice, e.span),
                    Head::Index(..) if prefix => self.add(IndexedChoice, e.span),
                    Head::Index(..) => self.add(IndexChoice, e.span),
                    _ => {}
                }
            }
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
                if restricted {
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
