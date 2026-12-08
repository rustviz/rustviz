//! Places as the student writes them (CR71): the one formatter that
//! turns a typed MIR place into the words a tooltip uses.
//!
//! - Dereferences the source doesn't write are left out: a run of
//!   reference or Box dereferences that a field access or an index
//!   expression follows (`n.next` for MIR's `(*(*n)).next`, `n: &mut
//!   Box<Node>`), never `*n.next` or `(**n).next` ([`auto_derefs`]).
//! - Other dereferences are written: `*r`, `**b`, and `(*p).f` through a
//!   raw pointer. After words, "the value pointed to by …".
//! - An enum variant's field has no place expression (`o.0` is E0609):
//!   "the Some payload of o", "field b of the Pair payload of e".
//! - Elements: `v[i]` where the source indexes with a variable
//!   ([`Style::Code`]), "an element of v" where the index isn't known
//!   ([`Style::Words`]); a pattern's elements by position, `v[0]` ("element
//!   0 of …" after words), "the last element of v" ([`from_end_element`]).
//! - Once the label is words ("field e of the Some payload of w"), a
//!   further field or element is words too: `.part` appended would read
//!   as `w`'s field.
//!
//! The identity labels the model keys places by (`places::name_projections`:
//! `(o as Some).0`, `v[_]`, `**next`) are not student words; S2 replaces
//! them with MIR locals.

use rustc_middle::mir::{Local, PlaceElem, PlaceTy, ProjectionElem};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};

/// What a place's projection starts from.
pub(crate) struct Root {
    /// A variable (`s`), a static, or words naming a value ("the value
    /// returned by f").
    pub text: String,
    /// `text` is words, not code: what follows it is worded too.
    pub prose: bool,
}

impl Root {
    pub(crate) fn code(text: String) -> Self {
        Root { text, prose: false }
    }

    pub(crate) fn words(text: String) -> Self {
        Root { text, prose: true }
    }
}

/// How elements are named.
pub(crate) enum Style<'a> {
    /// As the source indexes: `v[i]`, the index variable named by the
    /// callback (`None`: the place isn't named), `arr[1..3]` for a
    /// pattern's subslice. A variant left without a field names nothing.
    Code(&'a dyn Fn(Local) -> Option<String>),
    /// In words, for a place known only up to which element: "an element
    /// of v", "a slice of v". A variant left without a field is its enum.
    Words,
}

/// The place `root` followed by `projection` (from a value of type
/// `root_ty`) as the student writes it; `None` where a step has no
/// student form.
pub(crate) fn spell<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>) -> Option<String> {
    spell_then(tcx, root, root_ty, projection, style, None)
}

/// The place, then indexed with `index` as the source writes it (`v[i]`
/// for `Index::index(&*v, i)`, `v: &Vec<T>`): the indexing auto-derefs.
pub(crate) fn spell_indexed<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>, index: &str) -> Option<String> {
    spell_then(tcx, root, root_ty, projection, style, Some(index))
}

