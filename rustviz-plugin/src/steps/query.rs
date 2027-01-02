//! Only the compiler queries here may forget lifetimes. Every reader
//! supplies its own type and environment. Keep regions on the types
//! used by the readers for identity, borrowing and lifetime checks.
//!
//! MIR region variables are local to a body. Including one, even
//! inside a tuple or type argument, in an incremental key is invalid.
use rustc_middle::ty::{Ty, TyCtxt, TypingEnv};

pub(super) struct Properties<'tcx> {
    tcx: TyCtxt<'tcx>,
    env: TypingEnv<'tcx>,
    ty: Ty<'tcx>,
}

pub(super) fn properties<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: TypingEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Properties<'tcx> {
    Properties {
        tcx,
        env,
        ty: tcx.erase_and_anonymize_regions(ty),
    }
}

impl Properties<'_> {
    pub fn needs_drop(&self) -> bool {
        self.ty.needs_drop(self.tcx, self.env)
    }

    /// A local destructor protects fields against extraction.
    /// The supported library containers are already opaque.
    pub fn local_destructor(&self) -> bool {
        self.ty
            .ty_adt_def()
            .is_some_and(|d| d.did().is_local() && d.destructor(self.tcx).is_some())
    }

    pub fn is_copy(&self) -> bool {
        self.tcx.type_is_copy_modulo_regions(self.env, self.ty)
    }

    pub fn is_sized(&self) -> bool {
        self.ty.is_sized(self.tcx, self.env)
    }
}
