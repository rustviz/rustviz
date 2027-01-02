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
pub(super) enum Receiver {
    // A selected place needs its own borrow before it is a receiver.
    Selected,
    // A stored literal permits an adjustment. The address proof
    // still needs the constant and both region edges.
    Literal,
    Address(BorrowKind),
    Adjusted(BorrowKind),
}

impl Receiver {
    fn reborrow(self, mode: BorrowKind) -> Option<Self> {
        match self {
            Self::Selected if mode == BorrowKind::Shared => Some(Self::Address(mode)),
            Self::Address(BorrowKind::Shared | BorrowKind::Mutable) | Self::Literal => {
                Some(Self::Adjusted(mode))
            }
            _ => None,
        }
    }

    pub(super) fn accepts(self, expected: BorrowKind) -> bool {
        matches!(self, Self::Address(mode) | Self::Adjusted(mode) if mode == expected)
    }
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
pub(in crate::steps) fn pushed_clone<'tcx>(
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
    temporary: bool,
    receivers: &mut BTreeMap<mir::Local, Receiver>,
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
        if !same(tcx, inner, target) || (mutable.is_mut() && !pointer.is_mut()) {
            return Err((Projection, at));
        }
    } else if !(named || temporary)
        || decl.ty.is_ref() && (!temporary || mutable.is_mut())
        || !same(tcx, target, decl.ty)
    {
        return Err((UnsupportedValue, at));
    }
    if dst.index() > b.arg_count && !b.local_decls[dst].is_user_variable() {
        let receiver = if named || temporary {
            Some(Receiver::Address(mode.kind))
        } else {
            receivers.get(&p.local).and_then(|r| r.reborrow(mode.kind))
        };
        if let Some(r) = receiver {
            receivers.insert(dst, r);
        }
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

// A str receiver may be a previous call result or a literal.
// Allow exactly a shared input, and for trim require the same
// late-bound lifetime in the output. The replay checks every
// actual region and the producer of the receiver at this call.