fn spell_then<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>, index: Option<&str>) -> Option<String> {
    let index_written = matches!(style, Style::Code(_));
    let mut implicit = auto_derefs(tcx, root_ty, projection, index_written);
    // (A trailing run of reference or Box dereferences an index follows.)
    if index.is_some() {
        let mut ty = PlaceTy::from_ty(root_ty);
        let pointer: Vec<bool> = projection.iter().map(|&elem| {
            let base = ty;
            ty = base.projection_ty(tcx, elem);
            elem == ProjectionElem::Deref && (base.ty.is_ref() || base.ty.is_box())
        }).collect();
        for i in (0..projection.len()).rev() {
            if !pointer[i] { break; }
            implicit[i] = true;
        }
    }
    let mut label = root.text;
    let mut prose = root.prose;
    // Dereferences written but not yet applied to `label`: `*` in front,
    // in parentheses when a field or an index follows (`(*p).f`).
    let mut derefs = 0usize;
    let mut variant = None;
    let mut ty = PlaceTy::from_ty(root_ty);
    let star = |label: &str, n: usize| format!("{}{label}", "*".repeat(n));
    for (i, &elem) in projection.iter().enumerate() {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        // (A step that names a part of the label in words takes the
        // dereferenced label: "the Some payload of *r".)
        if !matches!(elem, ProjectionElem::Deref | ProjectionElem::Downcast(..)) && derefs > 0 && prose_step(elem, variant.is_some(), prose, &style) {
            label = star(&label, std::mem::take(&mut derefs));
        }
        label = match elem {
            ProjectionElem::Deref if implicit[i] => continue,
            ProjectionElem::Deref if prose => format!("the value pointed to by {label}"),
            ProjectionElem::Deref => { derefs += 1; continue; }
            ProjectionElem::Downcast(_, v) => { variant = Some(v); continue; }
            ProjectionElem::Field(field, _) => {
                if let Some(v) = variant.take() {
                    let v = base.ty.ty_adt_def()?.variant(v);
                    prose = true;
                    let payload = format!("the {} payload of {label}", v.name);
                    if v.fields.len() == 1 { payload } else { format!("field {} of {payload}", v.fields[field].name) }
                } else if matches!(base.ty.kind(), TyKind::Closure(..)) {
                    prose = true;
                    format!("a capture of {}", star(&label, std::mem::take(&mut derefs)))
                } else {
                    let name = match base.ty.kind() {
                        TyKind::Adt(adt, _) if adt.is_enum() => return None,
                        TyKind::Adt(adt, _) => adt.non_enum_variant().fields[field].name.to_string(),
                        _ => field.index().to_string(),
                    };
                    if prose { format!("field {name} of {label}") } else { format!("{}.{name}", paren(&label, std::mem::take(&mut derefs))) }
                }
            }
            ProjectionElem::Index(local) => match &style {
                Style::Code(index) if prose => format!("element {} of {label}", index(local)?),
                Style::Code(index) => format!("{}[{}]", paren(&label, std::mem::take(&mut derefs)), index(local)?),
                Style::Words => { prose = true; format!("an element of {label}") }
            },
            // (A pattern's element, `let [a, b] = *arr;`, by its position:
            // `arr[0]` after code, "element 0 of …" after words.)
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } if prose => format!("element {offset} of {label}"),
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } => format!("{}[{offset}]", paren(&label, std::mem::take(&mut derefs))),
            ProjectionElem::ConstantIndex { offset, from_end: true, .. } => { prose = true; from_end_element(offset, &label) }
            ProjectionElem::Subslice { from, to, from_end } => match style {
                Style::Words => { prose = true; format!("a slice of {label}") }
                Style::Code(_) if from_end => {
                    prose = true;
                    format!("the subslice of {label} excluding {from} leading and {to} trailing elements")
                }
                Style::Code(_) => format!("{}[{from}..{to}]", paren(&label, std::mem::take(&mut derefs))),
            },
            _ => return None,
        };
    }
    if variant.is_some() && index_written { return None; }
    Some(match index {
        Some(index) if prose => format!("element {index} of {label}"),
        Some(index) => format!("{}[{index}]", paren(&label, derefs)),
        None => star(&label, derefs),
    })
}

/// #2025: the place a deref coercion through a Box starts from, `next`
/// for MIR's `**next` in `cur = next` (`next: &mut Box<List>`, `cur: &mut
/// List`): the trailing dereferences, the last of a Box, that a deref
/// coercion adds (`BorrowSpelling::is_deref_coercion`). The student wrote
/// that place; `&**next` written keeps its `**`.
pub(crate) fn coerced_from<'tcx>(tcx: TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, place: rustc_middle::mir::Place<'tcx>) -> Option<rustc_middle::mir::Place<'tcx>> {
    let (ProjectionElem::Deref, rest) = place.projection.split_last()? else { return None };
    let boxed = rustc_middle::mir::Place { local: place.local, projection: tcx.mk_place_elems(rest) };
    if !boxed.ty(body, tcx).ty.is_box() { return None; }
    let start = rest.iter().rposition(|e| *e != ProjectionElem::Deref).map_or(0, |i| i + 1);
    Some(rustc_middle::mir::Place { local: place.local, projection: tcx.mk_place_elems(&rest[..start]) })
}

