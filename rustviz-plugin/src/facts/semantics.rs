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

/// #2026: the reference local whose referent `place` is a part of: `*r`
/// followed by a field, variant or element projection (`(*r).f`, `(*r as
/// Cons).1`). `None` for the whole referent, a nested reference's referent
/// (`**r`) or a place not reached through a reference local.
pub(crate) fn part_behind_reference<'tcx>(body: &rustc_middle::mir::Body<'tcx>, place: rustc_middle::mir::Place<'tcx>) -> Option<rustc_middle::mir::Local> {
    use rustc_middle::mir::ProjectionElem;
    let [ProjectionElem::Deref, next, ..] = place.projection.as_slice() else { return None };
    (body.local_decls[place.local].ty.is_ref() && *next != ProjectionElem::Deref).then_some(place.local)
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

/// bkfix3: what a call can do to the contents of a value with interior
/// mutability that it takes by shared reference, from its resolved callee.
/// Standard-library code changes such contents only through the
/// interior-mutability types' own changing methods (`Cell::set`,
/// `RefCell::borrow_mut`, `Mutex::lock`, `AtomicUsize::fetch_add`, ...), so
/// any other standard callee (`Rc::clone`, `Vec::len`, `Cell::get`, `fmt`)
/// only reads them. A callee of the student's, one outside the standard
/// library, or one that doesn't resolve (a trait object, a generic
/// parameter's method) may change them.
pub(crate) fn interior_access<'tcx>(
    tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, def: rustc_hir::def_id::DefId, args: rustc_middle::ty::GenericArgsRef<'tcx>,
) -> crate::svg_generator::data::InteriorAccess {
    use crate::svg_generator::data::InteriorAccess;
    let Ok(Some(instance)) = rustc_middle::ty::Instance::try_resolve(tcx, env, def, tcx.erase_and_anonymize_regions(args)) else {
        return InteriorAccess::MayChange;
    };
    // (A shim, a closure called through `Fn`: whatever runs is not a
    // standard item's body.)
    if !matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_)) { return InteriorAccess::MayChange; }
    let id = instance.def_id();
    let standard = |did: rustc_hir::def_id::DefId| !did.is_local() && matches!(tcx.crate_name(did.krate).as_str(), "core" | "alloc" | "std");
    if !standard(id) { return InteriorAccess::MayChange; }
    let Some(adt) = tcx.impl_of_assoc(id).and_then(|i| tcx.type_of(i).skip_binder().ty_adt_def()) else {
        return InteriorAccess::ReadOnly;
    };
    let ty_name = tcx.item_name(adt.did());
    let ty_name = ty_name.as_str();
    let cell_type = standard(adt.did()) && (ty_name.starts_with("Atomic") || matches!(ty_name,
        "Cell" | "RefCell" | "UnsafeCell" | "SyncUnsafeCell" | "OnceCell" | "OnceLock" | "LazyCell" | "LazyLock"
        | "Mutex" | "RwLock" | "ReentrantLock" | "Condvar" | "Barrier" | "Once" | "Sender" | "SyncSender" | "Receiver" | "LocalKey"));
    if !cell_type { return InteriorAccess::ReadOnly; }
    let method = tcx.item_name(id);
    match (ty_name, method.as_str()) {
        ("RefCell", "borrow") => InteriorAccess::RefCellBorrow,
        ("RefCell", "borrow_mut") => InteriorAccess::RefCellBorrowMut,
        // (`UnsafeCell::get` hands out a `*mut T`.)
        ("UnsafeCell" | "SyncUnsafeCell", _) => InteriorAccess::MayChange,
        (_, "get" | "try_borrow" | "read" | "try_read" | "load" | "is_poisoned" | "clone" | "fmt"
            | "eq" | "ne" | "partial_cmp" | "cmp" | "lt" | "le" | "gt" | "ge") => InteriorAccess::ReadOnly,
        _ => InteriorAccess::MayChange,
    }
}

