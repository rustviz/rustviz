//! Only direct borrows of named whole values and builtin pointer
//! dereferences. A method must consume the freshly borrowed receiver.
use super::*;
use crate::steps::history::{Access, BorrowKind};

pub(in crate::steps) fn access(kind: mir::BorrowKind, p: Place<'_>, at: Span) -> Check<Access> {
    let kind = match kind {
        mir::BorrowKind::Shared => BorrowKind::Shared,
        mir::BorrowKind::Mut {
            kind: mir::MutBorrowKind::Default,
        } => BorrowKind::Mutable,
        mir::BorrowKind::Mut {
            kind: mir::MutBorrowKind::TwoPhaseBorrow,
        } => BorrowKind::Reserved,
        _ => return Err((UnsupportedValue, at)),
    };
    let through = match p.projection.as_ref() {
        [] => false,
        [mir::ProjectionElem::Deref] => true,
        _ => return Err((Projection, at)),
    };
    Ok(Access { kind, through })
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Receiver {
    mode: BorrowKind,
    direct: bool,
}

// Check the two types at each Ref, including scratch reborrows.
// A receiver needs a fresh Ref of a named place or of a temporary
// holding just such a Ref. A reservation must go straight to a call.
pub(super) fn check<'tcx>(
    b: &Body<'tcx>,
    dst: mir::Local,
    kind: mir::BorrowKind,
    p: Place<'tcx>,
    at: Span,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
    temporary: bool,
) -> Check<()> {
    let mode = access(kind, p, at)?;
    let decl = &b.local_decls[p.local];
    let named = decl.is_user_variable() || (1..=b.arg_count).contains(&p.local.index());
    let ty::Ref(_, target, mutable) = *b.local_decls[dst].ty.kind() else {
        return Err((Type, at));
    };
    if mutable.is_mut() != (mode.kind != BorrowKind::Shared) {
        return Err((Type, at));
    }
    if mode.through {
        let ty::Ref(_, inner, pointer) = *decl.ty.kind() else {
            return Err((Projection, at));
        };
        if inner != target || (mutable.is_mut() && !pointer.is_mut()) {
            return Err((Projection, at));
        }
    } else if !(named || temporary) || decl.ty.is_ref() || target != decl.ty {
        return Err((UnsupportedValue, at));
    }
    let address = receivers
        .get(&p.local)
        .is_some_and(|r| r.direct && r.mode != BorrowKind::Reserved);
    if (named || address || temporary) && !b.local_decls[dst].is_user_variable() {
        receivers.insert(
            dst,
            Receiver {
                mode: mode.kind,
                direct: named || temporary,
            },
        );
    }
    Ok(())
}

pub(super) fn method<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
) -> bool {
    if id.is_local() || tcx.def_kind(id) != DefKind::AssocFn {
        return false;
    }
    let Some(first) = args.first() else {
        return false;
    };
    let Operand::Move(p) = first.node else {
        return false;
    };
    let Some(local) = p.as_local() else {
        return false;
    };
    let Some(&receiver) = receivers.get(&local) else {
        return false;
    };
    let ty::Ref(_, base, mutable) = *b.local_decls[local].ty.kind() else {
        return false;
    };
    let ty::Adt(adt, actual) = *base.kind() else {
        return false;
    };
    let sig = tcx
        .fn_sig(id)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    if sig.output() != dest
        || sig.inputs().len() != args.len()
        || !sig.inputs().iter().zip(args).all(|(&formal, arg)| {
            let given = arg.node.ty(&b.local_decls, tcx);
            match (formal.kind(), given.kind()) {
                (ty::Ref(_, a, m), ty::Ref(_, t, n)) => a == t && m == n,
                _ => formal == given,
            }
        })
    {
        return false;
    }
    let string = Some(adt.did()) == tcx.lang_items().string() && actual.is_empty();
    let vector = tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) && actual.len() == 2;
    let mode = receiver.mode;
    let shared = !mutable.is_mut() && mode == BorrowKind::Shared;
    let reserved = mutable.is_mut() && mode == BorrowKind::Reserved;
    let ok = if Some(id) == tcx.lang_items().clone_fn() {
        string
            && shared
            && args.len() == 1
            && params.len() == 1
            && params[0].as_type() == Some(base)
            && dest == base
    } else if let Some(imp) = tcx.inherent_impl_of_assoc(id) {
        if params != actual || tcx.type_of(imp).instantiate(tcx, params).skip_norm_wip() != base {
            return false;
        }
        match sig.inputs() {
            [_] => {
                (string || vector)
                    && shared
                    && match tcx.item_name(id).as_str() {
                        "len" => dest == tcx.types.usize,
                        "is_empty" => dest == tcx.types.bool,
                        _ => false,
                    }
            }
            [_, extra] if reserved && dest.is_unit() => {
                (string
                    && tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_push_str"), id)
                    && matches!(extra.kind(),ty::Ref(_,t,mir::Mutability::Not) if t.is_str()))
                    || (tcx.item_name(id).as_str() == "push"
                        && ((string && *extra == tcx.types.char)
                            || (vector && actual[0].as_type() == Some(*extra))))
            }
            _ => false,
        }
    } else {
        false
    };
    ok && receivers.remove(&local) == Some(receiver)
}
