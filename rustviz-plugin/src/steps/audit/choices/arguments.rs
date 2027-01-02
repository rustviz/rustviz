//! A positive witness for the *membership* failure. Work from the
//! decision out to its consumer. A constructor has fields even when
//! the spelling of the constructor looks exactly like a call.
use super::{hir, Scan, E};
use hir::{
    def::{DefKind, Res},
    Node,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Objection {
    Argument,
    TakesReference,
}

// Questions about the role of the expression as we ascend.
// Each step gives the inverse image of the current question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    // Does the argument restriction reach this expression?
    Argument,
    // Is this an operand, including a restricted argument?
    Operand,
    // Would assignment here lack the privilege of a unit statement?
    NotStatement,
}

impl Scan<'_, '_> {
    pub(super) fn objection(&self, choice: &hir::Expr<'_>) -> Option<Objection> {
        let mut need = Need::Argument;
        let mut child = choice.hir_id;
        for (id, node) in self.tcx.hir_parent_iter(child) {
            let inner = child;
            child = id;
            let parent = match node {
                Node::Item(_) => break,
                Node::LetStmt(_) if need == Need::NotStatement => return Some(Objection::Argument),
                Node::Stmt(_) if need == Need::NotStatement => {
                    // In a block used as an operand even a complete
                    // statement inherits the operand restriction.
                    need = Need::Operand;
                    continue;
                }
                Node::Expr(x) if x.span.from_expansion() => return None,
                Node::Expr(x) => x,
                _ => continue,
            };
            let field = |f: &hir::Expr<'_>| {
                matches!(f.kind, E::Path(ref q)
                    if matches!(self.types.qpath_res(q, f.hir_id), Res::Def(DefKind::Ctor(..), _)))
            };
            let operand = || (need != Need::Argument).then_some(Objection::Argument);
            let (args, receiver) = match parent.kind {
                E::Call(f, args) if !field(f) => (args, None),
                E::MethodCall(_, base, args, _) => (args, Some(base)),
                E::Tup(..)
                | E::Struct(..)
                | E::Call(..)
                | E::Binary(..)
                | E::Unary(hir::UnOp::Neg, _)
                | E::AssignOp(..) => {
                    // Fields and calculations accept only operands.
                    // They pass on an existing argument restriction.
                    if need != Need::Argument {
                        return Some(Objection::Argument);
                    }
                    continue;
                }
                E::Assign(target, rhs, _) if inner == rhs.hir_id => {
                    if need == Need::Argument {
                        continue;
                    }
                    // Only a whole call or choice can supply the
                    // privileged RHS. An indirect store always takes
                    // an operand. An assignment itself has type ().
                    if !matches!(target.kind, E::Path(..))
                        || self.types.expr_ty(rhs).is_unit()
                        || !matches!(
                            rhs.kind,
                            E::Call(..) | E::MethodCall(..) | E::If(..) | E::Match(..)
                        )
                    {
                        return Some(Objection::Argument);
                    }
                    need = Need::NotStatement;
                    continue;
                }
                E::If(test, ..) | E::Match(test, ..) => {
                    // A test is an ordinary operand. The arms of
                    // an admitted decision have its result role.
                    if test.hir_id == inner {
                        return operand();
                    }
                    return (need == Need::NotStatement && !self.types.expr_ty(parent).is_unit())
                        .then_some(Objection::Argument);
                }
                E::Ret(_) => return (need == Need::NotStatement).then_some(Objection::Argument),
                E::Block(..) | E::Let(..) | E::Unary(hir::UnOp::Not, _) => continue,
                _ => return None,
            };
            if !args.iter().any(|arg| arg.hir_id == inner) {
                return None;
            }
            if inner != choice.hir_id {
                // A proper part of an argument. An intervening
                // decision would already have ended this search.
                return Some(Objection::Argument);
            }
            if args
                .iter()
                .chain(receiver)
                .any(|arg| self.types.expr_ty_adjusted(arg).is_ref())
            {
                return Some(Objection::TakesReference);
            }
            if self.types.expr_ty(choice).is_unit() {
                return Some(Objection::Argument);
            }
            // A non-unit whole argument can supply a ground call.
            // It is restricted just when the call is an operand.
            need = Need::Operand;
        }
        None
    }
}
