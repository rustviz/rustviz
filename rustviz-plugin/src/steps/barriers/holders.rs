use super::*;
use Notice::*;

pub(super) fn branch(e: &hir::Expr<'_>) -> bool {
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
                self.arguments(args.iter());
            }
            Method(object, args) => {
                self.arguments(std::iter::once(object).chain(args));
            }
            Index {
                object,
                key,
                bounds,
                ..
            } => {
                let first = std::iter::once(object);
                if let Some(fields) = bounds {
                    self.arguments(first.chain(fields.iter().map(|f| f.expr)));
                } else {
                    self.arguments(first.chain([key]));
                }
            }
        }
    }

    fn arguments(&mut self, args: impl Iterator<Item = &'tcx hir::Expr<'tcx>>) {
        use crate::steps::roles::{
            choices::{Form, Place, Rule},
            Role,
        };
        let outer = self.part;
        for a in args {
            let enclosing = self.nesting.inside;
            let place = match self.positions.edges[&a.hir_id].role {
                Role::Receiver => Place::Receiver,
                Role::Left | Role::UpdateTarget => Place::Left,
                Role::Right | Role::Increment => Place::Right,
                Role::Key | Role::Bound => Place::Index,
                Role::Object => Place::Object,
                Role::Argument(_) | Role::MethodArgument(_) => Place::Argument,
                _ => unreachable!("not an application operand"),
            };
            let form = if !branch(a) {
                Form::Part
            } else if self.types.expr_ty(a).is_unit() {
                Form::Unit
            } else if self.types.expr_ty_adjusted(a).is_ref() {
                Form::Reference
            } else {
                Form::Value
            };
            self.part = outer;
            match place.rule(form) {
                Rule::Whole => (),
                Rule::Inside => self.part = true,
                Rule::Borrowed => self.record(
                    a.span,
                    if matches!(a.kind, E::If(..)) {
                        IfWithReference
                    } else {
                        MatchWithReference
                    },
                ),
                Rule::Stop(why) => self.nesting.enter(why),
            }
            self.visit_expr(a);
            self.nesting.inside = enclosing;
        }
        self.part = outer;
    }
}