/// A part of an aggregate a value is built into or returned in, from the
/// value-flow layer's typed component path: "field 0 of t", "element 1 of
/// a", "the Some payload of the return value", "field 1 of the Pair
/// payload of msg" (as `spell` names a variant's field).
pub(crate) fn component(root: &str, path: &[super::value_flow::ReturnPart]) -> String {
    use super::value_flow::ReturnPart;
    let mut label = root.to_owned();
    for part in path {
        label = match part {
            ReturnPart::Tuple(i) => format!("field {i} of {label}"),
            ReturnPart::Array(i) => format!("element {i} of {label}"),
            ReturnPart::Field(_, _, field) => format!("field {field} of {label}"),
            ReturnPart::Variant(variant, _, 1) => format!("the {variant} payload of {label}"),
            ReturnPart::Variant(variant, i, _) => format!("field {i} of the {variant} payload of {label}"),
        };
    }
    label
}

/// A reference or Box column as a loan's lender in a release sentence,
/// `column` already styled: the data it refers to ("the data behind r",
/// a reborrow of `*r`, `Lender::Deref`), the reference variable itself
/// ("the reference slot r", a borrow of `r`, D69.3), a Box's heap value
/// ("the contents of b"). These name a whole column's referent beside the
/// column, where `spell` words a dereference inside a place ("the value
/// pointed to by …").
pub(crate) fn data_behind(column: &str) -> String {
    format!("the data behind {column}")
}

/// See [`data_behind`].
pub(crate) fn reference_slot(column: &str) -> String {
    format!("the reference slot {column}")
}

/// See [`data_behind`].
pub(crate) fn contents_of(column: &str) -> String {
    format!("the contents of {column}")
}

/// Whether `elem` (not a dereference) names its part in words.
fn prose_step(elem: PlaceElem<'_>, in_variant: bool, prose: bool, style: &Style<'_>) -> bool {
    match elem {
        ProjectionElem::Field(..) => in_variant || prose,
        ProjectionElem::Index(_) | ProjectionElem::Subslice { .. } => prose || matches!(style, Style::Words),
        ProjectionElem::ConstantIndex { from_end, .. } => prose || from_end,
        _ => false,
    }
}

/// `label` dereferenced `n` times, ready for a field or an index: `(*p)`.
fn paren(label: &str, n: usize) -> String {
    if n == 0 { label.to_owned() } else { format!("({}{label})", "*".repeat(n)) }
}

/// #2025: which steps of `projection` (from a place of type `root`) are
/// the source's auto-deref: a run of dereferences of references or Boxes
/// that a field access or an index expression follows (`n.next` for MIR's
/// `(*(*n)).next`, `n: &mut Box<Node>`; `s[i]` for `(*s)[i]`). The source
/// writes none of them. A raw pointer has no auto-deref; a variant's
/// payload (`match *r`) isn't a field access, and MIR's constant indices
/// and subslices come from patterns, `let [a, b] = *arr;`, whose
/// dereference the source can write. `index`: an index expression counts
/// (for a formatter that writes `v[i]`; prose, "an element of *v", names
/// what is indexed).
pub(crate) fn auto_derefs<'tcx>(tcx: TyCtxt<'tcx>, root: Ty<'tcx>, projection: &[PlaceElem<'tcx>], index: bool) -> Vec<bool> {
    let mut ty = PlaceTy::from_ty(root);
    let pointer: Vec<bool> = projection.iter().map(|&elem| {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        elem == ProjectionElem::Deref && (base.ty.is_ref() || base.ty.is_box())
    }).collect();
    let mut implicit = vec![false; projection.len()];
    for i in (0..projection.len()).rev() {
        implicit[i] = pointer[i] && match projection.get(i + 1) {
            Some(ProjectionElem::Field(..)) => true,
            Some(ProjectionElem::Index(_)) => index,
            Some(ProjectionElem::Deref) => implicit[i + 1],
            _ => false,
        };
    }
    implicit
}

/// CR74: the element `offset` places from the end of `of`, as MIR's
/// `ConstantIndex { from_end: true }` counts it (1 is the last one), in
/// words a student reads one way: "the last element of `v`", "the
/// second-to-last element of `v`", never "element 1 from the end".
pub(crate) fn from_end_element(offset: u64, of: &str) -> String {
    let ordinal = match offset {
        0 | 1 => return format!("the last element of {of}"),
        2 => "second".to_owned(),
        3 => "third".to_owned(),
        n => format!("{n}{}", if (11..=13).contains(&(n % 100)) { "th" } else { match n % 10 { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" } }),
    };
    format!("the {ordinal}-to-last element of {of}")
}
