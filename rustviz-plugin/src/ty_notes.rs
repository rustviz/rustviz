//! What dropping a value of a given type does, in a student's words: the
//! reference-count note of an `Rc` / `Arc` / `Weak` (#373) or what else
//! the drop drops (#542). Pure functions of the type, so the walk's RAPs
//! and the fact layer (per `(body, local)`, `BodyModel::drop_notes`)
//! share them. `env` is the environment of the body the type occurs in: the
//! bounds of its generics, without which rustc can't answer `needs_drop`
//! for a `T::Item` or a `[T; N]`.

use rustc_middle::ty::{Ty, TyCtxt, TypingEnv};
use crate::expr_visitor_utils::needs_drop_in;
use crate::svg_generator::data::{RcDrop, RcKind};

/// The parenthetical a drop of a value of type `ty` appends (the same as
/// `ResourceAccessPoint::drop_note` for a RAP marked from `ty`): the
/// reference-count note, else what its elements are, else empty.
pub fn drop_note<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> crate::svg_generator::hover_messages::DropNote {
  use crate::svg_generator::hover_messages::DropNote;
  let rc = rc_fields_kind(tcx, env, ty).map(RcDrop::Fields)
    .or_else(|| rc_inside_kind(tcx, env, ty))
    .or_else(|| rc_kind(tcx, ty).map(RcDrop::Own));
  if rc.is_some() { return DropNote::after(crate::svg_generator::hover_messages::rc_drop_note(rc)); }
  if ty.ty_adt_def().is_some_and(|d| d.is_manually_drop()) { return DropNote::default(); }
  holds_phrase(tcx, env, ty)
    .map(|h| DropNote::holds(format!(" (including {})", crate::svg_generator::hover_messages::escape_tooltip_name(&h))))
    .unwrap_or_default()
}

/// `Some(kind)` iff `ty` is `Rc<T>`, `Arc<T>` or one of their
/// `Weak<T>`s, identified by std diagnostic item (not by name).
pub fn rc_kind<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<RcKind> {
  let did = ty.ty_adt_def()?.did();
  if tcx.is_diagnostic_item(rustc_span::sym::Rc, did) { Some(RcKind::Rc) }
  else if tcx.is_diagnostic_item(rustc_span::sym::Arc, did) { Some(RcKind::Arc) }
  else if tcx.is_diagnostic_item(rustc_span::sym::RcWeak, did) { Some(RcKind::RcWeak) }
  else if tcx.is_diagnostic_item(rustc_span::sym::ArcWeak, did) { Some(RcKind::ArcWeak) }
  else { None }
}

/// `Some(k)` iff `ty` is a struct without a `Drop` impl whose fields
/// that need drop are all `Rc`/`Arc`/`Weak`s of one kind `k` (at least
/// one), so dropping it only lowers counts (#373).
pub fn rc_fields_kind<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Option<RcKind> {
  let adt = ty.ty_adt_def().filter(|d| d.is_struct())?;
  if adt.has_dtor(tcx) || adt.is_manually_drop() { return None; }
  let rustc_middle::ty::TyKind::Adt(_, args) = ty.kind() else { return None };
  let mut kind = None;
  for field in adt.all_fields() {
    let fty = crate::facts::type_parts::field_ty(tcx, env, field, args);
    if !needs_drop_in(tcx, fty, env) { continue; }
    let k = rc_kind(tcx, fty)?;
    if kind.is_some_and(|o| o != k) { return None; }
    kind = Some(k);
  }
  kind
}

/// `Some(Inside { .. })` iff `ty` is not itself an `Rc`/`Arc`/`Weak` but
/// every part of it that needs drop is one, of a single kind, reached
/// only through std containers whose drop just drops their elements:
/// `Option`, `Box`, `Cell`, `RefCell`, tuples, arrays (no allocation of
/// their own, apart from `Box`) and `Vec`, `VecDeque`, `HashMap`,
/// `BTreeMap` (which also free a buffer). Any other type that needs
/// drop (a `String`, a user type, which may have its own `Drop`, a
/// trait object, ...) makes the answer `None` (#373).
pub fn rc_inside_kind<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Option<RcDrop> {
  use rustc_span::sym;
  use rustc_middle::ty::TyKind;
  struct Acc { kind: Option<RcKind>, count: usize, buffer: bool }
  fn go<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>, acc: &mut Acc, depth: usize) -> bool {
    if !needs_drop_in(tcx, ty, env) { return true; }
    if depth > 8 { return false; }
    if let Some(k) = rc_kind(tcx, ty) {
      if acc.kind.is_some_and(|o| o != k) { return false; }
      acc.kind = Some(k);
      acc.count += 1;
      return true;
    }
    match ty.kind() {
      TyKind::Tuple(ts) => ts.iter().all(|t| go(tcx, env, t, acc, depth + 1)),
      TyKind::Array(t, _) => { acc.count += 1; go(tcx, env, *t, acc, depth + 1) }
      TyKind::Adt(def, args) => {
        let did = def.did();
        let item = |s| tcx.is_diagnostic_item(s, did);
        let buffer = item(sym::Vec) || (!did.is_local() && tcx.crate_name(did.krate) == sym::alloc && tcx.item_name(did).as_str() == "VecDeque") || item(sym::HashMap) || item(sym::BTreeMap);
        if !(ty.is_box() || buffer || item(sym::Option) || item(sym::Cell) || item(sym::RefCell)) {
          return false;
        }
        if buffer { acc.buffer = true; }
        // Allocator / hasher arguments that need drop make it `Other`.
        args.types().all(|t| go(tcx, env, t, acc, depth + 1))
      }
      _ => false,
    }
  }
  if rc_kind(tcx, ty).is_some() { return None; }
  let mut acc = Acc { kind: None, count: 0, buffer: false };
  if !go(tcx, env, ty, &mut acc, 0) { return None; }
  Some(RcDrop::Inside { kind: acc.kind?, many: acc.count > 1 || acc.buffer, buffer: acc.buffer })
}

