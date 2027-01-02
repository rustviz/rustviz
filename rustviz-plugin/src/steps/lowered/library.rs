//! Check the actual function operand at a library call. The
//! instruction reader does not consult HIR adjustments or spelling.
use super::*;
use crate::steps::history::BorrowKind;
use borrowing::Receiver;

pub(super) fn application<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
    at: Span,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
) -> bool {
    let Some(instance) = crate::steps::call_types::ordinary(tcx, id, params) else {
        return false;
    };
    let shape = instance.shape;
    if !same(tcx, shape.output(), dest)
        || classify(tcx, file, dest, at).is_err()
        || shape.inputs().len() != args.len()
    {
        return false;
    }
    for (&t, a) in shape.inputs().iter().zip(args) {
        // The extra outer reference of a pointer argument is a
        // private address. Its construction has its own proof.
        let public = match *t.kind() {
            ty::Ref(_, r, mir::Mutability::Not) if r.is_ref() => r,
            _ => t,
        };
        if !same(tcx, t, a.node.ty(&b.local_decls, tcx))
            || classify(tcx, file, public, a.span).is_err()
        {
            return false;
        }
    }
    if tcx.def_kind(id) != DefKind::AssocFn || !tcx.associated_item(id).is_method() {
        return !id.is_local();
    }
    let Some(first) = args.first() else {
        return false;
    };
    let input = first.node.ty(&b.local_decls, tcx);
    let owner = match tcx.def_kind(tcx.parent(id)) {
        DefKind::Impl { of_trait: false } => tcx
            .type_of(tcx.parent(id))
            .instantiate(tcx, params)
            .skip_norm_wip(),
        DefKind::Trait => match params.first().and_then(|a| a.as_type()) {
            Some(t) => t,
            None => return false,
        },
        _ => return false,
    };
    if same(tcx, owner, input) {
        return true; // Self by value, even if Self is a shared pointer
    }
    let ty::Ref(_, base, mode) = *input.kind() else {
        return false;
    };
    if !same(tcx, base, owner) {
        return false;
    }
    match &first.node {
        // A function path can supply an existing address directly.
        Operand::Copy(p) => {
            !mode.is_mut()
                && p.as_local().is_some_and(|v| {
                    b.local_decls[v].is_user_variable() || (1..=b.arg_count).contains(&v.index())
                })
        }
        Operand::Constant(_) => !mode.is_mut() && base.is_str(),
        Operand::Move(p) => p
            .as_local()
            .and_then(|l| receivers.remove(&l))
            .is_some_and(|r| {
                if mode.is_mut() {
                    r.accepts(BorrowKind::Reserved) || r.accepts(BorrowKind::Mutable)
                } else {
                    r.accepts(BorrowKind::Shared)
                        || matches!(r, Receiver::Selected | Receiver::Literal)
                }
            }),
        _ => false,
    }
}
