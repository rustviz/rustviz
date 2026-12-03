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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum TransferKind { Move, Copy, Borrow(LoanKind), Capture, Release, Unknown }
impl TransferKind {
    pub(crate) fn from_fact(kind: &str) -> Self {
        match kind { "move" => Self::Move, "copy" => Self::Copy,
            "shared" | "mut" | "unique" | "reserved" => Self::Borrow(LoanKind::from_fact(kind)),
            "capture" => Self::Capture, "release" => Self::Release, _ => Self::Unknown }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ValueType {
    pub copy: bool,
    pub needs_drop: bool,
    pub reference: Option<LoanKind>,
}
impl ValueType {
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Self {
        let ty = tcx.erase_and_anonymize_regions(ty);
        Self { copy: tcx.type_is_copy_modulo_regions(env, ty), needs_drop: ty.needs_drop(tcx, env),
            reference: ty.ref_mutability().map(|m| if m.is_mut() { LoanKind::Mutable } else { LoanKind::Shared }) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum BorrowTarget { BindingSlot, Referent, Projected, Value, Unknown }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Occupancy {
    Empty,
    Definite(BTreeSet<usize>),
    Alternatives(BTreeSet<usize>),
    RegionRestrictionOnly(BTreeSet<usize>),
    #[default]
    Unknown,
}

impl BorrowTarget {
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, place: rustc_middle::mir::Place<'tcx>) -> Self {
        use rustc_middle::mir::ProjectionElem;
        if place.projection.is_empty() {
            return if place.ty(body, tcx).ty.is_ref() { Self::BindingSlot } else { Self::Value };
        }
        if place.iter_projections().any(|(base, step)| step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_ref()) {
            if place.projection.last() == Some(&ProjectionElem::Deref) { Self::Referent } else { Self::Projected }
        } else { Self::Projected }
    }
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
