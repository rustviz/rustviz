//! Borrow a binding, one of its fields, or a builtin dereference.
//! A method takes Self itself or a fresh borrow of it.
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
    let through = p.is_indirect();
    let fields = &p.projection[usize::from(through)..];
    if (through && !matches!(p.projection.first(), Some(mir::ProjectionElem::Deref)))
        || !fields
            .iter()
            .all(|x| matches!(x, mir::ProjectionElem::Field(..)))
    {
        return Err((Projection, at));
    }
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
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    dst: mir::Local,
    kind: mir::BorrowKind,
    p: Place<'tcx>,
    at: Span,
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
        let selected = if p.projection.len() == 1 {
            inner
        } else {
            member(tcx, b, p).ok_or((Projection, at))?.2
        };
        if selected != target || (mutable.is_mut() && !pointer.is_mut()) {
            return Err((Projection, at));
        }
    } else if !p.projection.is_empty() {
        let (_, _, inner) = member(tcx, b, p).ok_or((Projection, at))?;
        if !named || inner != target || (mutable.is_mut() && !decl.mutability.is_mut()) {
            return Err((Projection, at));
        }
    } else if !named || decl.ty.is_ref() || target != decl.ty {
        return Err((UnsupportedValue, at));
    }
    let address = receivers
        .get(&p.local)
        .is_some_and(|r| r.direct && r.mode != BorrowKind::Reserved);
    if (named || address) && !b.local_decls[dst].is_user_variable() {
        receivers.insert(
            dst,
            Receiver {
                mode: mode.kind,
                direct: named,
            },
        );
    }
    Ok(())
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
                && tcx.type_of(parent).instantiate(tcx, params).skip_norm_wip() == base => {}
        DefKind::Trait if params.len() == 1 && params[0].as_type() == Some(base) => {}
        _ => return false,
    }
    let bound = tcx.fn_sig(id).instantiate(tcx, params).skip_norm_wip();
    if interface(tcx, file, bound, first.span).is_err() {
        return false;
    }
    let sig = bound.skip_binder();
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
    receivers.remove(&local).is_some_and(|r| r.mode == expected)
}
