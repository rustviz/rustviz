//! The type-level distinction between a value and a resource in tooltips.
use rustc_middle::ty::{EarlyBinder, Ty, TyCtxt, TyKind, TypingEnv, Unnormalized};
use rustc_middle::ty::util::needs_drop_components;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DropGlue {
    None,
    Conditional,
    Known,
}

impl DropGlue {
    pub(crate) fn noun(self) -> Option<&'static str> {
        match self {
            Self::None => Some("value"),
            Self::Known => Some("resource"),
            Self::Conditional => None,
        }
    }
}

pub(crate) fn drop_glue<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, env: TypingEnv<'tcx>) -> DropGlue {
    let ty = tcx.erase_and_anonymize_regions(ty);
    if type_needs_drop(tcx, ty, env) {
        DropGlue::Known
    } else if ty.needs_drop(tcx, env) {
        DropGlue::Conditional
    } else {
        DropGlue::None
    }
}

/// These std types have had target-specific drop explanations. Identify
/// them for the scope tooltip. The compiler determines whether they drop.
pub(crate) fn explain_sync_storage(tcx: TyCtxt<'_>, ty: Ty<'_>) -> bool {
    ty.ty_adt_def().is_some_and(|def| {
        let id = def.did();
        !id.is_local() && tcx.crate_name(id.krate).as_str() == "std"
            && matches!(tcx.item_name(id).as_str(), "Mutex" | "RwLock" | "Condvar" | "Barrier")
    })
}

/// rustc answers `needs_drop` conservatively for an unresolved type
/// parameter. For wording, require a drop component known in this body.
/// An enum can need drop even if some of its variants have nothing to drop.
pub(crate) fn type_needs_drop<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, env: TypingEnv<'tcx>) -> bool {
    let ty = tcx.erase_and_anonymize_regions(ty);
    if !ty.needs_drop(tcx, env) {
        return false;
    }
    let ty = tcx.try_normalize_erasing_regions(env, Unnormalized::new_wip(ty))
        .unwrap_or(ty);
    let Ok(components) = needs_drop_components(tcx, ty) else { return true };
    components.iter().any(|&ty| match *ty.kind() {
        TyKind::Adt(def, args) => tcx.adt_drop_tys(def.did()).map_or(true, |fields| {
            fields.iter().any(|field| type_needs_drop(tcx, EarlyBinder::bind(field)
                .instantiate(tcx, args).skip_norm_wip(), env))
        }),
        TyKind::Closure(_, args) => type_needs_drop(tcx, args.as_closure().tupled_upvars_ty(), env),
        TyKind::CoroutineClosure(_, args) =>
            type_needs_drop(tcx, args.as_coroutine_closure().tupled_upvars_ty(), env),
        TyKind::Coroutine(..) => true,
        // An array returned as a component still has an unresolved length.
        _ => false,
    })
}
