//! A choice can supply a shared reference in the small family of
//! step 28. Look for concrete violations of necessary conditions of
//! that family. Counting possible owners cannot establish exclusion.
use super::*;
use hir::{HirId, StmtKind as S};
use Notice::*;

pub(super) fn binding(p: &hir::Pat<'_>) -> Option<HirId> {
    match p.kind {
        P::Binding(_, id, _, None) => Some(id),
        _ => None,
    }
}

fn branch(e: &hir::Expr<'_>) -> bool {
    !e.span.from_expansion()
        && matches!(
            e.kind,
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix)
        )
}

fn operation<'tcx>(s: &hir::Stmt<'tcx>) -> Option<&'tcx hir::Expr<'tcx>> {
    match s.kind {
        S::Expr(e) | S::Semi(e) => Some(e),
        _ => None,
    }
}

impl<'tcx> Search<'_, 'tcx> {
    fn local(&self, e: &hir::Expr<'_>) -> Option<HirId> {
        if let E::Path(p) = e.kind {
            if let Res::Local(id) = self.types.qpath_res(&p, e.hir_id) {
                return Some(id);
            }
        }
        None
    }

    pub(super) fn binding(&mut self, l: &hir::LetStmt<'_>) {
        if !matches!(l.source, hir::LocalSource::Normal) || l.pat.span.from_expansion() {
            return;
        }
        let P::Binding(_, id, name, None) = l.pat.kind else {
            return;
        };
        if self.parameters.contains(&name.name) {
            self.record(name.span, ParameterShadow)
        }
        if l.init.is_some() {
            self.initialized.insert(id);
        }
        if matches!(self.types.pat_ty(l.pat).kind(), ty::Ref(_, _, m) if m.is_mut()) {
            self.record(l.pat.span, MutableLocal);
        }
        if let Some(e) = l.init {
            if matches!(e.kind, E::Block(..)) && self.types.expr_ty(e).is_ref() {
                self.record(e.span, ReferenceBlock);
            }
        }
    }

    pub(super) fn address(&mut self, e: &hir::Expr<'_>) {
        match e.kind {
            E::Assign(lhs, _, _)
                if self.types.expr_ty(lhs).is_ref()
                    && self
                        .local(lhs)
                        .is_some_and(|id| self.initialized.contains(&id)) =>
            {
                self.record(lhs.span, SecondReference)
            }
            E::Unary(hir::UnOp::Deref, x)
                if matches!(self.types.expr_ty(x).kind(),ty::Ref(_,_,m) if m.is_mut())
                    && self.local(x).is_some() =>
            {
                self.record(e.span, Dereference)
            }
            E::Block(..) if matches!(self.types.expr_ty(e).kind(), ty::Ref(_, _, m) if m.is_mut()) => {
                self.record(e.span, MutableBlock)
            }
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

    // Inspect the outer let and at most one following statement.
    // A separate assignment of a result or assignments in each
    // arm have the same suffix obligation.
    pub(super) fn holders(&mut self, block: &'tcx hir::Block<'tcx>) {
        for (i, s) in block.stmts.iter().enumerate() {
            let S::Let(l) = s.kind else { continue };
            let Some(id) = binding(l.pat) else { continue };
            if !self.types.pat_ty(l.pat).is_ref()
                || !matches!(l.source, hir::LocalSource::Normal)
                || l.pat.span.from_expansion()
            {
                continue;
            }
            // Keep the tail as a final operation, including when
            // it is itself the pair of assignments.
            let mut rest = block.stmts[i + 1..]
                .iter()
                .map(operation)
                .chain(block.expr.map(Some));
            let (choice, install) = if let Some(rhs) = l.init {
                (rhs, false)
            } else {
                let Some(Some(statement)) = rest.next() else {
                    continue;
                };
                match statement.kind {
                    E::Assign(left, right, _) if self.local(left) == Some(id) => (right, false),
                    _ => (statement, true),
                }
            };
            if !branch(choice) {
                continue;
            }
            let deliveries = |e: &'tcx hir::Expr<'tcx>| {
                if install {
                    self.installed(e, id)
                } else {
                    match e.kind {
                        E::Block(b, _) => b.expr,
                        _ => Some(e),
                    }
                }
            };
            let sources = match choice.kind {
                E::If(_, yes, None) if install && deliveries(yes).is_some() => {
                    self.record(choice.span, MissingElse);
                    continue;
                }
                E::If(_, a, Some(b)) => [a, b]
                    .into_iter()
                    .map(deliveries)
                    .collect::<Option<Vec<_>>>(),
                E::Match(_, arms, _) if arms.len() >= 2 => {
                    arms.iter().map(|a| deliveries(a.body)).collect()
                }
                _ => None,
            };
            let Some(sources) = sources else { continue };
            let mut blocked = false;
            for rhs in sources {
                if rhs.span.from_expansion() {
                    continue;
                }
                if self.local(rhs).is_some() && self.types.expr_ty(rhs).is_ref() {
                    self.record(rhs.span, ExistingReference);
                    blocked = true
                } else if let E::AddrOf(hir::BorrowKind::Ref, _, place) = rhs.kind {
                    if self.local(place).is_some_and(|x| !self.inputs.contains(&x)) {
                        self.record(rhs.span, ChosenLocal);
                        blocked = true
                    }
                }
            }
            let only = rest.next().flatten().filter(|_| rest.next().is_none());
            if !blocked
                && !only.is_some_and(|call| match call.kind {
                    E::Call(_, [x]) | E::MethodCall(_, x, [], _) => self.local(x) == Some(id),
                    _ => false,
                })
            {
                self.record(choice.span, ChosenUse)
            }
        }
    }

    fn installed(&self, e: &'tcx hir::Expr<'tcx>, id: HirId) -> Option<&'tcx hir::Expr<'tcx>> {
        let write = |x: &'tcx hir::Expr<'tcx>| match x.kind {
            E::Assign(lhs, rhs, _) if self.local(lhs) == Some(id) => Some(rhs),
            _ => None,
        };
        match e.kind {
            E::Block(b, _) => b
                .stmts
                .iter()
                .filter_map(operation)
                .chain(b.expr)
                .find_map(write),
            _ => write(e),
        }
    }
}
