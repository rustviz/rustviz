//! A projection can mention a reference even when its value is a
//! closed type. Normalize only the result and preserve the original
//! instantiated regions of every argument.
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};

pub(super) fn signature<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
) -> Option<ty::PolyFnSig<'tcx>> {
    let instance = tcx.fn_sig(id).instantiate(tcx, params);
    let bound = instance.skip_norm_wip();
    if !matches!(bound.skip_binder().output().kind(), ty::Alias(_)) {
        return Some(bound);
    }
    let normalized = tcx
        .try_normalize_erasing_regions(ty::TypingEnv::fully_monomorphized(), instance)
        .ok()?;
    let result = normalized.skip_binder().output();
    if result.walk().any(|a| a.as_region().is_some()) || matches!(result.kind(), ty::Alias(_)) {
        return None;
    }
    Some(bound.map_bound(|sig| ty::FnSig {
        inputs_and_output: tcx.mk_type_list_from_iter(sig.inputs().iter().copied().chain([result])),
        ..sig
    }))
}
