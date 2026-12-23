//! The types a value is made of, asked in one place.
//!
//! Two things look true of Rust types and aren't. A field's declared type
//! need not be the type it has: `offsets: <Global<[u32; 2]> as Bind>::Data`
//! is `[u32; 2]`. And a value's type need not have finitely many, or few,
//! parts: `struct Foo<T: Same>(T::Assoc)` with `Assoc = Foo<()>` contains
//! itself, `Nest<(T, T)>` inside `Nest<T>` names ever larger types, and
//! `S32<S32<..>>` has 32^n fields. So ask `field_ty` for a field's type
//! (`FieldDef::ty` is on clippy's list of disallowed methods), and `find`
//! for something among the parts, which looks at each type once.

use rustc_middle::mir::{Body, Place, PlaceElem, ProjectionElem};
use rustc_middle::ty::{FieldDef, GenericArgsRef, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable, TypeVisitableExt, TypingEnv, Unnormalized};
use std::collections::HashSet;

/// Where a type is looked at: what the bounds there say of `T::Item`.
pub(crate) trait Within<'tcx> {
    fn env(self, tcx: TyCtxt<'tcx>) -> TypingEnv<'tcx>;
}
impl<'tcx> Within<'tcx> for &Body<'tcx> {
    fn env(self, tcx: TyCtxt<'tcx>) -> TypingEnv<'tcx> { TypingEnv::non_body_analysis(tcx, self.source.def_id()) }
}
impl<'tcx> Within<'tcx> for TypingEnv<'tcx> {
    fn env(self, _: TyCtxt<'tcx>) -> TypingEnv<'tcx> { self }
}

/// The type of `field` in a value of its struct or enum with arguments
/// `args`, with every associated type that can be resolved resolved. A place
/// built with the declared name instead panics in `Place::ty` at the next
/// step (`d.offsets[0]`).
#[expect(clippy::disallowed_methods, reason = "the one place that resolves what it returns")]
pub(crate) fn field_ty<'tcx>(tcx: TyCtxt<'tcx>, within: impl Within<'tcx>, field: &FieldDef, args: GenericArgsRef<'tcx>) -> Ty<'tcx> {
    let declared = field.ty(tcx, args);
    if !declared.has_aliases() { return declared; }
    declared.fold_with(&mut Resolve { tcx, env: within.env(tcx) })
}

/// Puts the type an associated type stands for in its place, and leaves the
/// rest of the type alone. (rustc's normalization drops the lifetimes of the
/// whole type: `Option<&'a mut <I as SliceIndex<[T]>>::Output>` would no
/// longer say that the reference points into the argument.)
struct Resolve<'tcx> { tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx> }
impl<'tcx> TypeFolder<TyCtxt<'tcx>> for Resolve<'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> { self.tcx }
    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        if !ty.has_aliases() { return ty; }
        if matches!(ty.kind(), TyKind::Alias(..)) && !ty.has_escaping_bound_vars() {
            let named = self.tcx.erase_and_anonymize_regions(ty);
            if let Ok(stands_for) = self.tcx.try_normalize_erasing_regions(self.env, Unnormalized::new(named)) {
                if stands_for != named { return stands_for; }
            }
        }
        ty.super_fold_with(self)
    }
}

