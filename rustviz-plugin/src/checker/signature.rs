//! A type can require a borrow even when a particular program would
//! always choose one argument. A signature does not identify a pointer.
use super::*;
use rustc_hir::def::DefKind;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Tie {
    pub lifetime: Option<String>,
    /// One-based parameter positions, just like argument locals in MIR.
    pub inputs: Vec<usize>,
}

pub(super) fn read(tcx: TyCtxt<'_>, def: DefId) -> Vec<Tie> {
    if !matches!(tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn) { return Vec::new(); }
    let sig = tcx.liberate_late_bound_regions(def, tcx.fn_sig(def).instantiate_identity().skip_norm_wip());
    let mut regions = Vec::new();
    tcx.for_each_free_region(&sig.output(), |r| {
        if !r.is_static() && !regions.contains(&r) { regions.push(r); }
    });
    regions.into_iter().filter_map(|r| {
        let inputs: Vec<_> = sig.inputs().iter().enumerate().filter_map(|(n,ty)|
            tcx.any_free_region_meets(ty, |x| x == r).then_some(n+1)).collect();
        let lifetime = r.get_name(tcx).map(|s| s.to_string());
        (!inputs.is_empty()).then_some(Tie { lifetime, inputs })
    }).collect()
}