/// `ty` as a student would write it: short std names (`Vec<String>`,
/// not `alloc::vec::Vec<alloc::string::String>`) (#542).
pub fn short_ty_name<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> String {
  use rustc_middle::ty::TyKind;
  match ty.kind() {
    TyKind::Adt(def, args) => {
      let name = tcx.item_name(def.did()).to_string();
      let targs: Vec<String> = args.types().map(|t| short_ty_name(tcx, t)).collect();
      // Allocator / hasher parameters are not written by the user.
      let shown: Vec<String> = match name.as_str() {
        "Vec" | "VecDeque" | "Box" | "Rc" | "Arc" | "BinaryHeap" | "LinkedList" => targs.into_iter().take(1).collect(),
        "HashMap" | "BTreeMap" => targs.into_iter().take(2).collect(),
        "HashSet" | "BTreeSet" => targs.into_iter().take(1).collect(),
        _ => targs,
      };
      if shown.is_empty() { name } else { format!("{}<{}>", name, shown.join(", ")) }
    }
    TyKind::Tuple(ts) => {
      let v: Vec<String> = ts.iter().map(|t| short_ty_name(tcx, t)).collect();
      if v.len() == 1 { format!("({},)", v[0]) } else { format!("({})", v.join(", ")) }
    }
    TyKind::Array(t, _) => format!("[{}; _]", short_ty_name(tcx, *t)),
    TyKind::Slice(t) => format!("[{}]", short_ty_name(tcx, *t)),
    TyKind::Ref(_, t, m) => format!("&{}{}", if m.is_mut() { "mut " } else { "" }, short_ty_name(tcx, *t)),
    TyKind::Dynamic(preds, ..) => match preds.principal_def_id() {
      Some(did) => format!("dyn {}", tcx.item_name(did)),
      None => String::from("dyn Trait"),
    },
    // rustc prints `{closure@src/main.rs:5:13: 5:20}`: no name a
    // student wrote or can read.
    TyKind::Closure(..) => String::from("closure"),
    _ => crate::expr_visitor_utils::without_closure_paths(tcx, ty, rustc_middle::ty::print::with_no_trimmed_paths!(ty.to_string())),
  }
}

/// For `ty` a std collection, `Option` or `Box` whose elements need
/// drop: what dropping it also drops, as `every String it holds` /
/// `the String it holds, if any` / `every key and value it holds`
/// (#542). `None` for anything else, including a collection of
/// elements that need no drop (`Vec<i32>`). The count isn't known
/// statically, so none is given.
pub fn holds_phrase<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Option<String> {
  use rustc_span::sym;
  use rustc_middle::ty::TyKind;
  let needs = |t: Ty<'tcx>| needs_drop_in(tcx, t, env);
  if !needs(ty) { return None; }
  let TyKind::Adt(def, args) = ty.kind() else {
    return match ty.kind() {
      TyKind::Array(t, _) if needs(*t) => Some(format!("every {} it holds", short_ty_name(tcx, *t))),
      _ => None,
    };
  };
  let did = def.did();
  let std_item = |n: &str| !did.is_local()
    && matches!(tcx.crate_name(did.krate).as_str(), "alloc" | "std")
    && tcx.item_name(did).as_str() == n;
  if ty.is_box() {
    let inner = args.type_at(0);
    if !needs(inner) { return None; }
    return match inner.kind() {
      TyKind::Slice(t) => Some(format!("every {} it holds", short_ty_name(tcx, *t))),
      TyKind::Dynamic(..) => Some(format!("the {} value it holds", short_ty_name(tcx, inner))),
      _ => Some(format!("the {} it holds", short_ty_name(tcx, inner))),
    };
  }
  if tcx.is_diagnostic_item(sym::Option, did) {
    let inner = args.type_at(0);
    return Some(format!("the {} it holds, if any", short_ty_name(tcx, inner)));
  }
  if ["Vec", "VecDeque", "LinkedList", "BinaryHeap", "HashSet", "BTreeSet"].iter().any(|n| std_item(n)) {
    let t = args.type_at(0);
    return needs(t).then(|| format!("every {} it holds", short_ty_name(tcx, t)));
  }
  if ["HashMap", "BTreeMap"].iter().any(|n| std_item(n)) {
    let (k, v) = (args.type_at(0), args.type_at(1));
    return match (needs(k), needs(v)) {
      (true, true) => Some(String::from("every key and value it holds")),
      (true, false) => Some(String::from("every key it holds")),
      (false, true) => Some(String::from("every value it holds")),
      _ => None,
    };
  }
  if def.is_enum() { return enum_holds_phrase(tcx, env, ty); }
  None
}

