use super::*;
use hir::HirId;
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
    fn name(&self, e: &hir::Expr<'_>) -> Option<HirId> {
        let E::Path(ref path) = e.kind else {
            return None;
        };
        match self.types.qpath_res(path, e.hir_id) {
            Res::Local(id) => Some(id),
            _ => None,
        }
    }

    pub(super) fn operand(&mut self, e: &'tcx hir::Expr<'tcx>) {
        match e.kind {
            E::Assign(dest, ..) if self.types.expr_ty(dest).is_ref() => {
                if let Some(id) = self.name(dest) {
                    let already = match self.tcx.parent_hir_node(id) {
                        Node::Param(p) => matches!(p.pat.kind, P::Binding(_, _, _, None)),
                        Node::LetStmt(l) => {
                            l.init.is_some()
                                && !l.pat.span.from_expansion()
                                && matches!(l.source, hir::LocalSource::Normal)
                                && matches!(l.pat.kind, P::Binding(_, _, _, None))
                        }
                        _ => false,
                    };
                    if already {
                        self.add(SecondReference, dest.span)
                    }
                }
            }
            _ if decision(e) => {
                self.consumer(e);
            }
            _ => {}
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
            let Some(arg) = application.operands().find(|x| below.contains(&x.hir_id)) else {
                continue;
            };
            // A complete, non-unit decision is allowed as a value
            // argument when no input borrows. Other operands cannot
            // carry an intervening decision.
            if !decision(arg)
                || application.takes_reference(self.types)
                || self.types.expr_ty(arg).is_unit()
            {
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
