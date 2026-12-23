//! An exact place, as rustc has it, and the one function that names it.
//! Each step has its own kind, so a part can't be told as its container,
//! and a value without a name in the source can't get one.
use super::*;
use crate::facts::EndProjection as P;
use rustc_middle::mir::{VarDebugInfoContents, RETURN_PLACE};
use rustc_middle::ty::TyKind;

/// `noun`: its type, where the source has a name for it.
pub(crate) struct Site { pub base: Base, pub path: Vec<Part>, pub noun: Option<String> }
pub(crate) enum Base {
    /// Written in the source, or a field that has its own column.
    Variable(String),
    /// What `?` takes out of a success; the compiler calls it `val`.
    HandedOn,
    /// The function's own result.
    Returned,
    /// A value on its way, of this type.
    Temporary(Option<String>),
}
pub(crate) enum Part {
    /// Behind a reference.
    Behind,
    /// The content of a `Box`.
    Boxed,
    Field(String),
    /// Index known.
    Element(u64),
    /// Index as the source writes it, if it does.
    Indexed(Option<String>),
    Last,
    Slice,
    /// What an enum's variant holds, and the variant as the source writes it.
    Payload(Payload, String),
}
/// (`Typed`: the only one of its type there.)
pub(crate) enum Payload { Whole, Only, Named(String), Typed(String), OneOf }

impl Account<'_, '_> {
    pub(super) fn exact_place(&self, p: &PlaceId, at: Location) -> Site {
        let front = |i: usize| PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
        let written = |q: &PlaceId| self.body.var_debug_info.iter().find_map(|v| match v.value {
            VarDebugInfoContents::Place(x) if PlaceId::new(self.tcx, x) == *q => Some(if self.facts.kind == crate::facts::BodyKind::Closure { v.name.as_str().replace("__", ".") } else { v.name.to_string() }),
            _ => None,
        });
        // (All a closure captured lies in its first local: each part has a name.)
        let captured = (self.facts.kind == crate::facts::BodyKind::Closure && p.local.as_usize() == 1).then(|| (0..=p.projection.len()).rev().find_map(|i| Some((written(&front(i))?, i)))).flatten();
        let (base, from) = if self.hidden(p.local) { (Base::HandedOn, 0) }
            else if let Some((n, i)) = captured { (Base::Variable(n), i) }
            else if let Some((n, i)) = (0..=p.projection.len()).rev().find_map(|i| // (A Box's column stands for its content too: that is `*b`.)
                Some((self.facts.column(&front(i)).filter(|c| c.place == front(i) && (i == 0 || p.projection[i - 1] != P::Deref || c.name.starts_with('*')))?.name.clone(), i))) { (Base::Variable(self.told_as(p.local, &n)), i) }
            else if let Some(n) = self.column_name(p.local) { (Base::Variable(self.told_as(p.local, n)), 0) }
            else if let Some((n, i)) = (0..=p.projection.len()).rev().find_map(|i| Some((written(&front(i))?, i))) { (Base::Variable(self.told_as(p.local, &n)), i) }
            else if p.local == RETURN_PLACE { (Base::Returned, 0) }
            else { (Base::Temporary(self.noun(&front(0)).filter(|n| n != "value")), 0) };
        let mut path = vec![];
        let mut i = from;
        while i < p.projection.len() {
            let ty = self.ty(&front(i));
            path.push(match &p.projection[i] {
                P::Deref => if ty.is_some_and(|t| t.is_box()) { Part::Boxed } else { Part::Behind },
                P::Field(f) => Part::Field(match ty.map(|t| t.kind()) {
                    Some(TyKind::Adt(d, _)) if d.is_struct() || d.is_union() => d.non_enum_variant().fields.iter().nth(*f).map_or(f.to_string(), |x| x.name.to_string()),
                    _ => f.to_string(),
                }),
                P::ConstantIndex { offset, from_end: false, .. } => Part::Element(*offset),
                P::ConstantIndex { offset: 1, .. } => Part::Last,
                P::ConstantIndex { .. } => Part::Indexed(None),
                P::Index(_) => Part::Indexed(self.index_text(at)),
                P::Subslice { .. } => Part::Slice,
                P::Downcast(v) => { let variant = self.variant(ty, *v); Part::Payload({
                    let fields = ty.and_then(|t| t.ty_adt_def()).and_then(|d| d.variants().get(rustc_abi::VariantIdx::from_usize(*v))).map(|v| v.fields.iter().map(|f| f.name.to_string()).collect::<Vec<_>>()).unwrap_or_default();
                    match p.projection.get(i + 1) {
                        Some(P::Field(f)) => {
                            i += 1;
                            match fields.get(*f) {
                                _ if fields.len() == 1 => Payload::Only,
                                Some(n) if n.parse::<usize>().is_err() => Payload::Named(n.clone()),
                                _ => {
                                    let nouns: Vec<Option<String>> = (0..fields.len()).map(|f| { let mut q = front(i); q.projection.push(P::Field(f)); self.noun(&q) }).collect();
                                    match nouns.get(*f) { Some(Some(n)) if n != "value" && nouns.iter().filter(|m| m.as_ref() == Some(n)).count() == 1 => Payload::Typed(n.clone()), _ => Payload::OneOf }
                                }
                            }
                        }
                        _ => Payload::Whole,
                    }
                }, variant) }
                P::OpaqueCast(_) | P::UnwrapUnsafeBinder(_) => { i += 1; continue; }
            });
            i += 1;
        }
        Site { base, path, noun: self.noun(p).filter(|n| n != "value") }
    }

