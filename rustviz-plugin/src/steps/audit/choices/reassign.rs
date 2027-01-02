//! Start at the exact assignment in the refusal. Find a containing
//! call with a previous input that reborrows through that binding.
//! The source reader's slots, ordering and assignment log aren't used.
use super::{hir, Scan, E};
use hir::{def::Res, Expr, HirId, Node, UnOp::Deref};
use rustc_middle::ty::{
    self,
    adjustment::{Adjust, AutoBorrow, DerefAdjustKind},
};

fn local(e: &Expr<'_>) -> Option<HirId> {
    let E::Path(hir::QPath::Resolved(_, path)) = e.kind else {
        return None;
    };
    let Res::Local(id) = path.res else {
        return None;
    };
    Some(id)
}

impl Scan<'_, '_> {
    fn through(&self, e: &Expr<'_>, id: HirId) -> bool {
        let same = |base: &Expr<'_>| local(base) == Some(id);
        let borrowed = || {
            self.types
                .expr_adjustments(e)
                .iter()
                .any(|step| matches!(step.kind, Adjust::Borrow(AutoBorrow::Ref(_))))
        };
        match e.kind {
            E::Path(..) => {
                same(e)
                    && borrowed()
                    && self
                        .types
                        .expr_adjustments(e)
                        .first()
                        .is_some_and(|a| matches!(a.kind, Adjust::Deref(DerefAdjustKind::Builtin)))
            }
            E::Unary(Deref, base) => same(base) && borrowed(),
            E::AddrOf(hir::BorrowKind::Ref, _, place) => {
                matches!(place.kind, E::Unary(Deref, base) if same(base))
            }
            E::Block(block, None) => block.expr.is_some_and(|tail| self.through(tail, id)),
            E::If(_, yes, Some(no)) => self.through(yes, id) || self.through(no, id),
            E::Match(_, arms, hir::MatchSource::Normal) => {
                arms.iter().any(|arm| self.through(arm.body, id))
            }
            _ => false,
        }
    }

    pub(super) fn replaces_earlier_input(&self, write: &Expr<'_>, target: &Expr<'_>) -> bool {
        let Some(id) = local(target) else {
            return false;
        };
        if !matches!(
            self.types.expr_ty(target).kind(),
            ty::Ref(_, _, hir::Mutability::Mut)
        ) {
            return false;
        }
        let mut child = write.hir_id;
        for (parent, node) in self.tcx.hir_parent_iter(write.hir_id) {
            let input = child;
            child = parent;
            let Node::Expr(call) = node else { continue };
            let (receiver, args) = match call.kind {
                E::Call(f, args) => {
                    let E::Path(ref q) = f.kind else { continue };
                    let callee = self.types.qpath_res(q, f.hir_id);
                    if !matches!(callee, Res::Def(hir::def::DefKind::Fn, _)) {
                        continue;
                    }
                    (None, args)
                }
                E::MethodCall(_, receiver, args, _) => (Some(receiver), args),
                _ => continue,
            };
            let Some(n) = args.iter().position(|a| a.hir_id == input) else {
                continue;
            };
            if receiver
                .into_iter()
                .chain(&args[..n])
                .any(|a| self.through(a, id))
            {
                return true;
            }
        }
        false
    }
}
