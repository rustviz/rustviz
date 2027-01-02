//! Written operations with argument positions. An index can have
//! zero, one or two written bounds, even though the instruction
//! always takes one key. Both membership and the search for a
//! specific notice use these positions.
use super::*;

pub(in crate::steps) enum Application<'tcx> {
    Function(&'tcx hir::Expr<'tcx>, &'tcx [hir::Expr<'tcx>]),
    Method(&'tcx hir::Expr<'tcx>, &'tcx [hir::Expr<'tcx>]),
    Index {
        object: &'tcx hir::Expr<'tcx>,
        key: &'tcx hir::Expr<'tcx>,
        brackets: Span,
        bounds: Option<&'tcx [hir::ExprField<'tcx>]>,
    },
}

impl<'tcx> Application<'tcx> {
    pub(in crate::steps) fn read(
        types: &ty::TypeckResults<'tcx>,
        e: &hir::Expr<'tcx>,
    ) -> Option<Self> {
        // Macro expansions have their own readers. Only built-in
        // arithmetic is a calculation. A resolved operator is a call.
        if e.span.from_expansion() {
            return None;
        }
        match e.kind {
            E::Call(path, args) => Some(Self::Function(path, args)),
            E::MethodCall(_, object, args, _) => Some(Self::Method(object, args)),
            E::Binary(_, left, right) | E::AssignOp(_, left, right) => {
                types.type_dependent_def_id(e.hir_id)?;
                Some(Self::Method(left, std::slice::from_ref(right)))
            }
            E::Index(object, key, brackets) => {
                // A built-in subscript has the same input positions
                // as an overloaded one. Only the latter makes a call.
                Some(Self::Index {
                    object,
                    key,
                    brackets,
                    // Even a range outside the drawing rules can carry
                    // a visible choice. Its type is checked separately.
                    bounds: match key.kind {
                        E::Struct(_, fields, hir::StructTailExpr::None)
                            if matches!(
                                key.span.ctxt().outer_expn_data().kind,
                                rustc_span::ExpnKind::Desugaring(
                                    rustc_span::DesugaringKind::RangeExpr
                                )
                            ) =>
                        {
                            Some(fields)
                        }
                        _ => None,
                    },
                })
            }
            _ => None,
        }
    }
}
