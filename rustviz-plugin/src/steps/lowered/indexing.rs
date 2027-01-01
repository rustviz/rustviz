//! The overloaded operator must be the shared Index operation.
//! Check the instantiated receiver, key and actual result place.
use super::*;

use crate::steps::history::SliceRange;

// Identify the actual aggregate delivered to Index. RangeFrom and
// RangeTo have the same field type and arity, but opposite roles.
pub(in crate::steps) fn range<'tcx>(tcx: TyCtxt<'tcx>, key: Ty<'tcx>) -> Option<SliceRange> {
    use rustc_hir::LangItem;
    let ty::Adt(adt, args) = *key.kind() else {
        return None;
    };
    if tcx.is_lang_item(adt.did(), LangItem::RangeFull) && args.is_empty() {
        Some(SliceRange::Full)
    } else if args.len() != 1 || args[0].as_type() != Some(tcx.types.usize) {
        None
    } else if tcx.is_lang_item(adt.did(), LangItem::RangeFrom) {
        Some(SliceRange::From)
    } else if tcx.is_lang_item(adt.did(), LangItem::RangeTo) {
        Some(SliceRange::To)
    } else if tcx.is_lang_item(adt.did(), LangItem::Range) {
        Some(SliceRange::Between)
    } else {
        None
    }
}

pub(in crate::steps) fn bounds<'tcx>(tcx: TyCtxt<'tcx>, key: Ty<'tcx>) -> Option<usize> {
    range(tcx, key).map(|shape| match shape {
        SliceRange::Full => 0,
        SliceRange::From | SliceRange::To => 1,
        SliceRange::Between => 2,
    })
}

pub(in crate::steps) fn generated(at: Span) -> bool {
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
    let position = position.as_type().ok_or(bad)?;
    let element = matches!(*base.kind(), ty::Adt(adt, args)
        if tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) && args.type_at(0)==item)
        && position == tcx.types.usize;
    let text = base.is_str()
        || matches!(*base.kind(),ty::Adt(adt,_)
        if tcx.is_lang_item(adt.did(), rustc_hir::LangItem::String));
    let slice = text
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