/// A part of one place, asked of another one that holds the same value.
pub(crate) trait SamePart<'tcx> {
    /// `self` with the steps that led from the other place to its part.
    fn same_part(self, steps: &[PlaceElem<'tcx>], body: &Body<'tcx>, tcx: TyCtxt<'tcx>) -> Place<'tcx>;
}
impl<'tcx> SamePart<'tcx> for Place<'tcx> {
    /// The two places can differ in type: after `let b: Box<_> = x` with
    /// `x: impl Sized` the value in `b` has a `*b`, and `*x` is none that rustc
    /// can type. MIR has a step for it, which looks at `x` as the type behind
    /// the `impl`; it goes in where it is missing.
    fn same_part(self, steps: &[PlaceElem<'tcx>], body: &Body<'tcx>, tcx: TyCtxt<'tcx>) -> Place<'tcx> {
        if steps.is_empty() { return self; }
        let mut ty = self.projection.iter().try_fold(body.local_decls[self.local].ty, |ty, step| type_after(ty, step));
        let mut all = Vec::with_capacity(steps.len() + 1);
        for &step in steps {
            if !matches!(step, ProjectionElem::OpaqueCast(_)) {
                if let Some(behind) = ty.and_then(|ty| behind_opaque(tcx, ty)) {
                    all.push(ProjectionElem::OpaqueCast(behind));
                    ty = Some(behind);
                }
            }
            ty = ty.and_then(|ty| type_after(ty, step));
            all.push(step);
        }
        self.project_deeper(&all, tcx)
    }
}

/// The type one step into a place of type `ty`, or `None` where there is no
/// such step (rustc's `projection_ty` stops the compiler there).
fn type_after<'tcx>(ty: Ty<'tcx>, step: PlaceElem<'tcx>) -> Option<Ty<'tcx>> {
    match step {
        ProjectionElem::Deref => ty.builtin_deref(true),
        ProjectionElem::Field(_, ty) | ProjectionElem::OpaqueCast(ty) | ProjectionElem::UnwrapUnsafeBinder(ty) => Some(ty),
        ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } => ty.builtin_index(),
        // (Its length can change; what it is made of doesn't.)
        ProjectionElem::Subslice { .. } | ProjectionElem::Downcast(..) => Some(ty),
    }
}

/// The type an `impl Trait` of this crate stands for.
fn behind_opaque<'tcx>(tcx: TyCtxt<'tcx>, mut ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
    let mut found = None;
    // (One can stand for another; rustc allows no circle.)
    for _ in 0..32 {
        let TyKind::Alias(alias) = ty.kind() else { break };
        let rustc_middle::ty::AliasTyKind::Opaque { def_id } = alias.kind else { break };
        if !def_id.is_local() { break; }
        ty = tcx.erase_and_anonymize_regions(tcx.type_of(def_id).instantiate(tcx, alias.args).skip_norm_wip());
        found = Some(ty);
    }
    found
}

/// Whether a value of type `ty` can't change behind a shared reference to it.
/// Without the `freeze` lang item (a `#![no_core]` program) rustc can't say,
/// and stops: then it may change.
#[expect(clippy::disallowed_methods, reason = "asked only where rustc can answer")]
pub(crate) fn is_freeze<'tcx>(tcx: TyCtxt<'tcx>, within: impl Within<'tcx>, ty: Ty<'tcx>) -> bool {
    tcx.lang_items().freeze_trait().is_some() && ty.is_freeze(tcx, within.env(tcx))
}

/// How many parts a value may have, counted through nested structs and
/// tuples, for each to be drawn on its own.
const MAX_PARTS: usize = 512;

/// Whether a value of type `ty` is drawn with its parts. One with too many
/// is drawn as one value, and nobody lists its parts: not the facts, not the
/// columns.
pub(crate) fn drawn_in_parts<'tcx>(tcx: TyCtxt<'tcx>, within: impl Within<'tcx>, ty: Ty<'tcx>) -> bool {
    let env = within.env(tcx);
    let (mut count, mut work) = (0, vec![ty]);
    while let Some(ty) = work.pop() {
        match *ty.kind() {
            TyKind::Tuple(fields) => work.extend(fields.iter()),
            TyKind::Adt(def, args) if def.is_struct() && !ty.is_box() && !crate::expr_visitor_utils::ty_is_special_owner(&ty) =>
                work.extend(def.all_fields().map(|f| field_ty(tcx, env, f, args))),
            _ => {}
        }
        count += 1;
        if count + work.len() > MAX_PARTS { return false; }
    }
    true
}

/// The most distinct types `find` looks at.
const MAX_TYPES: usize = 4096;

/// Whether `ty`, or a type among its parts, is one `is` answers `Some(true)`
/// for. `is` gets each type once and pushes the parts to look into; with
/// `Some(false)` nothing below that type is looked at. `true` as well where
/// there are too many types to look at all of them: callers must read it as
/// "it may".
pub(crate) fn find<'tcx>(ty: Ty<'tcx>, mut is: impl FnMut(Ty<'tcx>, &mut Vec<Ty<'tcx>>) -> Option<bool>) -> bool {
    let (mut seen, mut work) = (HashSet::from([ty]), vec![ty]);
    let mut parts = Vec::new();
    while let Some(ty) = work.pop() {
        match is(ty, &mut parts) {
            Some(true) => return true,
            Some(false) => parts.clear(),
            None => work.extend(parts.drain(..).filter(|t| seen.insert(*t))),
        }
        if seen.len() > MAX_TYPES { return true; }
    }
    false
}
