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

/// Inherent operations on str. Classification by definition only.
/// The two readers still check their own applications and operands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Text {
    Length,
    Empty,
    Trim,
    Search,
}

impl Text {
    pub(super) fn of(tcx: TyCtxt<'_>, id: DefId) -> Option<Self> {
        if id.is_local() || tcx.def_kind(id) != rustc_hir::def::DefKind::AssocFn {
            return None;
        }
        let owner = tcx.inherent_impl_of_assoc(id)?;
        if !tcx
            .type_of(owner)
            .instantiate_identity()
            .skip_norm_wip()
            .is_str()
        {
            return None;
        }
        match tcx.item_name(id).as_str() {
            "len" => Some(Self::Length),
            "is_empty" => Some(Self::Empty),
            "contains" | "starts_with" | "ends_with" => Some(Self::Search),
            _ if tcx.is_diagnostic_item(rustc_span::Symbol::intern("str_trim"), id) => {
                Some(Self::Trim)
            }
            _ => None,
        }
    }
}
