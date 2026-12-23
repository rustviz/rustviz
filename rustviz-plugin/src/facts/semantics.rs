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

// An immutable reference returned by name is Copy. Borrowck can
// express the lifetime adjustment as _0 = &(*_n). Preserve the
// actual borrow events but distinguish the source transfer from
// taking a new reference to a field, index or mutable referent.
pub(crate) fn named_shared_returns<'tcx>(tcx:rustc_middle::ty::TyCtxt<'tcx>,body:&rustc_middle::mir::Body<'tcx>)
    ->std::collections::BTreeSet<rustc_middle::mir::Location>{
    use rustc_middle::{mir::*,ty};
    let mut set=std::collections::BTreeSet::new();
    if !matches!(body.return_ty().kind(),ty::Ref(_,_,m) if !m.is_mut()){return set}
    for (block,data) in body.basic_blocks.iter_enumerated(){
        for (statement_index,s) in data.statements.iter().enumerate(){
            let StatementKind::Assign(pair)=&s.kind else{continue};
            let (dst,Rvalue::Ref(_,BorrowKind::Shared,src))=&**pair else{continue};
            if dst.as_local()!=Some(RETURN_PLACE) || src.projection[..]!=[ProjectionElem::Deref] ||
                s.source_info.span.from_expansion() || s.source_info.span.is_dummy(){continue}
            let ty=body.local_decls[src.local].ty;
            if !matches!(ty.kind(),ty::Ref(_,_,m) if !m.is_mut()) ||
                tcx.erase_and_anonymize_regions(ty)!=tcx.erase_and_anonymize_regions(body.return_ty()){continue}
            if let Ok(name)=tcx.sess.source_map().span_to_snippet(s.source_info.span){
                if body.var_debug_info.iter().any(|d|matches!(d.value,VarDebugInfoContents::Place(q)
                    if q.as_local()==Some(src.local)) && d.name.as_str()==name.strip_prefix("r#").unwrap_or(&name)){
                    set.insert(Location{block,statement_index});
                }
            }
        }
    }
    set
}
