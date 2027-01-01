//! Only direct borrows of named whole values and builtin pointer
//! dereferences. A method takes Self itself or a fresh borrow of it.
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
    literal: bool,
}

impl Receiver {
    // A stored literal can supply a reborrow of str. The address
    // proof still needs that constant and both region edges.
    pub(super) fn literal() -> Self {
        Self {
            mode: BorrowKind::Shared,
            direct: true,
            literal: true,
        }
    }
}

// Check the two types at each Ref, including scratch reborrows.
// A receiver needs a fresh Ref of a named place or of a temporary
// holding just such a Ref. A reservation must go straight to a call.
pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    dst: mir::Local,
    kind: mir::BorrowKind,
    p: Place<'tcx>,
    at: Span,
    temporary: bool,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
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
        if !same(tcx, inner, target) || (mutable.is_mut() && !pointer.is_mut()) {
            return Err((Projection, at));
        }
    } else if !(named || temporary)
        || decl.ty.is_ref() && (!temporary || mutable.is_mut())
        || !same(tcx, target, decl.ty)
    {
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
                literal: false,
            },
        );
    }
    Ok(())
}

// Binary operator traits take Rhs in addition to Self. The
// interface check still requires both actual arguments, the binder
// of each address and the result of the resolved item.
pub(super) fn binary(tcx: TyCtxt<'_>, parent: DefId, params: ty::GenericArgsRef<'_>) -> bool {
    params.len() == 2
        && params[1].as_type().is_some()
        && (tcx.is_lang_item(parent, rustc_hir::LangItem::PartialEq)
            || tcx.is_lang_item(parent, rustc_hir::LangItem::PartialOrd)
            || tcx.is_lang_item(parent, rustc_hir::LangItem::Add)
            || tcx.is_lang_item(parent, rustc_hir::LangItem::AddAssign))
}

pub(super) fn method<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
) -> bool {
    if tcx.def_kind(id) != DefKind::AssocFn
        || !tcx.associated_item(id).is_method()
        || !tcx.generics_of(id).own_params.is_empty()
    {
        return false;
    }
    let Some(first) = args.first() else {
        return false;
    };
    let input = first.node.ty(&b.local_decls, tcx);
    let base = match *input.kind() {
        ty::Ref(_, referent, _) => referent,
        _ => input,
    };
    // Recover Self from the actual FnDef. In particular, moving
    // a freshly made pointer to a by-value method is insufficient.
    let parent = tcx.parent(id);
    match tcx.def_kind(parent) {
        DefKind::Impl { of_trait: false }
            if params.iter().all(|a| a.as_type().is_some())
                && same(
                    tcx,
                    tcx.type_of(parent).instantiate(tcx, params).skip_norm_wip(),
                    base,
                ) => {}
        DefKind::Trait
            if (params.len() == 1 || binary(tcx, parent, params))
                && params[0].as_type().is_some_and(|t| same(tcx, t, base)) => {}
        _ => return false,
    }
    let Some(bound) = crate::steps::call_types::signature(tcx, id, params) else {
        return false;
    };
    if interface(tcx, file, bound, first.span, true).is_err() {
        return false;
    }
    let sig = tcx.instantiate_bound_regions_with_erased(bound);
    if !same(tcx, sig.output(), dest)
        || sig.inputs().len() != args.len()
        || !sig.inputs().iter().zip(args).all(|(&formal, arg)| {
            let given = arg.node.ty(&b.local_decls, tcx);
            same(tcx, formal, given)
        })
    {
        return false;
    }
    // With Self itself the ordinary operand walk must find the
    // move or copy at its producer. A reference needs the fresh
    // Ref instruction, with both phases if it grants write access.
    let ty::Ref(_, _, mutable) = *input.kind() else {
        return true;
    };
    let Operand::Move(p) = first.node else {
        return false;
    };
    let Some(local) = p.as_local() else {
        return false;
    };
    let expected = if mutable.is_mut() {
        BorrowKind::Reserved
    } else {
        BorrowKind::Shared
    };
    receivers
        .remove(&local)
        .is_some_and(|r| !r.literal && r.mode == expected)
}
