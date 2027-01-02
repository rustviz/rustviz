//! Recover the written operands of an operation at its HIR node.
//! Check the same positions for a notice as for a drawn call.
//! Only a compiler-created range can expose its fields in brackets.
use rustc_hir::{self as hir, ExprKind as E};
use rustc_middle::ty::TypeckResults;
use rustc_span::{DesugaringKind, Span};

pub(super) enum Head<'tcx> {
    Function,
    Method(Span),
    Operator(Span),
    Index(Span, &'tcx hir::Expr<'tcx>),
}

pub(super) struct Application<'tcx> {
    pub head: Head<'tcx>,
    pub prefix: &'tcx hir::Expr<'tcx>,
    pub arguments: Vec<&'tcx hir::Expr<'tcx>>,
}

impl<'tcx> Application<'tcx> {
    pub fn find(types: &TypeckResults<'tcx>, e: &hir::Expr<'tcx>) -> Option<Self> {
        if e.span.from_expansion() {
            return None;
        }
        let (head, prefix, arguments) = match e.kind {
            E::Call(path, args) => (Head::Function, path, args.iter().collect()),
            E::MethodCall(seg, base, args, _) => {
                (Head::Method(seg.ident.span), base, args.iter().collect())
            }
            E::Binary(op, base, rhs) if types.type_dependent_def_id(e.hir_id).is_some() => {
                (Head::Operator(op.span), base, vec![rhs])
            }
            E::AssignOp(op, base, rhs) if types.type_dependent_def_id(e.hir_id).is_some() => {
                (Head::Operator(op.span), base, vec![rhs])
            }
            E::Index(base, key, span) if types.type_dependent_def_id(e.hir_id).is_some() => {
                let args = match key.kind {
                    E::Struct(_, fields, hir::StructTailExpr::None)
                        if key.span.is_desugaring(DesugaringKind::RangeExpr) =>
                    {
                        fields.iter().map(|f| f.expr).collect()
                    }
                    _ => vec![key],
                };
                (Head::Index(span, key), base, args)
            }
            _ => return None,
        };
        Some(Self {
            head,
            prefix,
            arguments,
        })
    }

    pub fn restricted_position(&self, types: &TypeckResults<'tcx>, arg: &hir::Expr<'tcx>) -> bool {
        matches!(self.head, Head::Index(..))
            || (matches!(self.head, Head::Method(_) | Head::Operator(_))
                && self.prefix.hir_id == arg.hir_id
                && types.expr_ty_adjusted(arg).is_ref())
    }

    pub fn operands(&self) -> impl Iterator<Item = &'tcx hir::Expr<'tcx>> + '_ {
        let receiver = (!matches!(self.head, Head::Function)).then_some(self.prefix);
        receiver.into_iter().chain(self.arguments.iter().copied())
    }
}
