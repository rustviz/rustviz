//! Typed teaching facts. Lifetime restrictions are never evidence of contents.
use serde::Serialize;
use std::collections::BTreeSet;
use rustc_middle::ty::{Ty, TyCtxt, TypingEnv};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum LoanKind { Shared, Mutable, Unique, Reserved, Unknown }
impl LoanKind {
    pub(crate) fn from_fact(kind: &str) -> Self {
        match kind { "shared" => Self::Shared, "mut" => Self::Mutable,
            "unique" => Self::Unique, "reserved" => Self::Reserved, _ => Self::Unknown }
    }
    pub(crate) fn exclusive(self) -> bool { matches!(self, Self::Mutable | Self::Unique) }
}

impl From<super::schema::FactBorrowKind> for LoanKind {
    fn from(kind: super::schema::FactBorrowKind) -> Self {
        match kind {
            super::schema::FactBorrowKind::Shared => Self::Shared,
            super::schema::FactBorrowKind::Mut => Self::Mutable,
            super::schema::FactBorrowKind::Unique => Self::Unique,
        }
    }
}

impl From<super::schema::LentKind> for LoanKind {
    fn from(kind: super::schema::LentKind) -> Self {
        match kind {
            super::schema::LentKind::Shared => Self::Shared,
            super::schema::LentKind::Mut => Self::Mutable,
            super::schema::LentKind::Unique => Self::Unique,
            super::schema::LentKind::Reserved => Self::Reserved,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ValueType {
    pub copy: bool,
    pub needs_drop: bool,
    /// The noun: the type provably owns a resource. `needs_drop` is
    /// conservative (an unconstrained `T` may be `i32`), so it alone
    /// doesn't prove one.
    pub resource: bool,
    pub reference: Option<LoanKind>,
    /// For a reference, whether its referent provably owns a resource.
    pub referent_resource: Option<bool>,
}
impl ValueType {
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Self {
        let ty = tcx.erase_and_anonymize_regions(ty);
        Self { copy: tcx.type_is_copy_modulo_regions(env, ty), needs_drop: ty.needs_drop(tcx, env),
            resource: owns_resource(tcx, env, ty),
            reference: ty.ref_mutability().map(|m| if m.is_mut() { LoanKind::Mutable } else { LoanKind::Shared }),
            referent_resource: match ty.kind() {
                rustc_middle::ty::TyKind::Ref(_, referent, _) => Some(owns_resource(tcx, env, *referent)),
                _ => None,
            } }
    }
}

/// Drop glue is a possible action. A resource noun requires a payload
/// in every variant, or a destructor on the container itself.
fn owns_resource<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> bool {
    super::value_flow::always_needs_drop(tcx, ty, env)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Occupancy {
    Empty,
    Definite(BTreeSet<usize>),
    Alternatives(BTreeSet<usize>),
    RegionRestrictionOnly(BTreeSet<usize>),
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum CallKind { Function, Constructor, Unknown }
impl CallKind {
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, operand: &rustc_middle::mir::Operand<'tcx>) -> Self {
        match operand.const_fn_def().map(|(def, _)| tcx.def_kind(def)) {
            Some(rustc_hir::def::DefKind::Ctor(..)) => Self::Constructor,
            Some(_) => Self::Function,
            None => Self::Unknown,
        }
    }
}

