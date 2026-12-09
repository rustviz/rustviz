//! Annotations: the teaching clauses the walk knows from syntax alone
//! (single-source drawing, phase one; `docs/rustviz3/single-source-drawing.md`).
//!
//! The fact layer knows *what* happens to a place (a move, a loan, its
//! end). It doesn't know the words a student reads around it: the macro
//! that borrows ("println! borrows s for formatting"), the receiver
//! ("(as self)"), the call whose signature ties a result to an argument,
//! closure captures, the `for` loop's iterator, a `?`'s early return. The
//! walk does, at the expression it is visiting. An [`Annotation`] carries
//! those syntax-only ingredients, keyed by `(place, HIR id, effect kind)`.
//! A fact effect finds its annotation with the same key: its HIR id is
//! `body.location_to_hir_id(ev.display_location)`.
//!
//! This module is built in shadow: the walk records annotations next to
//! the events it produces today, and nothing reads them for drawing yet.
//! `RV3_ANNOTATION_CENSUS` prints both sides (annotations and fact
//! effects) for the coverage report (`scripts/annotation-coverage.py`).

use std::collections::BTreeMap;

use rustc_hir::HirId;
use rustc_utils::BodyExt;

use crate::facts::schema::{BodyFacts, Fact};
use crate::svg_generator::data::{BorrowVia, BreakAlt, DeepPlace, ExternalEvent, ImplicitRef, LoopHead, ResourceAccessPoint, ResourceTy, TryMove};

/// What a fact effect does to one place, as the drawing tells it apart.
/// Mutability is part of the kind where the walk's wording depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffectKind {
    /// The place gets a value (a binding, an assignment, a parameter).
    Init,
    /// Its value is moved out.
    Move,
    /// Its value is copied out.
    Copy,
    /// It lends its value (to a reference, or to a call by reference).
    Lend { mutable: bool },
    /// It receives a reference.
    Borrow { mutable: bool },
    /// A loan of it ends: it can be used again.
    Release { mutable: bool },
    /// A reference it holds stops being used.
    HolderEnd { mutable: bool },
    /// Its scope ends.
    ScopeEnd,
    /// Its old value is dropped (reassignment, an early exit, by hand).
    Drop,
    /// A temporary's value is dropped.
    TempDrop,
    /// A closure stored in it is called.
    Call,
    /// A note with no effect of its own (a tied parameter, a dead loan, a
    /// failed let-chain part): attached to whatever boundary is there.
    Note,
}

