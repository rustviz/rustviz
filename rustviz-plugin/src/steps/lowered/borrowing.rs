//! Borrow a binding, a field, or a builtin dereference. A method
//! takes Self itself, a fresh loan or a saved pointer checked during replay.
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
        || !fields.iter().all(|x| {
            matches!(
                x,
                mir::ProjectionElem::Field(..) | mir::ProjectionElem::Downcast(..)
            )
        })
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

// Only the successful chain clone -> conversion -> push_str ->
// drop can borrow an unnamed String. The instruction pass checks
// the call types. Replay follows each pointer operand on the chain.
fn pushed_clone<'tcx>(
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
    subjects: &Subjects,
) -> Check<()> {
    let at = b.source_info(loc).span;
    let mode = access(kind, p, at)?;
    let decl = &b.local_decls[p.local];
    let named = decl.is_user_variable() || (1..=b.arg_count).contains(&p.local.index());
    let ty::Ref(_, target, mutable) = *b.local_decls[dst].ty.kind() else {
        return Err((Type, at));
    };
    if mutable.is_mut() != (mode.kind != BorrowKind::Shared) {
        return Err((Type, at));
    }
    if subjects.contains_key(&p.local) {
        let adjustable = match *decl.ty.kind() {
            ty::Ref(_, _, m) => m.is_mut() && mode.through,
            _ => decl.mutability.is_mut() && !mode.through,
        };
        if !b.local_decls[dst].is_user_variable()
            || subject_field(tcx, b, p, subjects) != Some(target)
            || mutable.is_mut() && !adjustable
        {
            return Err((Projection, at));
        }
    } else if mode.through {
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
    } else {
        // Replay must also find the successful call producing
        // this scratch, the use as a slice and the retained drop.
        let temporary = !named
            && mode.direct_shared()
            && matches!(decl.ty.kind(),ty::Adt(def,args) if args.is_empty() && Some(def.did())==tcx.lang_items().string())
            && pushed_clone(tcx, b, loc.block, p.local);
        if !(named || temporary) || decl.ty.is_ref() || target != decl.ty {
            return Err((UnsupportedValue, at));
        }
    }
    let address = receivers
        .get(&p.local)
        .is_some_and(|r| r.direct && r.mode != BorrowKind::Reserved);
    if (named || address) && dst.index() > b.arg_count && !b.local_decls[dst].is_user_variable() {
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
        tcx.item_name(id) == rustc_span::sym::len
            && sig.output() == tcx.types.usize
            && dest == sig.output()
    }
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
    let sig = bound.skip_binder();
    let output = if tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id) {
        params.is_empty()
            && matches!(*base.kind(), ty::Adt(d,args) if Some(d.did())==tcx.lang_items().string() && args.is_empty())
            && matches!(sig.inputs(),[receiver] if matches!((receiver.kind(),sig.output().kind()),
                 (ty::Ref(a,_,mir::Mutability::Not),ty::Ref(b,t,mir::Mutability::Not)) if a==b && t.is_str()))
            && matches!(dest.kind(),ty::Ref(_,t,mir::Mutability::Not) if t.is_str())
    } else {
        independent(tcx, file, bound, first.span).is_ok() && sig.output() == dest
    };
    if !output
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
