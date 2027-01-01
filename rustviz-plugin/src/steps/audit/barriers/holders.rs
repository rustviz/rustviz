//! Start at each choice. Ascend through its consumers to recover
//! call positions and any top-level receiving statement.
use super::*;
use hir::{HirId, StmtKind as S};
use Notice::*;

fn decision(e: &hir::Expr<'_>) -> bool {
    match e.kind {
        E::If(..) | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
            !e.span.from_expansion()
        }
        _ => false,
    }
}

fn expr<'a>(s: &hir::Stmt<'a>) -> Option<&'a hir::Expr<'a>> {
    if let S::Expr(x) | S::Semi(x) = s.kind {
        Some(x)
    } else {
        None
    }
}

fn mutable(t: ty::Ty<'_>) -> bool {
    matches!(t.kind(), ty::Ref(_, _, hir::Mutability::Mut))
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

    pub(super) fn reference(&mut self, l: &hir::LetStmt<'_>) {
        if l.pat.span.from_expansion() {
            return;
        }
        if let P::Binding(_, _, name, None) = l.pat.kind {
            if self
                .body
                .params
                .iter()
                .any(|p| matches!(p.pat.kind, P::Binding(_, _, id, None) if name.name == id.name))
            {
                self.add(ParameterShadow, name.span);
            }
            if mutable(self.types.pat_ty(l.pat)) {
                self.add(MutableLocal, l.pat.span)
            }
            if let Some(value) = l.init {
                if self.types.expr_ty(value).is_ref() && matches!(value.kind, E::Block(..)) {
                    self.add(ReferenceBlock, value.span)
                }
            }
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
            E::Block(..) if mutable(self.types.expr_ty(e)) => self.add(MutableBlock, e.span),
            E::Unary(hir::UnOp::Deref, p)
                if self.name(p).is_some() && self.types.expr_ty(p).is_ref() =>
            {
                self.add(Dereference, e.span)
            }
            _ if decision(e) => {
                self.consumer(e);
                self.supplies(e);
            }
            _ => {}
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

    fn supplies(&mut self, e: &'tcx hir::Expr<'tcx>) {
        let E::Block(root, _) = self.body.value.kind else {
            return;
        };
        // Index the immediate expressions of the body, including
        // the tail. A single assignment can stand between a
        // decision and the slot established just before it.
        let (operation, assigned) = match self.tcx.parent_hir_node(e.hir_id) {
            Node::Expr(x) if matches!(x.kind, E::Assign(_, rhs, _) if rhs.hir_id == e.hir_id) => {
                let E::Assign(to, ..) = x.kind else { return };
                (x.hir_id, Some(to))
            }
            _ => (e.hir_id, None),
        };
        let Some(&i) = self.positions.get(&operation) else {
            return;
        };
        let (l, assigns) = if let Some(S::Let(l)) = root.stmts.get(i).map(|s| s.kind) {
            if assigned.is_some() {
                return;
            }
            (l, false)
        } else {
            if i == 0 {
                return;
            }
            let S::Let(l) = root.stmts[i - 1].kind else {
                return;
            };
            if l.init.is_some() || assigned.is_some_and(|x| self.name(x) != Some(l.pat.hir_id)) {
                return;
            }
            (l, assigned.is_none())
        };
        let P::Binding(_, holder, _, None) = l.pat.kind else {
            return;
        };
        if !matches!(l.source, hir::LocalSource::Normal)
            || l.pat.span.from_expansion()
            || !self.types.pat_ty(l.pat).is_ref()
        {
            return;
        }
        let mut arms = vec![];
        match e.kind {
            E::If(_, a, b) => {
                arms.push(a);
                arms.extend(b);
            }
            E::Match(_, cases, _) if cases.len() > 1 => arms.extend(cases.iter().map(|a| a.body)),
            _ => return,
        }
        let mut values = vec![];
        for arm in arms {
            let mut body = vec![];
            if let E::Block(b, _) = arm.kind {
                if assigns {
                    body.extend(b.stmts.iter().filter_map(expr))
                }
                body.extend(b.expr);
            } else {
                body.push(arm)
            }
            let value = if assigns {
                body.iter().find_map(|v| match v.kind {
                    E::Assign(lhs, rhs, _) if self.name(lhs) == Some(holder) => Some(rhs),
                    _ => None,
                })
            } else {
                body.first().copied()
            };
            let Some(v) = value else { return };
            values.push(v);
        }
        if values.len() < 2 {
            if assigns {
                self.add(MissingElse, e.span)
            }
            return;
        }

        let mut different_source = false;
        for v in values.into_iter().filter(|v| !v.span.from_expansion()) {
            if let E::AddrOf(hir::BorrowKind::Ref, _, to) = v.kind {
                if let Some(id) = self.name(to) {
                    let input = self.body.params.iter().any(|p| {
                        !p.pat
                            .walk_short(|q| !matches!(q.kind, P::Binding(_, x, _, _) if x == id))
                    });
                    if !input {
                        self.add(ChosenLocal, v.span);
                        different_source = true;
                    }
                }
            } else if self.types.expr_ty(v).is_ref() && self.name(v).is_some() {
                self.add(ExistingReference, v.span);
                different_source = true;
            }
        }
        if different_source {
            return;
        }
        let count = root.stmts.len() + usize::from(root.expr.is_some()) - (i + 1);
        let end = root.expr.or_else(|| root.stmts.last().and_then(expr));
        let operand = end.and_then(|call| match call.kind {
            E::Call(_, args) if args.len() == 1 => self.name(&args[0]),
            E::MethodCall(_, to, [], _) => self.name(to),
            _ => None,
        });
        if count != 1 || operand != Some(holder) {
            self.add(ChosenUse, e.span)
        }
    }
}