impl EffectKind {
    /// Kinds that name the same fact effect when the mutability isn't
    /// known on one side (a fact `BorrowEnd` carries no loan kind).
    pub fn same_effect(self, other: Self) -> bool {
        use EffectKind::*;
        match (self, other) {
            (Lend { .. }, Lend { .. }) | (Borrow { .. }, Borrow { .. })
            | (Release { .. }, Release { .. }) | (HolderEnd { .. }, HolderEnd { .. }) => true,
            (ScopeEnd, Drop) | (Drop, ScopeEnd) => true,
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationKey {
    pub place: String,
    pub hir: HirId,
    pub kind: EffectKind,
}

impl AnnotationKey {
    /// A total order for the store (`HirId` has none of its own).
    fn order(&self) -> (String, u32, u32, EffectKind) {
        (self.place.clone(), self.hir.owner.def_id.local_def_index.as_u32(), self.hir.local_id.as_u32(), self.kind)
    }
}

/// One syntax-only ingredient of a clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ingredient {
    /// The function a value or reference goes to (`take`, `first_word`).
    Callee(String),
    /// The macro that receives it (`println!`, `vec!`).
    Macro(String),
    /// A syntax flag of the event and its value, as the walk recorded it
    /// (`implicit: Self_`, `into_closure`, `via: first_word`, ...).
    Syntax { field: &'static str, value: String },
    /// Structured borrow-via-call signature tie (`StaticBorrow`/`MutableBorrow`).
    Via(Box<BorrowVia>),
    /// Structured implicit reference kind (`PassByStaticReference`/`PassByMutableReference`).
    Implicit(ImplicitRef),
    /// Structured deep deref place (`PassBy*`).
    Deep(Box<DeepPlace>),
    /// Structured `for`-loop head transfer (`Move`).
    LoopHead(LoopHead),
    /// Structured `?`-operator move kind (`Move`).
    ViaTry(TryMove),
    /// Structured `break` alternative (`Move`/`Copy`/`Borrow`/`PassBy*`).
    BreakAlt(Box<BreakAlt>),
    /// A whole note the walk adds (it has no fact effect of its own).
    Note(String),
    /// The note's full walk event, so the single-source renderer can render
    /// the note sentence directly without reading walk `external_events`.
    NoteEvent(Box<ExternalEvent>),
}

impl std::fmt::Display for Ingredient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ingredient::Callee(name) => write!(f, "callee={name}"),
            Ingredient::Macro(name) => write!(f, "macro={name}"),
            Ingredient::Syntax { field, value } => write!(f, "{field}={value}"),
            Ingredient::Via(via) => write!(f, "via={}", via.func),
            Ingredient::Implicit(imp) => write!(f, "implicit={imp:?}"),
            Ingredient::Deep(deep) => write!(f, "deep={deep:?}"),
            Ingredient::LoopHead(head) => write!(f, "loop_head={head:?}"),
            Ingredient::ViaTry(via_try) => write!(f, "via_try={via_try:?}"),
            Ingredient::BreakAlt(alt) => write!(f, "break_alt={alt:?}"),
            Ingredient::Note(text) => write!(f, "note={text}"),
            Ingredient::NoteEvent(ev) => {
                let text = format!("{ev:?}");
                write!(f, "note={}", text.split_once(" {").map_or(text.as_str(), |(name, _)| name))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub key: AnnotationKey,
    /// The source row the walk produced the event on.
    pub line: usize,
    /// The walk event it comes from.
    pub event: usize,
    pub ingredients: Vec<Ingredient>,
}

/// Annotations by key. A key can hold several: the walk can make two
/// events of one kind for one place at one expression (a nested call).
/// Those are the ambiguous keys the coverage report counts.
#[derive(Default, Debug)]
pub struct AnnotationStore {
    by_key: BTreeMap<(String, u32, u32, EffectKind), Vec<Annotation>>,
}

impl AnnotationStore {
    pub fn insert(&mut self, annotation: Annotation) {
        let slot = self.by_key.entry(annotation.key.order()).or_default();
        // The walk can emit the same event twice through two passes.
        if !slot.iter().any(|other| other.event == annotation.event && other.ingredients == annotation.ingredients) {
            slot.push(annotation);
        }
    }

    #[cfg(test)]
    pub fn get(&self, key: &AnnotationKey) -> &[Annotation] {
        self.by_key.get(&key.order()).map(Vec::as_slice).unwrap_or_default()
    }

    #[cfg(test)]
    /// The annotations for a fact effect. Kinds match up to the
    /// mutability a fact may not know (`EffectKind::same_effect`).
    pub fn lookup<'s>(&'s self, place: &'s str, hir: HirId, kind: EffectKind) -> impl Iterator<Item = &'s Annotation> + 's {
        self.by_key.values().flatten()
            .filter(move |a| a.key.place == place && a.key.hir == hir && a.key.kind.same_effect(kind))
    }

    #[cfg(test)]
    /// The annotations for a fact effect, looked up from the effect's own
    /// expression outward. A fact's HIR id is the MIR location's scope,
    /// often a sub-expression (the receiver `s` of `s.as_bytes()`, an
    /// argument inside `format_args!`), while the walk annotates the
    /// expression it was visiting. The nearest enclosing expression with
    /// an annotation of this place and kind wins; `ancestors` is the
    /// effect's HIR id followed by its parents up to its statement.
    pub fn lookup_enclosing<'s>(&'s self, place: &'s str, kind: EffectKind, ancestors: impl IntoIterator<Item = HirId>)
        -> Vec<&'s Annotation>
    {
        for hir in ancestors {
            let found: Vec<_> = self.lookup(place, hir, kind).collect();
            if !found.is_empty() {
                return found;
            }
        }
        vec![]
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_key.values().map(Vec::len).sum()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.by_key.values().flatten()
    }
}

fn place_of(ty: &ResourceTy) -> Option<String> {
    match ty {
        ResourceTy::Value(rap) | ResourceTy::Deref(rap) => match rap {
            ResourceAccessPoint::Function(_) => None,
            rap => Some(rap.name().to_string()),
        },
        ResourceTy::DerefField(rap, ..) | ResourceTy::Index(rap, ..) => Some(rap.name().to_string()),
        ResourceTy::Temporary { .. } => Some("(temporary)".to_string()),
        _ => None,
    }
}

fn callee_of(ty: &ResourceTy) -> Option<Ingredient> {
    let ResourceTy::Value(ResourceAccessPoint::Function(f)) = ty else { return None };
    let name = f.name.to_string();
    Some(if name.ends_with('!') { Ingredient::Macro(name) } else { Ingredient::Callee(name) })
}

/// The places an event's dots belong to, each with its effect kind.
pub fn effects_of(event: &ExternalEvent) -> Vec<(String, EffectKind)> {
    use EffectKind::*;
    use ExternalEvent as E;
    let pair = |from: &ResourceTy, from_kind, to: &ResourceTy, to_kind| -> Vec<(String, EffectKind)> {
        place_of(from).map(|p| (p, from_kind)).into_iter().chain(place_of(to).map(|p| (p, to_kind))).collect()
    };
    let one = |ro: &ResourceAccessPoint, kind| vec![(ro.name().to_string(), kind)];
    match event {
        E::Bind { from, to, .. } => pair(from, Move, to, Init),
        E::Copy { from, to, .. } => pair(from, Copy, to, Init),
        E::Move { from, to, .. } => pair(from, Move, to, Init),
        E::StaticBorrow { from, to, .. } => pair(from, Lend { mutable: false }, to, Borrow { mutable: false }),
        E::MutableBorrow { from, to, .. } => pair(from, Lend { mutable: true }, to, Borrow { mutable: true }),
        E::StaticDie { from, to, .. } => pair(from, HolderEnd { mutable: false }, to, Release { mutable: false }),
        E::MutableDie { from, to, .. } => pair(from, HolderEnd { mutable: true }, to, Release { mutable: true }),
        E::RefDie { from, to, .. } => pair(from, HolderEnd { mutable: false }, to, Release { mutable: false }),
        E::PassByStaticReference { from, .. } => place_of(from).map(|p| (p, Lend { mutable: false })).into_iter().collect(),
        E::PassByMutableReference { from, .. } => place_of(from).map(|p| (p, Lend { mutable: true })).into_iter().collect(),
        E::GoOutOfScope { ro, .. } => one(ro, ScopeEnd),
        E::OwnerDropAtReassign { ro, .. } | E::ManuallyDropByHand { ro, .. } | E::OwnerDropIfTryReturns { ro, .. }
        | E::OwnerDropUnlessReturned { ro, .. } | E::PassRestDrop { ro, .. } => one(ro, Drop),
        E::TemporaryDrop { ro, .. } | E::TupleTempDrop { ro, .. } | E::LoopIteratorDrop { ro, .. } => one(ro, TempDrop),
        E::LoopExitMove { ro, .. } | E::OrAltMove { ro, .. } => one(ro, Move),
        E::OrAltBorrow { ro, .. } => one(ro, Lend { mutable: false }),
        E::InitRefParam { param, .. } => vec![(param.name().to_string(), Init)],
        E::ClosureCall { closure, .. } => place_of(closure).map(|p| (p, Call)).into_iter().collect(),
        E::LoopMaybeInit { ro, .. } | E::LoopExitKept { ro, .. } | E::ChainFailAssign { ro, .. }
        | E::ChainFailUse { ro, .. } | E::ReslicedInPlace { ro, .. } | E::TiedParamNote { ro, .. }
        | E::DeadElseNote { ro, .. } | E::DeadLoanNote { ro, .. } | E::AssignmentJoin { ro, .. } => one(ro, Note),
        E::Branch { .. } => vec![],
    }
}

/// The syntax-only ingredients of an event: what a template over the
/// fact effect can't say. Empty for an event the facts fully describe.
pub fn ingredients_of(event: &ExternalEvent) -> Vec<Ingredient> {
    use ExternalEvent as E;
    let mut out = Vec::new();
    let mut flag = |field: &'static str, on: bool| if on { out.push(Ingredient::Syntax { field, value: "true".into() }) };
    match event {
        E::Copy { into_closure, closure_value, break_alt, .. } => {
            flag("into_closure", *into_closure);
            flag("closure_value", *closure_value);
            if let Some(alt) = break_alt { out.push(Ingredient::BreakAlt(Box::new(alt.clone()))); }
        }
        E::Move { into_closure, closure_value, break_out, break_alt, .. } => {
            flag("into_closure", *into_closure);
            flag("closure_value", *closure_value);
            flag("break_out", *break_out);
            if let Some(alt) = break_alt { out.push(Ingredient::BreakAlt(Box::new(alt.clone()))); }
        }
        E::PassByStaticReference { refcell_borrow_mut, pointee_interior_mut, result_keeps_borrow, break_alt, .. } => {
            flag("refcell_borrow_mut", *refcell_borrow_mut);
            flag("pointee_interior_mut", *pointee_interior_mut);
            flag("result_keeps_borrow", *result_keeps_borrow);
            if let Some(alt) = break_alt { out.push(Ingredient::BreakAlt(Box::new(alt.clone()))); }
        }
        E::PassByMutableReference { manually_takes, result_keeps_borrow, break_alt, .. } => {
            flag("manually_takes", *manually_takes);
            flag("result_keeps_borrow", *result_keeps_borrow);
            if let Some(alt) = break_alt { out.push(Ingredient::BreakAlt(Box::new(alt.clone()))); }
        }
        E::StaticBorrow { break_alt, .. } | E::MutableBorrow { break_alt, .. } => {
            if let Some(alt) = break_alt { out.push(Ingredient::BreakAlt(Box::new(alt.clone()))); }
        }
        E::TemporaryDrop { literal, .. } => flag("literal", *literal),
        _ => {}
    }
    let mut value = |field: &'static str, value: Option<String>| if let Some(value) = value {
        out.push(Ingredient::Syntax { field, value });
    };
    match event {
        E::Copy { into_ctor, of_const, .. } => {
            value("into_ctor", into_ctor.clone());
            value("of_const", of_const.clone());
        }
        E::Move { carried_with, loop_head, via_try, .. } => {
            value("carried_with", carried_with.as_ref().map(|(a, b)| format!("{a}:{b}")));
            if *loop_head != LoopHead::No { out.push(Ingredient::LoopHead(loop_head.clone())); }
            if let Some(t) = via_try { out.push(Ingredient::ViaTry(*t)); }
        }
        E::StaticBorrow { via, .. } | E::MutableBorrow { via, .. } => {
            if let Some(v) = via { out.push(Ingredient::Via(Box::new(v.clone()))); }
        }
        E::PassByStaticReference { implicit, deep, .. } | E::PassByMutableReference { implicit, deep, .. } => {
            if *implicit != ImplicitRef::No { out.push(Ingredient::Implicit(implicit.clone())); }
            if let Some(d) = deep { out.push(Ingredient::Deep(Box::new(d.clone()))); }
        }
        E::TemporaryDrop { ty, when, .. } => {
            value("ty", ty.clone());
            value("when", Some(when.clone()).filter(|w| !w.is_empty()));
        }
        E::LoopIteratorDrop { after_item, .. } => value("after_item", after_item.clone()),
        _ => {}
    }
    if let E::LoopMaybeInit { .. } | E::LoopExitKept { .. } | E::ChainFailAssign { .. } | E::ChainFailUse { .. }
        | E::ReslicedInPlace { .. } | E::TiedParamNote { .. } | E::DeadElseNote { .. } | E::DeadLoanNote { .. } = event
    {
        let text = format!("{event:?}");
        out.push(Ingredient::Note(text.split_once(" {").map_or(text.as_str(), |(name, _)| name).to_string()));
        out.push(Ingredient::NoteEvent(Box::new(event.clone())));
    }
    let callee = match event {
        E::Copy { to, .. } | E::Move { to, .. } | E::PassByStaticReference { to, .. }
        | E::PassByMutableReference { to, .. } | E::StaticBorrow { to, .. } | E::MutableBorrow { to, .. } => callee_of(to),
        _ => None,
    };
    out.extend(callee);
    out
}

/// The annotations of one walk event at the expression `hir`, one per
/// place it draws on. None when the event has no syntax-only ingredient.
pub fn annotations_of(event: &ExternalEvent, hir: HirId, line: usize) -> Vec<Annotation> {
    let ingredients = ingredients_of(event);
    if ingredients.is_empty() {
        return vec![];
    }
    effects_of(event).into_iter().map(|(place, kind)| Annotation {
        key: AnnotationKey { place, hir, kind },
        line,
        event: event.get_id(),
        ingredients: ingredients.clone(),
    }).collect()
}

/// The fact effects of a body, keyed the way annotations are: the place,
/// the HIR id of the effect's display location, and its kind. With the
/// source row of the fact.
pub fn fact_effects(body: &rustc_middle::mir::Body<'_>, facts: &BodyFacts) -> Vec<(AnnotationKey, usize)> {
    use EffectKind::*;
    let loan_kind = |loan: &usize| facts.loans.iter().find(|l| l.loan == *loan).map(|l| l.kind == crate::facts::schema::FactBorrowKind::Mut);
    let mut out = Vec::new();
    for row in &facts.rows {
        for ev in &row.facts {
            let hir = body.location_to_hir_id(ev.display_location);
            let mut push = |place: &str, kind| if !place.is_empty() {
                out.push((AnnotationKey { place: place.to_string(), hir, kind }, row.line));
            };
            match &ev.fact {
                Fact::Init { path, .. } => push(path, Init),
                Fact::Move { path, to, .. } => { push(path, Move); push(to, Init); }
                Fact::Copy { path, to, .. } => { push(path, Copy); push(to, Init); }
                Fact::Borrow { lender, kind, holder, .. } => {
                    let mutable = *kind == crate::facts::schema::FactBorrowKind::Mut;
                    push(lender, Lend { mutable });
                    push(holder, Borrow { mutable });
                }
                Fact::BorrowEnd { loan, lender, holder, .. } => {
                    let mutable = loan_kind(loan).unwrap_or(false);
                    push(lender, Release { mutable });
                    push(holder, HolderEnd { mutable });
                }
                Fact::HoldEnd { holder, .. } => push(holder, HolderEnd { mutable: false }),
                Fact::Drop { path, .. } => push(path, Drop),
                Fact::ScopeEnd { path, .. } => push(path, ScopeEnd),
                Fact::TempDrop { .. } => push("(temporary)", TempDrop),
                _ => {}
            }
        }
    }
    out
}

/// `RV3_ANNOTATION_CENSUS`: print the census lines for the coverage report.
pub fn census_enabled() -> bool {
    std::env::var_os("RV3_ANNOTATION_CENSUS").is_some_and(|v| !v.is_empty() && v != "0")
}

pub fn census_annotation(fn_start: usize, annotation: &Annotation) {
    let ingredients: Vec<_> = annotation.ingredients.iter().map(|i| i.to_string().replace(['\t', '\n'], " ")).collect();
    eprintln!("RV3_ANN\t{fn_start}\t{}\t{}\t{:?}\t{}\t{}\t{}", annotation.line, annotation.key.place,
        annotation.key.kind, hir_label(annotation.key.hir), annotation.event, ingredients.join(" ; "));
}

/// A fact effect's HIR id and its parents up to the enclosing statement
/// as written (or the body): where `lookup_enclosing` looks for its
/// annotation. Statements a macro expansion makes (`println!`'s block)
/// don't stop the search: the walk annotates the macro call.
pub fn effect_ancestors(tcx: rustc_middle::ty::TyCtxt<'_>, hir: HirId) -> Vec<HirId> {
    let written_stmt = |id: HirId, node: rustc_hir::Node<'_>| matches!(node, rustc_hir::Node::Stmt(_) | rustc_hir::Node::LetStmt(_))
        && !tcx.hir_span(id).from_expansion();
    let mut out = vec![hir];
    if written_stmt(hir, tcx.hir_node(hir)) {
        return out;
    }
    for (parent, node) in tcx.hir_parent_iter(hir) {
        if parent.owner != hir.owner { break; }
        out.push(parent);
        if written_stmt(parent, node) || matches!(node, rustc_hir::Node::Item(_)
            | rustc_hir::Node::ImplItem(_) | rustc_hir::Node::TraitItem(_)) { break; }
    }
    out
}

/// The column a fact place is drawn on: a place behind a reference
/// (`*s`, `*b.0`) is drawn on the reference's column.
pub fn column_of_place(place: &str) -> &str {
    place.trim_start_matches('*')
}

pub fn census_effects(tcx: rustc_middle::ty::TyCtxt<'_>, fn_start: usize, body: &rustc_middle::mir::Body<'_>, facts: &BodyFacts) {
    for (key, line) in fact_effects(body, facts) {
        let ancestors: Vec<_> = effect_ancestors(tcx, key.hir).into_iter().map(hir_label).collect();
        eprintln!("RV3_EFF\t{fn_start}\t{line}\t{}\t{:?}\t{}\t{}", column_of_place(&key.place), key.kind,
            hir_label(key.hir), ancestors.join(","));
    }
}

fn hir_label(hir: HirId) -> String {
    format!("{}:{}", hir.owner.def_id.local_def_index.as_u32(), hir.local_id.as_u32())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustc_hir::{ItemLocalId, OwnerId};
    use rustc_span::def_id::{LocalDefId, CRATE_DEF_INDEX};

    fn hir(local: u32) -> HirId {
        HirId { owner: OwnerId { def_id: LocalDefId { local_def_index: CRATE_DEF_INDEX } }, local_id: ItemLocalId::from_u32(local) }
    }

    fn note(place: &str, local: u32, kind: EffectKind, event: usize) -> Annotation {
        Annotation {
            key: AnnotationKey { place: place.into(), hir: hir(local), kind },
            line: 3, event, ingredients: vec![Ingredient::Macro("println!".into())],
        }
    }

    #[test]
    fn a_fact_effect_finds_its_annotation_by_place_hir_and_kind() {
        let mut store = AnnotationStore::default();
        store.insert(note("s", 7, EffectKind::Lend { mutable: false }, 1));
        // Same expression, another place or another kind: not this clause.
        assert_eq!(store.lookup("t", hir(7), EffectKind::Lend { mutable: false }).count(), 0);
        assert_eq!(store.lookup("s", hir(7), EffectKind::Move).count(), 0);
        assert_eq!(store.lookup("s", hir(8), EffectKind::Lend { mutable: false }).count(), 0);
        assert_eq!(store.lookup("s", hir(7), EffectKind::Lend { mutable: false }).count(), 1);
    }

    #[test]
    fn a_release_without_loan_kind_matches_either_mutability() {
        let mut store = AnnotationStore::default();
        store.insert(note("s", 2, EffectKind::Release { mutable: true }, 1));
        assert_eq!(store.lookup("s", hir(2), EffectKind::Release { mutable: false }).count(), 1);
        assert!(EffectKind::ScopeEnd.same_effect(EffectKind::Drop));
        assert!(!EffectKind::Move.same_effect(EffectKind::Copy));
    }

    #[test]
    fn an_effect_on_a_sub_expression_finds_the_nearest_enclosing_annotation() {
        let mut store = AnnotationStore::default();
        // The walk annotates the call (5); the fact's scope is the
        // receiver (7) inside it, in a statement (2).
        store.insert(note("s", 5, EffectKind::Lend { mutable: false }, 1));
        store.insert(note("s", 2, EffectKind::Lend { mutable: false }, 9));
        let found = store.lookup_enclosing("s", EffectKind::Lend { mutable: false }, [hir(7), hir(5), hir(2)]);
        assert_eq!(found.iter().map(|a| a.event).collect::<Vec<_>>(), vec![1]);
        assert!(store.lookup_enclosing("s", EffectKind::Move, [hir(7), hir(5), hir(2)]).is_empty());
        assert_eq!(column_of_place("*s"), "s");
    }

    #[test]
    fn repeated_events_are_kept_once_and_distinct_events_are_ambiguous() {
        let mut store = AnnotationStore::default();
        store.insert(note("s", 4, EffectKind::Move, 1));
        store.insert(note("s", 4, EffectKind::Move, 1));
        assert_eq!(store.len(), 1);
        store.insert(note("s", 4, EffectKind::Move, 2));
        let key = AnnotationKey { place: "s".into(), hir: hir(4), kind: EffectKind::Move };
        assert_eq!(store.get(&key).len(), 2);
    }
}