/// bkfix3 (c9_08): the enum variant whose payload a closure's parameter
/// receives from the function the closure is passed to, by that function's
/// generic signature alone. `Result::unwrap_or_else(self, op: F)` with
/// `F: FnOnce(E) -> T`: `E` is a type parameter that no other input
/// mentions and no bound constrains, so the function has no way to make an
/// `E`: the only `E` it can pass to `op` is the one in `self`, whose type
/// (`Result<T, E>`) holds an `E` in one place, the `Err` payload. `None`
/// unless every step holds (`self` taken by value, an enum, exactly one
/// field of type `E`).
pub(crate) fn closure_param_payload<'tcx>(
    tcx: TyCtxt<'tcx>, callee: rustc_hir::def_id::DefId, closure_arg: usize, param: usize,
) -> Option<String> {
    use rustc_middle::ty::TyKind;
    if closure_arg == 0 { return None; }
    let sig = tcx.fn_sig(callee).instantiate_identity().skip_norm_wip().skip_binder();
    let inputs = sig.inputs();
    let f = *inputs.get(closure_arg)?;
    if !matches!(f.kind(), TyKind::Param(_)) { return None; }
    let mut bounds = Vec::new();
    let mut next = Some(callee);
    while let Some(id) = next {
        let predicates = tcx.predicates_of(id);
        bounds.extend(predicates.predicates.iter().map(|(c, _)| *c));
        next = predicates.parent;
    }
    // The closure's argument types, from its `Fn*` bound.
    let fn_args = bounds.iter().filter_map(|c| c.as_trait_clause()).map(|t| t.skip_binder())
        .find(|t| t.self_ty() == f && tcx.fn_trait_kind_from_def_id(t.def_id()).is_some())
        .map(|t| t.trait_ref.args.type_at(1))?;
    let TyKind::Tuple(params) = fn_args.kind() else { return None };
    let p = *params.get(param)?;
    if !matches!(p.kind(), TyKind::Param(_)) { return None; }
    let mentions = |ty: Ty<'tcx>| ty.walk().any(|g| g.as_type() == Some(p));
    if inputs.iter().enumerate().any(|(i, t)| i != 0 && i != closure_arg && mentions(*t)) { return None; }
    // No bound names `p` except `Sized` and the closure's own argument list.
    let sized = tcx.lang_items().sized_trait();
    for c in &bounds {
        if let Some(t) = c.as_trait_clause() {
            let t = t.skip_binder();
            if t.self_ty() == p && Some(t.def_id()) == sized { continue; }
            if t.self_ty() == f && t.trait_ref.args.iter().skip(2).all(|a| !a.walk().any(|g| g.as_type() == Some(p))) { continue; }
            if t.trait_ref.args.iter().any(|a| a.walk().any(|g| g.as_type() == Some(p))) { return None; }
        } else if let Some(proj) = c.as_projection_clause() {
            let proj = proj.skip_binder();
            let args = proj.projection_term.args;
            let own = args.type_at(0) == f;
            if (!own && args.iter().any(|a| a.walk().any(|g| g.as_type() == Some(p))))
                || proj.term.as_type().is_some_and(mentions) { return None; }
        } else if c.as_type_outlives_clause().is_none() && c.as_region_outlives_clause().is_none() {
            // (Any other kind of bound might involve `p`: say nothing.)
            return None;
        }
    }
    let TyKind::Adt(adt, args) = inputs.first()?.kind() else { return None };
    if !adt.is_enum() { return None; }
    let holders: Vec<String> = adt.variants().iter()
        .flat_map(|v| v.fields.iter().filter(|fd| crate::facts::type_parts::field_ty(tcx, TypingEnv::non_body_analysis(tcx, callee), fd, args) == p).map(move |_| v.name.to_string()))
        .collect();
    match holders.as_slice() { [one] => Some(one.clone()), _ => None }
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
