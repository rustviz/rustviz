//! Where an expression occurs in one compiler body.
//!
//! Keys are HIR identities. Parentheses can give a child its parent's
//! span and a macro can repeat a span. Neither identifies an operand.
//! Record children even below an exclusion. Stopping the source reader
//! at its first refusal must not make later positions disappear.
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    Expr, ExprKind as E, HirId,
};
use std::collections::HashMap;

pub(super) mod choices;
mod rules;
pub(super) use rules::{Entry, Input};

// Operand numbers distinguish occurrences. They do not multiply
// the number of rows in the dispatch table.
macro_rules! roles {
    ($($name:ident $(($index:ty))?),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Role { $($name $(($index))?),+ }

        #[cfg(test)]
        impl Role {
            const ALL: &'static [Self] = &[$( Self::$name $((0 as $index))? ),+];
        }
    };
}

roles! {
    Body,
    Initializer,
    Statement,
    Semicolon,
    Tail,
    Callee,
    Argument(usize),
    Receiver,
    MethodArgument(usize),
    Object,
    Key,
    Bound,
    Address,
    Projection,
    Field,
    Base,
    Target,
    Assigned,
    UpdateTarget,
    Increment,
    Left,
    Right,
    LogicalTest,
    LogicalRight,
    Pointer,
    Negated,
    Inverted,
    Condition,
    Then,
    Else,
    Matched,
    Guard,
    Arm,
    Tested,
    Returned,
    Array(usize),
    Tuple(usize),
    Repeated,
    Used,
    Cast,
    Ascribed,
    Temporary,
    BreakValue,
    Become,
    Yielded,
    BinderCast,
    AssemblyIn(usize),
    AssemblyOut(usize),
    AssemblyInOut(usize),
    AssemblySymbol(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub parent: Option<HirId>,
    pub role: Role,
}

#[derive(Default)]
pub(super) struct Positions {
    pub edges: HashMap<HirId, Edge>,
    pub repeated: bool,
}

impl Positions {
    pub fn read(body: &hir::Body<'_>) -> Self {
        let mut map = Self::default();
        map.add(None, Role::Body, body.value);
        map.visit_expr(body.value);
        map
    }

    fn add(&mut self, parent: Option<HirId>, role: Role, e: &Expr<'_>) {
        if self.edges.insert(e.hir_id, Edge { parent, role }).is_some() {
            self.repeated = true;
        }
    }

    fn list(&mut self, parent: HirId, role: fn(usize) -> Role, expressions: &[Expr<'_>]) {
        for (i, e) in expressions.iter().enumerate() {
            self.add(Some(parent), role(i), e);
        }
    }
}

// Use the compiler's walk for descent. Crossing a body ID would
// require another root and another type check. This visitor follows
// neither nested items nor the bodies of constants or closures.
impl<'tcx> Visitor<'tcx> for Positions {
    fn visit_local(&mut self, local: &'tcx hir::LetStmt<'tcx>) {
        if let Some(e) = local.init {
            self.add(Some(local.hir_id), Role::Initializer, e);
        }
        intravisit::walk_local(self, local);
    }

    fn visit_stmt(&mut self, stmt: &'tcx hir::Stmt<'tcx>) {
        use hir::StmtKind::*;
        match stmt.kind {
            Expr(e) => self.add(Some(stmt.hir_id), Role::Statement, e),
            Semi(e) => self.add(Some(stmt.hir_id), Role::Semicolon, e),
            Item(_) | Let(_) => {}
        }
        intravisit::walk_stmt(self, stmt);
    }

    fn visit_block(&mut self, block: &'tcx hir::Block<'tcx>) {
        if let Some(e) = block.expr {
            self.add(Some(block.hir_id), Role::Tail, e);
        }
        intravisit::walk_block(self, block);
    }

    fn visit_arm(&mut self, arm: &'tcx hir::Arm<'tcx>) {
        if let Some(e) = arm.guard {
            self.add(Some(arm.hir_id), Role::Guard, e);
        }
        self.add(Some(arm.hir_id), Role::Arm, arm.body);
        intravisit::walk_arm(self, arm);
    }

    fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
        use Role::*;
        let p = Some(e.hir_id);
        match e.kind {
            E::Array(items) => self.list(e.hir_id, Array, items),
            E::Tup(items) => self.list(e.hir_id, Tuple, items),
            E::Call(f, args) => {
                self.add(p, Callee, f);
                self.list(e.hir_id, Argument, args);
            }
            E::MethodCall(_, receiver, args, _) => {
                self.add(p, Receiver, receiver);
                self.list(e.hir_id, MethodArgument, args);
            }
            E::Index(base, key, _) => {
                self.add(p, Object, base);
                self.add(p, Key, key);
            }
            E::Struct(_, fields, tail) => {
                let role = if e.span.is_desugaring(rustc_span::DesugaringKind::RangeExpr) {
                    Bound
                } else {
                    Field
                };
                for field in fields {
                    self.add(Some(field.hir_id), role, field.expr);
                }
                match tail {
                    hir::StructTailExpr::Base(b) => self.add(p, Base, b),
                    hir::StructTailExpr::None
                    | hir::StructTailExpr::DefaultFields(_)
                    | hir::StructTailExpr::NoneWithError(_) => {}
                }
            }
            E::Use(x, _) => self.add(p, Used, x),
            E::Binary(op, a, b) if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) => {
                self.add(p, LogicalTest, a);
                self.add(p, LogicalRight, b);
            }
            E::Binary(_, a, b) => {
                self.add(p, Left, a);
                self.add(p, Right, b);
            }
            E::Unary(op, x) => self.add(
                p,
                match op {
                    hir::UnOp::Deref => Pointer,
                    hir::UnOp::Neg => Negated,
                    hir::UnOp::Not
                        if self
                            .edges
                            .get(&e.hir_id)
                            .is_some_and(|edge| matches!(edge.role, Condition | Inverted)) =>
                    {
                        Inverted
                    }
                    hir::UnOp::Not => Negated,
                },
                x,
            ),
            E::Cast(x, _) => self.add(p, Cast, x),
            E::Type(x, _) => self.add(p, Ascribed, x),
            E::DropTemps(x) => self.add(p, Temporary, x),
            E::Let(l) => self.add(p, Tested, l.init),
            E::If(test, yes, no) => {
                self.add(p, Condition, test);
                self.add(p, Then, yes);
                if let Some(x) = no {
                    self.add(p, Else, x);
                }
            }
            E::Match(test, ..) => self.add(p, Matched, test),
            E::Assign(a, b, _) => {
                self.add(p, Target, a);
                self.add(p, Assigned, b);
            }
            E::AssignOp(_, a, b) => {
                self.add(p, UpdateTarget, a);
                self.add(p, Increment, b);
            }
            E::Field(x, _) => self.add(p, Projection, x),
            E::AddrOf(_, _, x) => self.add(p, Address, x),
            E::Break(_, x) => {
                if let Some(value) = x {
                    self.add(p, BreakValue, value);
                }
            }
            E::Ret(x) => {
                if let Some(value) = x {
                    self.add(p, Returned, value);
                }
            }
            E::Become(x) => self.add(p, Become, x),
            E::Repeat(x, _) => self.add(p, Repeated, x),
            E::Yield(x, _) => self.add(p, Yielded, x),
            E::UnsafeBinderCast(_, x, _) => self.add(p, BinderCast, x),
            E::InlineAsm(asm) => {
                use hir::InlineAsmOperand as Op;
                for (i, (operand, _)) in asm.operands.iter().enumerate() {
                    match operand {
                        Op::In { expr, .. } => self.add(p, AssemblyIn(i), expr),
                        Op::Out { expr, .. } => {
                            if let Some(x) = expr {
                                self.add(p, AssemblyOut(i), x);
                            }
                        }
                        Op::InOut { expr, .. } => self.add(p, AssemblyInOut(i), expr),
                        Op::SplitInOut {
                            in_expr, out_expr, ..
                        } => {
                            self.add(p, AssemblyIn(i), in_expr);
                            if let Some(x) = out_expr {
                                self.add(p, AssemblyOut(i), x);
                            }
                        }
                        Op::SymFn { expr, .. } => self.add(p, AssemblySymbol(i), expr),
                        Op::Const { .. } | Op::SymStatic { .. } | Op::Label { .. } => {}
                    }
                }
            }
            // Blocks (including loop bodies) and arms have their own
            // hooks above. A constant or closure introduces a new body.
            E::Block(..)
            | E::Loop(..)
            | E::Closure(_)
            | E::ConstBlock(_)
            | E::Lit(_)
            | E::Path(_)
            | E::Continue(_)
            | E::OffsetOf(..)
            | E::Err(_) => {}
        }
        intravisit::walk_expr(self, e);
    }
}
