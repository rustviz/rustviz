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
use std::borrow::Cow;

/// One fragment of a student-facing place, value, or borrower phrase:
/// plain English words or a Rust code token (variable, field, variant, type,
/// call, or operator).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum PhrasePart {
    Plain(Cow<'static, str>),
    Code(String),
}

/// Structured student-facing phrase for a place, value, or borrower (S4, fx5).
/// Renders as plain text (`to_plain`) for MIR/fact records and censuses, or as
/// tooltip HTML (`to_html`) with only `Code` fragments set in code font —
/// replacing `hover_messages::phrase_html` and `embedded_phrase`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlacePhrase {
    pub(crate) parts: Vec<PhrasePart>,
}

impl serde::Serialize for PlacePhrase {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_plain())
    }
}

impl PlacePhrase {
    pub(crate) fn code(s: impl Into<String>) -> Self { let mut p = Self::default(); p.push_code(s); p }
    pub(crate) fn plain(s: impl Into<Cow<'static, str>>) -> Self { let mut p = Self::default(); p.push_plain(s); p }
    pub(crate) fn is_prose(&self) -> bool { self.parts.iter().any(|p| matches!(p, PhrasePart::Plain(_))) }

    pub(crate) fn push_plain(&mut self, s: impl Into<Cow<'static, str>>) {
        let s = s.into();
        if !s.is_empty() {
            if let Some(PhrasePart::Plain(prev)) = self.parts.last_mut() { prev.to_mut().push_str(&s); }
            else { self.parts.push(PhrasePart::Plain(s)); }
        }
    }

    pub(crate) fn push_code(&mut self, s: impl Into<String>) {
        let s = s.into();
        if !s.is_empty() {
            if let Some(PhrasePart::Code(prev)) = self.parts.last_mut() { prev.push_str(&s); }
            else { self.parts.push(PhrasePart::Code(s)); }
        }
    }

    pub(crate) fn extend(&mut self, other: PlacePhrase) {
        for part in other.parts {
            match part { PhrasePart::Plain(s) => self.push_plain(s), PhrasePart::Code(s) => self.push_code(s) }
        }
    }

    pub(crate) fn with_plain(mut self, s: impl Into<Cow<'static, str>>) -> Self { self.push_plain(s); self }
    pub(crate) fn with_code(mut self, s: impl Into<String>) -> Self { self.push_code(s); self }
    pub(crate) fn with(mut self, other: PlacePhrase) -> Self { self.extend(other); self }
    pub(crate) fn lead(prefix: impl Into<Cow<'static, str>>, inner: PlacePhrase) -> Self { Self::plain(prefix).with(inner) }
    pub(crate) fn vec_created() -> Self { Self::plain("the ").with_code("Vec").with_plain(" that ").with_code("vec!").with_plain(" creates") }
    pub(crate) fn try_operator() -> Self { Self::plain("the ").with_code("?").with_plain(" operator") }
    pub(crate) fn for_loop() -> Self { Self::plain("the ").with_code("for").with_plain(" loop") }
    pub(crate) fn for_loop_over(iter: PlacePhrase) -> Self { Self::plain("the ").with_code("for").with_plain(" loop over ").with(iter) }
    pub(crate) fn if_let() -> Self { Self::plain("the ").with_code("if let") }
    pub(crate) fn ref_to(mutable: bool, target: PlacePhrase) -> Self { Self::lead(if mutable { "a mutable reference to " } else { "a shared reference to " }, target) }
    pub(crate) fn taken_from(source: PlacePhrase) -> Self { Self::lead("the value previously taken from ", source) }
    pub(crate) fn converted_to(input: PlacePhrase, ty: String) -> Self { Self::lead("the value obtained by converting ", input).with_plain(" to ").with_code(ty) }
    pub(crate) fn box_coercion(ty: String, owner: PlacePhrase, via_ref: bool) -> Self {
        let out = Self::plain("the ").with_code(ty).with_plain(" inside ").with(owner);
        if via_ref { out.with_plain("'s Box") } else { out }
    }
    pub(crate) fn try_continue_payload(variant: &'static str, input: PlacePhrase) -> Self {
        Self::plain("the ").with_code(variant).with_plain(" payload of ").with(input).with_plain(" on the successful `?` path")
    }
    pub(crate) fn closure_passed_to(call: impl Into<String>) -> Self { Self::plain("the closure passed to ").with_code(call) }

    pub(crate) fn from_backticks(s: &str) -> Self {
        let mut out = Self::default();
        for (i, part) in s.split('`').enumerate() {
            if i % 2 == 1 { out.push_code(part); } else { out.push_plain(part.to_owned()); }
        }
        out
    }

    pub(crate) fn to_plain(&self) -> String {
        self.parts.iter().map(|p| match p { PhrasePart::Plain(s) => s.as_ref(), PhrasePart::Code(s) => s.as_str() }).collect()
    }

    pub(crate) fn to_html(&self) -> String {
        self.parts.iter().map(|p| match p {
            PhrasePart::Plain(s) => s.to_string(),
            PhrasePart::Code(s) => crate::svg_generator::hover_messages::code_html(s),
        }).collect()
    }
}

/// What a place's projection starts from.
pub(crate) struct Root {
    /// A variable (`s`), a static, or words naming a value ("the value
    /// returned by f").
    pub phrase: PlacePhrase,
    /// `phrase` is words, not code: what follows it is worded too.
    pub prose: bool,
}

impl Root {
    pub(crate) fn code(text: String) -> Self { Root { phrase: PlacePhrase::code(text), prose: false } }
    pub(crate) fn phrase(phrase: PlacePhrase) -> Self {
        let prose = matches!(phrase.parts.first(), Some(PhrasePart::Plain(_)));
        Root { phrase, prose }
    }
}

/// How elements are named.
pub(crate) enum Style<'a> {
    /// As the source indexes: `v[i]`, the index variable named by the
    /// callback (`None`: the place isn't named), `arr[1..3]` for a
    /// pattern's subslice. A variant left without a field names nothing.
    Code(&'a dyn Fn(Local) -> Option<String>),
    /// Like [`Style::Code`], with structured index phrases (e.g.
    /// `slots[the value previously taken from i]`).
    CodePhrase(&'a dyn Fn(Local) -> Option<PlacePhrase>),
    /// In words, for a place known only up to which element: "an element
    /// of v", "a slice of v". A variant left without a field is its enum.
    Words,
}

/// The place `root` followed by `projection` (from a value of type
/// `root_ty`) as the student writes it; `None` where a step has no
/// student form.
pub(crate) fn spell_phrase<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>) -> Option<PlacePhrase> {
    spell_then_phrase(tcx, root, root_ty, projection, style, None)
}

/// The place, then indexed with `index` as the source writes it (`v[i]`
/// for `Index::index(&*v, i)`, `v: &Vec<T>`): the indexing auto-derefs.
pub(crate) fn spell_indexed_phrase<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>, index: PlacePhrase) -> Option<PlacePhrase> {
    spell_then_phrase(tcx, root, root_ty, projection, style, Some(index))
}

fn spell_then_phrase<'tcx>(tcx: TyCtxt<'tcx>, root: Root, root_ty: Ty<'tcx>, projection: &[PlaceElem<'tcx>], style: Style<'_>, index: Option<PlacePhrase>) -> Option<PlacePhrase> {
    let index_written = matches!(style, Style::Code(_) | Style::CodePhrase(_));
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
    let mut label = root.phrase;
    let mut prose = root.prose;
    // Dereferences written but not yet applied to `label`: `*` in front,
    // in parentheses when a field or an index follows (`(*p).f`).
    let mut derefs = 0usize;
    let mut variant = None;
    let mut ty = PlaceTy::from_ty(root_ty);
    let star = |label: PlacePhrase, n: usize| if n == 0 { label } else { PlacePhrase::code("*".repeat(n)).with(label) };
    let paren = |label: PlacePhrase, n: usize| if n == 0 { label } else { PlacePhrase::code(format!("({}", "*".repeat(n))).with(label).with_code(")") };
    let idx_phrase = |label: PlacePhrase, idx: PlacePhrase, prose: bool, derefs: &mut usize| if prose {
        PlacePhrase::plain("element ").with(idx).with_plain(" of ").with(label)
    } else {
        paren(label, std::mem::take(derefs)).with_code("[").with(idx).with_code("]")
    };
    for (i, &elem) in projection.iter().enumerate() {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        // (A step that names a part of the label in words takes the
        // dereferenced label: "the Some payload of *r".)
        if !matches!(elem, ProjectionElem::Deref | ProjectionElem::Downcast(..)) && derefs > 0 && prose_step(elem, variant.is_some(), prose, &style) {
            label = star(label, std::mem::take(&mut derefs));
        }
        label = match elem {
            ProjectionElem::Deref if implicit[i] && prose && base.ty.is_box() =>
                PlacePhrase::lead("the boxed value in ", label),
            ProjectionElem::Deref if implicit[i] => continue,
            ProjectionElem::Deref if prose => PlacePhrase::lead("the value pointed to by ", label),
            ProjectionElem::Deref => { derefs += 1; continue; }
            ProjectionElem::Downcast(_, v) => { variant = Some(v); continue; }
            ProjectionElem::Field(field, _) => {
                if let Some(v) = variant.take() {
                    let v = base.ty.ty_adt_def()?.variant(v);
                    prose = true;
                    let payload = PlacePhrase::plain("the ").with_code(v.name.to_string()).with_plain(" payload of ").with(label);
                    if v.fields.len() == 1 { payload } else { PlacePhrase::plain("field ").with_code(v.fields[field].name.to_string()).with_plain(" of ").with(payload) }
                } else if matches!(base.ty.kind(), TyKind::Closure(..)) {
                    prose = true;
                    PlacePhrase::lead("a capture of ", star(label, std::mem::take(&mut derefs)))
                } else {
                    let name = match base.ty.kind() {
                        TyKind::Adt(adt, _) if adt.is_enum() => return None,
                        TyKind::Adt(adt, _) => adt.non_enum_variant().fields[field].name.to_string(),
                        _ => field.index().to_string(),
                    };
                    if prose { PlacePhrase::plain("field ").with_code(name).with_plain(" of ").with(label) }
                    else { paren(label, std::mem::take(&mut derefs)).with_code(format!(".{name}")) }
                }
            }
            ProjectionElem::Index(local) => match &style {
                Style::Code(index) => idx_phrase(label, PlacePhrase::code(index(local)?), prose, &mut derefs),
                Style::CodePhrase(index) => idx_phrase(label, index(local)?, prose, &mut derefs),
                Style::Words => { prose = true; PlacePhrase::lead("an element of ", label) }
            },
            // (A pattern's element, `let [a, b] = *arr;`, by its position:
            // `arr[0]` after code, "element 0 of …" after words.)
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } if prose => PlacePhrase::lead(format!("element {offset} of "), label),
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } => paren(label, std::mem::take(&mut derefs)).with_code(format!("[{offset}]")),
            ProjectionElem::ConstantIndex { offset, from_end: true, .. } => { prose = true; from_end_element_phrase(offset, label) }
            ProjectionElem::Subslice { from, to, from_end } => match style {
                // (txfix7 F: a pattern's `rest @ ..` of an array, `let [head,
                // tail @ ..] = a;` with `a: [String; 65]`, is an owned array
                // of the remaining elements, `[String; 64]`, never a slice:
                // "the rest of a (`a[1..]`)", in the index style of `a[0]`.)
                Style::Words if !from_end && matches!(base.ty.kind(), TyKind::Array(..)) => {
                    let len = match base.ty.kind() { TyKind::Array(_, n) => n.try_to_target_usize(tcx), _ => None };
                    let tail = len == Some(to);
                    let range = if tail { format!("[{from}..]") } else { format!("[{from}..{to}]") };
                    let simple = !prose && label.to_plain().chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
                    let code = simple.then(|| label.clone().with_code(range));
                    prose = true;
                    let words = match (tail, from) {
                        (true, 0) => PlacePhrase::lead("every element of ", label),
                        (true, _) => PlacePhrase::lead("the rest of ", label),
                        _ => PlacePhrase::lead("part of ", label),
                    };
                    match code { Some(code) => words.with_plain(" (").with(code).with_plain(")"), None => words }
                }
                Style::Words => { prose = true; PlacePhrase::lead("a slice of ", label) }
                Style::Code(_) | Style::CodePhrase(_) if from_end => {
                    prose = true;
                    PlacePhrase::lead("the subslice of ", label).with_plain(format!(" excluding {from} leading and {to} trailing elements"))
                }
                Style::Code(_) | Style::CodePhrase(_) => paren(label, std::mem::take(&mut derefs)).with_code(format!("[{from}..{to}]")),
            },
            _ => return None,
        };
    }
    if variant.is_some() && index_written { return None; }
    Some(match index {
        Some(idx) if prose => {
            // A pure numeric literal index ("element 0 of ...") stays plain,
            // while a variable/expression index ("element `i` of ...") is code.
            let plain_num = matches!(idx.parts.as_slice(), [PhrasePart::Code(s)] if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
            let out = if plain_num { PlacePhrase::plain(format!("element {} of ", idx.to_plain())) }
                else { PlacePhrase::plain("element ").with(idx).with_plain(" of ") };
            out.with(label)
        }
        Some(idx) => paren(label, derefs).with_code("[").with(idx).with_code("]"),
        None => star(label, derefs),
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
pub(crate) fn component_phrase(mut label: PlacePhrase, path: &[super::value_flow::ReturnPart]) -> PlacePhrase {
    use super::value_flow::ReturnPart;
    for part in path {
        label = match part {
            ReturnPart::Tuple(i) => PlacePhrase::plain("field ").with_code(i.to_string()).with_plain(" of ").with(label),
            ReturnPart::Array(i) => PlacePhrase::lead(format!("element {i} of "), label),
            ReturnPart::Field(_, _, field) => PlacePhrase::plain("field ").with_code(field.clone()).with_plain(" of ").with(label),
            ReturnPart::Variant(variant, _, 1) => PlacePhrase::plain("the ").with_code(variant.clone()).with_plain(" payload of ").with(label),
            ReturnPart::Variant(variant, i, _) => PlacePhrase::plain("field ").with_code(i.to_string()).with_plain(" of the ").with_code(variant.clone()).with_plain(" payload of ").with(label),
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
    from_end_element_phrase(offset, PlacePhrase::code(of)).to_plain()
}

/// Structured [`PlacePhrase`] version of [`from_end_element`].
pub(crate) fn from_end_element_phrase(offset: u64, of: PlacePhrase) -> PlacePhrase {
    let ordinal = match offset {
        0 | 1 => return PlacePhrase::lead("the last element of ", of),
        2 => "second".to_owned(),
        3 => "third".to_owned(),
        n => format!("{n}{}", if (11..=13).contains(&(n % 100)) { "th" } else { match n % 10 { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" } }),
    };
    PlacePhrase::lead(format!("the {ordinal}-to-last element of "), of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::hover_messages::code_html;

    #[test]
    fn place_phrase_merges_adjacent_code_and_keeps_words_plain() {
        let mut idx = PlacePhrase::code("slots[");
        idx.extend(PlacePhrase::taken_from(PlacePhrase::code("i")));
        idx.push_code("]");
        assert_eq!(idx.to_plain(), "slots[the value previously taken from i]");
        assert_eq!(
            idx.to_html(),
            format!("{}the value previously taken from {}", code_html("slots["), code_html("i]"))
        );

        let mut deref_payload = PlacePhrase::code("(*");
        let mut some_op = PlacePhrase::plain("the ");
        some_op.push_code("Some");
        some_op.push_plain(" payload of ");
        some_op.push_code("op");
        deref_payload.extend(some_op);
        deref_payload.push_code(").0");
        assert_eq!(deref_payload.to_plain(), "(*the Some payload of op).0");
        assert_eq!(
            deref_payload.to_html(),
            format!("{}the {} payload of {}", code_html("(*"), code_html("Some"), code_html("op).0"))
        );

        assert_eq!(
            PlacePhrase::vec_created().to_html(),
            format!("the {} that {} creates", code_html("Vec"), code_html("vec!"))
        );
        assert_eq!(
            PlacePhrase::box_coercion("List".into(), PlacePhrase::code("next"), true).to_html(),
            format!("the {} inside {}'s Box", code_html("List"), code_html("next"))
        );
    }
}
