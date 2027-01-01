//! Start with each child reached by rustc, including children below
//! a refused construct. Ask rustc for its parent. Check a claimed
//! list index by subscripting that parent's list, never by looking
//! for another occurrence with the same text or byte range.
use super::*;
use crate::steps::roles::{Edge, Positions, Role};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    Expr, ExprKind as E, HirId, Node,
};
use rustc_middle::ty::TyCtxt;
use std::ops::ControlFlow;

pub(super) fn inspect(tcx: TyCtxt<'_>, record: &Record) -> Result<()> {
    let root = tcx.hir_body_owned_by(record.def).value;
    let positions = &record.positions;
    ensure!(
        !positions.repeated,
        "repeated expression in {}",
        record.name
    );
    let mut check = Children {
        tcx,
        root: root.hir_id,
        positions,
        count: 0,
    };
    if let ControlFlow::Break(e) = check.visit_expr(root) {
        return Err(e.context(format!("expression in {}", record.name)));
    }
    ensure!(
        check.count == positions.edges.len(),
        "extra expression in {}",
        record.name
    );
    Ok(())
}

struct Children<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    root: HirId,
    positions: &'a Positions,
    count: usize,
}

impl<'tcx> Visitor<'tcx> for Children<'_, 'tcx> {
    type Result = ControlFlow<anyhow::Error>;

    fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) -> Self::Result {
        if let Err(err) = self.inspect(e.hir_id) {
            return ControlFlow::Break(err);
        }
        self.count += 1;
        intravisit::walk_expr(self, e)
    }
}

impl Children<'_, '_> {
    fn inspect(&self, id: HirId) -> Result<()> {
        use Role::*;
        let &Edge { parent, role } = self
            .positions
            .edges
            .get(&id)
            .context("missing expression")?;
        if id == self.root {
            ensure!(role == Body && parent.is_none(), "wrong body root");
            return Ok(());
        }
        let outer = self.tcx.parent_hir_id(id);
        ensure!(parent == Some(outer), "wrong expression parent");
        let same = |x: &Expr<'_>| x.hir_id == id;
        let ok = match self.tcx.hir_node(outer) {
            Node::Block(b) => role == Tail && b.expr.is_some_and(same),
            Node::LetStmt(l) => role == Initializer && l.init.is_some_and(same),
            Node::Stmt(stmt) => match stmt.kind {
                hir::StmtKind::Expr(x) => role == Statement && same(x),
                hir::StmtKind::Semi(x) => role == Semicolon && same(x),
                hir::StmtKind::Let(_) | hir::StmtKind::Item(_) => false,
            },
            Node::Arm(a) => {
                if same(a.body) {
                    role == Arm
                } else {
                    role == Guard && a.guard.is_some_and(same)
                }
            }
            Node::ExprField(f) => {
                let Node::Expr(record) = self.tcx.parent_hir_node(outer) else {
                    bail!("missing record for field");
                };
                let interval = matches!(
                    record.span.ctxt().outer_expn_data().kind,
                    rustc_span::ExpnKind::Desugaring(rustc_span::DesugaringKind::RangeExpr)
                );
                same(f.expr) && role == if interval { Bound } else { Field }
            }
            Node::Expr(p) => match p.kind {
                E::If(cond, yes, no) => {
                    if same(cond) {
                        role == Condition
                    } else if same(yes) {
                        role == Then
                    } else {
                        role == Else && no.is_some_and(same)
                    }
                }
                E::Match(scrutinee, ..) => role == Matched && same(scrutinee),
                E::Let(test) => role == Tested && same(test.init),
                E::Ret(x) => role == Returned && x.is_some_and(same),
                E::Break(_, x) => role == BreakValue && x.is_some_and(same),
                E::Yield(x, _) => role == Yielded && same(x),
                E::Become(x) => role == Become && same(x),
                E::Assign(x, y, _) => (role == Target && same(x)) || (role == Assigned && same(y)),
                E::AssignOp(_, x, y) => {
                    (role == UpdateTarget && same(x)) || (role == Increment && same(y))
                }
                E::Binary(op, x, y) => {
                    let short = op.node == hir::BinOpKind::And || op.node == hir::BinOpKind::Or;
                    match role {
                        LogicalTest => short && same(x),
                        LogicalRight => short && same(y),
                        Left => !short && same(x),
                        Right => !short && same(y),
                        _ => false,
                    }
                }
                E::Unary(op, x) => {
                    // The parent was itself checked on entry. The
                    // iff condition prevents extending or truncating
                    // an initial chain of ! in an if condition.
                    let leading = self
                        .positions
                        .edges
                        .get(&outer)
                        .is_some_and(|e| matches!(e.role, Condition | Inverted));
                    same(x)
                        && match op {
                            hir::UnOp::Deref => role == Pointer,
                            hir::UnOp::Neg => role == Negated,
                            hir::UnOp::Not => role == if leading { Inverted } else { Negated },
                        }
                }
                E::Index(x, y, _) => (role == Object && same(x)) || (role == Key && same(y)),
                E::AddrOf(_, _, x) => role == Address && same(x),
                E::Field(x, _) => role == Projection && same(x),
                E::Call(f, args) => {
                    if same(f) {
                        role == Callee
                    } else {
                        matches!(role, Argument(i) if args.get(i).is_some_and(same))
                    }
                }
                E::MethodCall(_, r, args, _) => {
                    if same(r) {
                        role == Receiver
                    } else {
                        matches!(role, MethodArgument(i) if args.get(i).is_some_and(same))
                    }
                }
                E::Struct(_, _, tail) => {
                    role == Base && matches!(tail, hir::StructTailExpr::Base(x) if same(x))
                }
                E::Tup(xs) => matches!(role, Tuple(i) if xs.get(i).is_some_and(same)),
                E::Array(xs) => matches!(role, Array(i) if xs.get(i).is_some_and(same)),
                E::Repeat(x, _) => role == Repeated && same(x),
                E::Use(x, _) => role == Used && same(x),
                E::Cast(x, _) => role == Cast && same(x),
                E::Type(x, _) => role == Ascribed && same(x),
                E::UnsafeBinderCast(_, x, _) => role == BinderCast && same(x),
                E::DropTemps(x) => role == Temporary && same(x),
                E::InlineAsm(asm) => {
                    use hir::InlineAsmOperand as Op;
                    let operand = |i: usize| asm.operands.get(i).map(|(op, _)| op);
                    matches!(role,
                        AssemblyIn(i) if matches!(operand(i),
                            Some(Op::In { expr, .. } | Op::SplitInOut { in_expr: expr, .. }) if same(expr)))
                        || matches!(role,
                        AssemblyOut(i) if matches!(operand(i),
                            Some(Op::Out { expr: Some(expr), .. } | Op::SplitInOut { out_expr: Some(expr), .. }) if same(expr)))
                        || matches!(role,
                        AssemblyInOut(i) if matches!(operand(i), Some(Op::InOut { expr, .. }) if same(expr)))
                        || matches!(role,
                        AssemblySymbol(i) if matches!(operand(i), Some(Op::SymFn { expr, .. }) if same(expr)))
                }
                E::Block(..)
                | E::Loop(..)
                | E::Closure(_)
                | E::ConstBlock(_)
                | E::Lit(_)
                | E::Path(_)
                | E::Continue(_)
                | E::OffsetOf(..)
                | E::Err(_) => false,
            },
            _ => false,
        };
        ensure!(ok, "wrong expression role {role:?} at {id:?}");
        Ok(())
    }
}
