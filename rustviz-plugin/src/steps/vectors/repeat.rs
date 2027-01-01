//! Ask rustc for the monomorphic method that alloc's generic
//! from_elem will call. No spelling of an element type is involved.
use crate::steps::history::Initialization;
use rustc_hir::def_id::DefId;
use rustc_middle::{
    mir::{Operand, TerminatorKind},
    ty::{self, Ty, TyCtxt},
};
use rustc_span::Symbol;

pub(in crate::steps) fn selected<'tcx>(tcx: TyCtxt<'tcx>, item: Ty<'tcx>) -> Option<DefId> {
    let wrapper = tcx.get_diagnostic_item(Symbol::intern("vec_from_elem"))?;
    if wrapper.is_local() || !tcx.is_mir_available(wrapper) {
        return None;
    }
    let mut target = None;
    for block in tcx.optimized_mir(wrapper).basic_blocks.iter() {
        let TerminatorKind::Call { func, .. } = &block.terminator().kind else {
            continue;
        };
        let Operand::Constant(c) = func else {
            return None;
        };
        let ty::FnDef(method, args) = *c.const_.ty().kind() else {
            return None;
        };
        let trait_id = tcx.trait_of_assoc(method)?;
        if method.krate != wrapper.krate
            || tcx.item_name(trait_id).as_str() != "SpecFromElem"
            || tcx.item_name(method) != tcx.item_name(wrapper)
            || args.len() != 2
            || !matches!(args[0].as_type()?.kind(), ty::Param(p) if p.index == 0)
            || target.is_some()
        {
            return None;
        }
        let allocator = args[1].as_type()?;
        let element = tcx.erase_and_anonymize_regions(item);
        let actual = tcx.mk_args(&[element.into(), allocator.into()]);
        let instance =
            ty::Instance::try_resolve(tcx, ty::TypingEnv::fully_monomorphized(), method, actual)
                .ok()??;
        let resolved = instance.def_id();
        if resolved.krate != wrapper.krate
            || resolved == method
            || tcx.trait_item_of(resolved) != Some(method)
        {
            return None;
        }
        target = Some(resolved);
    }
    target
}

pub(in crate::steps) fn initialization<'tcx>(
    tcx: TyCtxt<'tcx>,
    item: Ty<'tcx>,
) -> Option<Initialization> {
    let implementation = tcx.parent(selected(tcx, item)?);
    let pattern = tcx
        .type_of(implementation)
        .instantiate_identity()
        .skip_norm_wip();
    if !matches!(pattern.kind(), ty::Param(_)) {
        return (pattern == item
            && (item == tcx.types.i8 || item == tcx.types.u8 || item.is_unit()))
        .then_some(Initialization::Fill);
    }
    let mut clones = false;
    let mut tests_zero = false;
    for &(clause, _) in tcx.predicates_of(implementation).predicates {
        let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
            return None;
        };
        let id = predicate.trait_ref.def_id;
        if Some(id) == tcx.lang_items().clone_trait() {
            clones = true;
        } else if id.krate == implementation.krate && tcx.item_name(id).as_str() == "IsZero" {
            tests_zero = true;
        } else if Some(id) != tcx.lang_items().sized_trait() {
            return None;
        }
    }
    clones.then_some(if tests_zero {
        Initialization::TestZero
    } else {
        Initialization::Clone
    })
}
