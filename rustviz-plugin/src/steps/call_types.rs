//! A projection can mention a reference even when its value is a
//! closed type. Normalize only the result and preserve the original
//! instantiated regions of every argument.
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};

fn contains_alias(t: ty::Ty<'_>) -> bool {
    t.walk()
        .any(|arg| matches!(arg.as_type().map(|u| u.kind()), Some(ty::Alias(_))))
}

// A separately verified operation (notably Index) can have
// lifetime positions even when the result contains a projection.
// Keep the original signature whenever normalization would lose
// such a position.
pub(super) fn signature<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
) -> ty::PolyFnSig<'tcx> {
    let instance = tcx.fn_sig(id).instantiate(tcx, params);
    let bound = instance.skip_norm_wip();
    if !contains_alias(bound.skip_binder().output()) {
        return bound;
    }
    let Ok(normalized) =
        tcx.try_normalize_erasing_regions(ty::TypingEnv::fully_monomorphized(), instance)
    else {
        return bound;
    };
    let result = normalized.skip_binder().output();
    if result.walk().any(|a| a.as_region().is_some()) || contains_alias(result) {
        return bound;
    }
    bound.map_bound(|sig| ty::FnSig {
        inputs_and_output: tcx.mk_type_list_from_iter(sig.inputs().iter().copied().chain([result])),
        ..sig
    })
}

/// An ordinary function application. The closed shape is for
/// comparing actual values. Lifetime decisions use the original
/// signature, before erasure.
pub(super) struct Application<'tcx> {
    pub shape: ty::FnSig<'tcx>,
    pub selected: Vec<usize>,
}

/// Which outer reference inputs have the lifetime of this
/// return? This does not say where the returned address points.
pub(super) fn required(tcx: TyCtxt<'_>, id: DefId) -> Option<Vec<usize>> {
    let sig = tcx
        .fn_sig(id)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder();
    // A substituted reference can be supplied whole, inside an
    // argument, or both. Keep only the whole addresses here. The
    // other positions follow the type parameter through the value.
    if let ty::Param(_) = sig.output().kind() {
        let repeated = sig
            .inputs()
            .iter()
            .any(|t| t.walk().any(|a| a.as_type() == Some(sig.output())));
        return repeated.then(|| {
            sig.inputs()
                .iter()
                .enumerate()
                .filter_map(|(i, &t)| (t == sig.output()).then_some(i))
                .collect()
        });
    }
    let ty::Ref(result, _, mutable) = *sig.output().kind() else {
        return None;
    };
    if !matches!(
        result.kind(),
        ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), _)
    ) {
        return None;
    }
    let mut positions = Vec::new();
    for (i, t) in sig.inputs().iter().enumerate() {
        if let ty::Ref(r, _, mode) = *t.kind() {
            if r == result && mode == mutable {
                positions.push(i);
            }
        }
    }
    (!positions.is_empty()).then_some(positions)
}

/// A lifetime introduced by the function can range over complete
/// reference arguments. A substituted type carries its own
/// positions, checked by the whole-value graph. In particular a
/// reference substituted for Self may be passed by value.
pub(super) fn ordinary<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
) -> Option<Application<'tcx>> {
    if !matches!(
        tcx.def_kind(id),
        rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn
    ) || !params.iter().all(|a| a.as_type().is_some())
    {
        return None;
    }
    // Only the value-method fragment of local declarations can
    // use this route. Local reference results need their declared
    // lifetime bounds, and pointer impls need a separate header.
    if id.is_local()
        && (!tcx.generics_of(id).own_params.is_empty()
            || tcx.trait_of_assoc(id).is_some()
                && params.first().is_some_and(|a| a.expect_ty().is_ref()))
    {
        return None;
    }
    let signature = signature(tcx, id, params);
    let sig = signature.skip_binder();
    if contains_alias(sig.output())
        || !sig.is_fn_trait_compatible()
        || id.is_local() && sig.output().is_ref()
        || matches!(
            *sig.output().kind(),
            ty::Ref(_, _, rustc_hir::Mutability::Mut)
        )
        || sig.output().is_ref()
            && sig
                .inputs()
                .iter()
                .any(|t| matches!(*t.kind(), ty::Ref(_, _, rustc_hir::Mutability::Mut)))
    {
        return None;
    }
    let selected = if sig.output().is_ref() {
        required(tcx, id)?
    } else {
        vec![]
    };
    let mut seen = std::collections::BTreeSet::new();
    for t in sig.inputs_and_output {
        for (position, r) in t.walk().filter_map(|p| p.as_region()).enumerate() {
            match r.kind() {
                ty::ReErased | ty::ReVar(_) => (),
                ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), bound)
                    if position == 0 && t.is_ref() =>
                {
                    seen.insert(bound.var);
                }
                _ => return None,
            }
        }
    }
    if seen.len() != signature.bound_vars().len() {
        return None;
    }
    Some(Application {
        shape: tcx
            .erase_and_anonymize_regions(tcx.instantiate_bound_regions_with_erased(signature)),
        selected,
    })
}

/// A lone by-value literal can be delivered without materialising a
/// pointer. Neither a reborrow nor a result that uses the address
/// can omit its ordinary lifetime evidence.
pub(super) fn immediate(tcx: TyCtxt<'_>, id: DefId, result: ty::Ty<'_>) -> bool {
    !id.is_local()
        && !result.walk().any(|p| p.as_region().is_some())
        && matches!(tcx.fn_sig(id).instantiate_identity().skip_norm_wip().skip_binder().inputs(),[t] if matches!(t.kind(),ty::Param(_)))
}