/// `holds_phrase` for an enum with no field columns of its own
/// (`Result<T, E>`, `Cow`, a local enum): the distinct types of the
/// variants' fields that need drop. Which variant a value is isn't
/// known statically, so say `, if any` when some variant holds none,
/// and `, whichever variant it is` when every variant holds exactly
/// one value of the same type. (#684)
fn enum_holds_phrase<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>) -> Option<String> {
  let rustc_middle::ty::TyKind::Adt(def, args) = ty.kind() else { return None };
  let mut names: Vec<String> = Vec::new();
  let mut some_variant_empty = false;
  let mut some_variant_many = false;
  for v in def.variants() {
    let held: Vec<String> = v.fields.iter()
      .map(|f| crate::facts::type_parts::field_ty(tcx, env, f, args))
      .filter(|t| needs_drop_in(tcx, *t, env))
      .map(|t| if t.is_box() { "boxed value".to_owned() } else { short_ty_name(tcx, t) })
      .collect();
    if held.is_empty() { some_variant_empty = true; }
    if held.len() > 1 { some_variant_many = true; }
    for n in held { if !names.contains(&n) { names.push(n); } }
  }
  if names.is_empty() { return None; }
  let list = match names.len() {
    1 => names[0].clone(),
    2 => format!("{} or {}", names[0], names[1]),
    _ => format!("{}, or {}", names[..names.len() - 1].join(", "), names[names.len() - 1]),
  };
  let det = if some_variant_many { "every" } else { "the" };
  let tail = if some_variant_empty { ", if any" }
    else if names.len() == 1 && !some_variant_many { ", whichever variant it is" }
    else { "" };
  Some(format!("{det} {list} it holds{tail}"))
}

/// Whether a value of type `ty` has interior mutability (`UnsafeCell` inline
/// or reachable through non-`Freeze` fields).
pub fn ty_has_interior_mut<'tcx>(
  tcx: TyCtxt<'tcx>,
  env: rustc_middle::ty::TypingEnv<'tcx>,
  ty: Ty<'tcx>,
) -> crate::svg_generator::data::InteriorMut {
  use std::collections::HashSet;
  use rustc_middle::ty::TyKind;
  use crate::svg_generator::data::InteriorMut;
  fn any(parts: impl Iterator<Item = InteriorMut>) -> InteriorMut {
    let mut out = InteriorMut::No;
    for p in parts {
      match p {
        InteriorMut::Yes => return InteriorMut::Yes,
        InteriorMut::Unknown => out = InteriorMut::Unknown,
        InteriorMut::No => {}
      }
    }
    out
  }
  fn go<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: rustc_middle::ty::TypingEnv<'tcx>,
    ty: Ty<'tcx>,
    depth: usize,
    seen: &mut HashSet<Ty<'tcx>>,
  ) -> InteriorMut {
    if depth > 8 || !seen.insert(ty) { return InteriorMut::No; }
    match ty.kind() {
      TyKind::Adt(def, args) => {
        if def.is_unsafe_cell() { return InteriorMut::Yes; }
        let mut parts: Vec<Ty<'tcx>> = args.types().collect();
        if def.did().is_local() || !crate::facts::type_parts::is_freeze(tcx, env, tcx.erase_and_anonymize_regions(ty)) {
          parts.extend(def.all_fields().map(|f| crate::facts::type_parts::field_ty(tcx, env, f, args)));
        }
        any(parts.into_iter().map(|t| go(tcx, env, t, depth + 1, seen)))
      }
      TyKind::Ref(_, t, _) | TyKind::Array(t, _) | TyKind::Slice(t) => go(tcx, env, *t, depth + 1, seen),
      TyKind::Tuple(ts) => any(ts.iter().map(|t| go(tcx, env, t, depth + 1, seen))),
      TyKind::Closure(_, args) => go(tcx, env, args.as_closure().tupled_upvars_ty(), depth + 1, seen),
      TyKind::Dynamic(..) | TyKind::Param(_) | TyKind::Alias(..) | TyKind::Foreign(_)
      | TyKind::Placeholder(_) | TyKind::Bound(..) | TyKind::Infer(_) | TyKind::Error(_)
      | TyKind::Coroutine(..) | TyKind::CoroutineClosure(..) | TyKind::CoroutineWitness(..) => InteriorMut::Unknown,
      _ => InteriorMut::No,
    }
  }
  let ty = tcx.erase_and_anonymize_regions(ty);
  go(tcx, env, ty, 0, &mut HashSet::new())
}