    /// `Action::Finish`, `Some`: a variant in the words of this function.
    fn variant(&self, ty: Option<rustc_middle::ty::Ty<'_>>, v: usize) -> String {
        let Some(d) = ty.and_then(|t| t.ty_adt_def()) else { return "it".into() };
        let Some(name) = d.variants().get(rustc_abi::VariantIdx::from_usize(v)).map(|v| v.name.to_string()) else { return "it".into() };
        if !d.did().is_local() { return name; }
        let of = self.tcx.item_name(d.did());
        let source = self.tcx.sess.source_map().span_to_snippet(self.body.span.source_callsite()).unwrap_or_default();
        ["Self".to_owned(), of.to_string()].iter().map(|o| format!("{o}::{name}")).find(|n| source.contains(n.as_str())).unwrap_or(if source.contains(&name) { name } else { format!("{of}::{name}") })
    }

    /// `i` of the only `x[i]` at this place in the source.
    fn index_text(&self, at: Location) -> Option<String> {
        let span = self.body.source_info(at).span;
        if span.from_expansion() { return None; }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        let (Some(a), Some(b)) = (s.find('['), s.find(']')) else { return None };
        let index = s.get(a + 1..b)?;
        (a > 0 && s.matches('[').count() == 1 && !index.is_empty() && index.chars().all(|c| c.is_alphanumeric() || c == '_')).then(|| index.to_owned())
    }
}

/// Every place's name comes from here.
pub(super) fn name(site: &Site) -> String {
    let (mut text, mut code) = match &site.base {
        Base::Variable(n) => (n.clone(), true),
        Base::HandedOn => ("what ? hands on".to_owned(), false),
        Base::Returned => ("the function’s result".to_owned(), false),
        Base::Temporary(Some(t)) => (format!("the temporary {t}"), false),
        Base::Temporary(None) => ("a temporary value".to_owned(), false),
    };
    // (`x.f` and `x[i]` reach through a reference or a Box by themselves.)
    let (mut stars, mut boxed) = (0, false);
    for part in &site.path {
        match part {
            Part::Behind | Part::Boxed => { if code { stars += 1; boxed = matches!(part, Part::Boxed); } else { text = format!("what {text} points to"); } continue; }
            Part::Field(f) => text = if code { format!("{text}.{f}") } else { format!("the field {f} of {text}") },
            Part::Element(i) => if code { text = format!("{text}[{i}]") } else { text = format!("an element of {text}") },
            Part::Indexed(Some(i)) if code => text = format!("{text}[{i}]"),
            Part::Indexed(_) => { text = format!("an element of {text}"); code = false; }
            Part::Last => { text = format!("the last element of {text}"); code = false; }
            Part::Slice => { text = format!("a slice of {text}"); code = false; }
            Part::Payload(Payload::Whole | Payload::Only, v) => { text = format!("the value inside {v}"); code = false; }
            Part::Payload(Payload::Named(f), v) => { text = format!("the field {f} inside {v}"); code = false; }
            Part::Payload(Payload::Typed(n), v) => { text = format!("the {n} inside {v}"); code = false; }
            Part::Payload(Payload::OneOf, v) => { text = format!("one of the values inside {v}"); code = false; }
        }
        stars = 0;
    }
    if stars == 0 { return text; }
    // (A word for it, not the stars of the source: "the List behind rest".)
    match site.noun.as_ref().filter(|n| !n.ends_with("reference") && !n.starts_with('&')) { Some(n) => format!("the {n} {} {text}", if boxed && stars == 1 { "in" } else { "behind" }), None => format!("what {text} {}", if boxed && stars == 1 { "holds" } else { "points to" }) }
}
