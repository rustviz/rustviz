//! Direct borrows of whole values, builtin pointer dereferences and
//! one field returned through a shared input. A method consumes
//! a fresh loan or a saved pointer checked during operand replay.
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

// A projection through a shared parameter is an untracked
// reborrow. It must supply a reference to the declared field type.
fn check_field<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    dst: mir::Local,
    kind: mir::BorrowKind,
    p: Place<'tcx>,
    at: Span,
) -> Check<()> {
    let bad = (Projection, at);
    let [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(i, field)] = p.projection.as_ref()
    else {
        return Err(bad);
    };
    if kind != mir::BorrowKind::Shared
        || !(1..=b.arg_count).contains(&p.local.index())
        || (dst != mir::RETURN_PLACE
            && (dst.index() <= b.arg_count || b.local_decls[dst].is_user_variable()))
    {
        return Err(bad);
    }
    let ty::Ref(_, base, mir::Mutability::Not) = *b.local_decls[p.local].ty.kind() else {
        return Err(bad);
    };
    let ty::Adt(adt, args) = *base.kind() else {
        return Err(bad);
    };
    if !adt.is_struct() || !adt.did().is_local() || !args.is_empty() {
        return Err(bad);
    }
    let declared = adt
        .non_enum_variant()
        .fields
        .get(*i)
        .ok_or(bad)?
        .ty(tcx, args);
    // The projected address always has the declared field type.
    // Only a private &String can supply a different return type.
    let ty::Ref(_, result, mir::Mutability::Not) = *b.return_ty().kind() else {
        return Err(bad);
    };
    let slice = dst != mir::RETURN_PLACE
        && result.is_str()
        && matches!(declared.kind(), ty::Adt(adt, args)
            if args.is_empty() && Some(adt.did()) == tcx.lang_items().string());
    if *field != declared
        || !matches!(*b.local_decls[dst].ty.kind(), ty::Ref(_, target, mir::Mutability::Not)
            if target == declared)
        || (result != declared && !slice)
    {
        return Err(bad);
    }
    Ok(())
}

// Only the successful chain clone -> conversion -> push_str ->
// drop can borrow an unnamed String. The instruction pass checks
// the call types. Replay follows each pointer operand on the chain.
pub(super) fn pushed_clone<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    block: mir::BasicBlock,
    owner: mir::Local,
) -> bool {
    let [producer] = *b.basic_blocks.predecessors()[block].as_slice() else {
        return false;
    };
    let T::Call {
        func: Operand::Constant(make),
        destination,
        target: Some(here),
        ..
    } = &b[producer].terminator().kind
    else {
        return false;
    };
    let T::Call {
        call_source: mir::CallSource::OverloadedOperator,
        target: Some(push),
        ..
    } = &b[block].terminator().kind
    else {
        return false;
    };
    let T::Call {
        func: Operand::Constant(use_slice),
        target: Some(end),
        ..
    } = &b[*push].terminator().kind
    else {
        return false;
    };
    *here == block
        && destination.as_local() == Some(owner)
        && matches!(*make.const_.ty().kind(), ty::FnDef(def, _) if Some(def)==tcx.lang_items().clone_fn())
        && matches!(*use_slice.const_.ty().kind(), ty::FnDef(def, _) if tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_push_str"),def))
        && matches!(&b[*end].terminator().kind,T::Drop{place,replace:false,..} if place.as_local()==Some(owner))
}

// Distinguish a fresh loan from a saved &T.
// Check the two types at each Ref, including scratch reborrows.
// A receiver needs a fresh Ref of a named place or of a temporary
// holding just such a Ref. A reservation must go straight to a call.
pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    dst: mir::Local,
    kind: mir::BorrowKind,
    p: Place<'tcx>,
    loc: mir::Location,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
    temporary: bool,
) -> Check<()> {
    let at = b.source_info(loc).span;
    if p.projection.len() > 1 {
        check_field(tcx, b, dst, kind, p, at)?;
        return Ok(());
    }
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
    } else {
        // Replay must also find the successful call producing
        // this scratch, the use as a slice and the retained drop.
        let clone = !named
            && mode.direct_shared()
            && matches!(decl.ty.kind(),ty::Adt(def,args) if args.is_empty() && Some(def.did())==tcx.lang_items().string())
            && pushed_clone(tcx, b, loc.block, p.local);
        if !(named || temporary || clone) || decl.ty.is_ref() || target != decl.ty {
            return Err((UnsupportedValue, at));
        }
    }
    let address = receivers
        .get(&p.local)
        .is_some_and(|r| r.direct && r.mode != BorrowKind::Reserved);
    if (named || address || temporary)
        && dst.index() > b.arg_count
        && !b.local_decls[dst].is_user_variable()
    {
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

// A str receiver may be a previous call result or a literal.
// Allow exactly a shared input, and for trim require the same
// late-bound lifetime in the output. The replay checks every
// actual region and the producer of the receiver at this call.
pub(super) fn str_call<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
) -> bool {
    let [arg] = args else {
        return false;
    };
    if id.is_local() || tcx.def_kind(id) != DefKind::AssocFn || !params.is_empty() {
        return false;
    }
    let Some(imp) = tcx.inherent_impl_of_assoc(id) else {
        return false;
    };
    if !tcx
        .type_of(imp)
        .instantiate_identity()
        .skip_norm_wip()
        .is_str()
    {
        return false;
    }
    let sig = tcx
        .fn_sig(id)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    let [formal] = sig.inputs() else {
        return false;
    };
    let ty::Ref(r, view, mir::Mutability::Not) = *formal.kind() else {
        return false;
    };
    if !view.is_str()
        || !matches!(arg.node.ty(&b.local_decls, tcx).kind(),
        ty::Ref(_, t, mir::Mutability::Not) if *t == view)
    {
        return false;
    }
    if tcx.is_diagnostic_item(rustc_span::Symbol::intern("str_trim"), id) {
        matches!(*sig.output().kind(), ty::Ref(s, t, mir::Mutability::Not) if s == r && t == view)
            && matches!(*dest.kind(), ty::Ref(_, t, mir::Mutability::Not) if t == view)
    } else {
        let expected = match tcx.item_name(id).as_str() {
            "len" => tcx.types.usize,
            "is_empty" => tcx.types.bool,
            _ => return false,
        };
        sig.output() == expected && dest == expected
    }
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
    let slice = tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id);
    if (!slice && sig.output() != dest)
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
            [receiver] if slice => {
                string
                    && shared
                    && params.is_empty()
                    && matches!((receiver.kind(),sig.output().kind()), (ty::Ref(a,_,_),ty::Ref(b,t,mir::Mutability::Not)) if a==b && t.is_str())
                    && matches!(dest.kind(),ty::Ref(_,t,mir::Mutability::Not) if t.is_str())
            }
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
