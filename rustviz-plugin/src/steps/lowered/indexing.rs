//! The overloaded operator must be the shared Index operation.
//! Check the instantiated receiver, key and actual result place.
use super::*;

// Only these two records can travel as a single key from an
// aggregate instruction to Index. They contain no references.
pub(in crate::steps) fn bounds<'tcx>(tcx: TyCtxt<'tcx>, key: Ty<'tcx>) -> Option<usize> {
    use rustc_hir::LangItem;
    let ty::Adt(adt, args) = *key.kind() else {
        return None;
    };
    if tcx.is_lang_item(adt.did(), LangItem::RangeFull) && args.is_empty() {
        Some(0)
    } else if tcx.is_lang_item(adt.did(), LangItem::Range)
        && args.len() == 1
        && args.type_at(0) == tcx.types.usize
    {
        Some(2)
    } else {
        None
    }
}

pub(super) fn generated(at: Span) -> bool {
    matches!(
        at.ctxt().outer_expn_data().kind,
        rustc_span::ExpnKind::Desugaring(rustc_span::DesugaringKind::RangeExpr)
    )
}

pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    receiver: &Operand<'tcx>,
    key: &Operand<'tcx>,
    result: Ty<'tcx>,
    at: Span,
) -> Check<()> {
    let bad = (Call, at);
    let [base, position] = params[..] else {
        return Err(bad);
    };
    let base = base.as_type().ok_or(bad)?;
    let ty::Ref(_, item, mir::Mutability::Not) = *result.kind() else {
        return Err(bad);
    };
    let ty::Adt(adt, args) = *base.kind() else {
        return Err(bad);
    };
    let position = position.as_type().ok_or(bad)?;
    let element = tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())
        && args.type_at(0) == item
        && position == tcx.types.usize;
    let slice = tcx.is_lang_item(adt.did(), rustc_hir::LangItem::String)
        && item.is_str()
        && bounds(tcx, position).is_some()
        && matches!(key, Operand::Move(p) if p.projection.is_empty());
    if id.is_local()
        || tcx.def_kind(id) != DefKind::AssocFn
        || tcx.trait_of_assoc(id) != tcx.lang_items().index_trait()
        || tcx.item_name(id).as_str() != "index"
        || !(element || slice)
        || !matches!(receiver, Operand::Move(p) if p.projection.is_empty())
        || !matches!(*receiver.ty(&b.local_decls, tcx).kind(),
            ty::Ref(_, target, mir::Mutability::Not) if target == base)
        || key.ty(&b.local_decls, tcx) != position
    {
        return Err(bad);
    }
    let sig = tcx
        .fn_sig(id)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    if !matches!((*sig.inputs()[0].kind(), *sig.output().kind()),
        (ty::Ref(x, t, mir::Mutability::Not), ty::Ref(y, _, mir::Mutability::Not))
            if x == y && t == base)
    {
        return Err(bad);
    }
    Ok(())
}
