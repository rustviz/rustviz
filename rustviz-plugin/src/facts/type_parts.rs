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

use rustc_middle::mir::Body;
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
