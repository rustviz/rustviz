//! Copy receipts and returned operands, retaining their MIR occurrence and
//! aggregate component. These are explanations on existing model boundaries;
//! they do not introduce a second set of drawing events.
use super::*;
use crate::facts::value_flow::{OperandEffect, ResultDestination, ReturnPart};
use crate::facts::schema::IteratorInput;

/// D22: where an argument goes when a `?` or a `for` the student wrote
/// makes the call. Backticked parts are set in code font.
pub(crate) const TRY_OPERATOR: &str = "the `?` operator";
pub(crate) const FOR_LOOP: &str = "the `for` loop";
/// D58.4: the value a returned `vec![…]` creates, as its elements' owner
/// is named: "element 0 of the `Vec` that `vec!` creates" (never "element
/// 0 of the caller": the caller gets the `Vec`, not its elements).
pub(crate) const VEC_CREATED: &str = "the `Vec` that `vec!` creates";
use rustc_middle::mir::{Const, Location, Operand, PlaceElem, PlaceTy, RETURN_PLACE};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Transfer {
    #[serde(serialize_with = "location")]
    pub at: Location,
    pub row: usize,
    pub leg: String,
    pub producer: Option<String>,
    pub proof: TransportProof,
    #[serde(skip)]
    pub local: Local,
    pub column: String,
    pub source: String,
    pub destination: String,
    pub how: &'static str,
    pub reference: bool,
    pub returned: bool,
    pub source_side: bool,
    pub alternative: bool,
    /// The operand is being staged; this occurrence does not install it in
    /// the final binding yet (D1/G6).
    pub staged: bool,
    /// Source line and column of this occurrence (its producing call, else
    /// the store), when the same transport also happens at another place
    /// on its row and each runs before the next (`s = make(); s = make();`).
    pub occurrence: Option<(usize, usize)>,
    /// D36: the value is an implicit shared reborrow of a whole shared
    /// reference, worded as the copy of it the student wrote (`x = y;`):
    /// y's local.
    #[serde(skip)]
    pub copied_reference: Option<Local>,
}

/// Evidence survives presentation folding. Neither labels nor display rows
/// participate in selecting the operand, producer, component or store.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct TransportProof {
    pub effects: Vec<EffectId>,
    pub read: Option<String>,
    pub producer: Option<String>,
    pub operand: Option<usize>,
    pub source: Option<TransientPlace>,
    pub selected: Option<TransientPlace>,
    pub definitions: Vec<String>,
    pub store: Option<TransientPlace>,
    pub final_at: Option<String>,
    pub argument: Option<usize>,
    pub destination_component: Vec<ReturnPart>,
    /// One of several complete sources: the reaching definitions that
    /// select it (from the read outward), whose path qualifies the receipt.
    #[serde(skip)]
    pub selected_by: Option<Vec<Location>>,
}

/// A type as the student would write it: no inference regions (`'?5`)
/// and no module paths the program didn't spell (`Box<dyn Fn(i32)>`).
fn student_type<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> String {
    let ty = tcx.erase_and_anonymize_regions(ty);
    crate::expr_visitor_utils::without_closure_paths(tcx, ty, rustc_middle::ty::print::with_forced_trimmed_paths!(ty.to_string()))
}

type LabelledPart<'tcx> = (String, String, rustc_middle::ty::Ty<'tcx>, TransportProof);

/// A subvalue of an aggregate, not the aggregate itself. Reuse the value-flow
/// layer's typed component path, including the enum variant and field name.
pub(crate) fn component(root: &str, path: &[ReturnPart]) -> String {
    let mut label = root.to_owned();
    for part in path {
        label = match part {
            ReturnPart::Tuple(i) => format!("field {i} of {label}"),
            ReturnPart::Array(i) => format!("element {i} of {label}"),
            ReturnPart::Field(_, field) => format!("field {field} of {label}"),
            ReturnPart::Variant(variant, _, 1) => format!("the {variant} payload of {label}"),
            ReturnPart::Variant(variant, i, _) => format!("field {i} of the {variant} variant of {label}"),
        };
    }
    label
}

/// The indefinite article a word takes as it is pronounced: "a One",
/// "a Unit", "an Onerous", "an Ok", "an hour". (A compound identifier is
/// read by its first word: "OneMore" begins with "one", /w/.)
pub(crate) fn article(word: &str) -> &'static str {
    let word_end = word.char_indices().skip(1).find(|&(_, c)| c.is_uppercase() || !c.is_alphabetic())
        .map_or(word.len(), |(i, _)| i);
    let first = word[..word_end].to_ascii_lowercase();
    let vowel_sound = match first.as_str() {
        "one" | "once" | "ewe" | "europe" | "european" | "union" | "unique" | "unit" | "united"
        | "uniform" | "unicorn" | "universal" | "universe" | "university" | "use" | "user"
        | "useful" | "usual" | "utility" => false,
        "heir" | "heirloom" | "honest" | "honor" | "honour" | "hour" => true,
        _ => first.starts_with(['a', 'e', 'i', 'o', 'u']),
    };
    if vowel_sound { "an" } else { "a" }
}

/// What an aggregate builds, named as the program writes its constructor
/// (`One(s)` for `use Some as One` is a One value).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Built { Tuple, Array, Named(String) }

impl Built {
    /// "a tuple", "an array", "a One value".
    pub(crate) fn noun(&self) -> String {
        match self {
            Built::Tuple => "a tuple".to_owned(),
            Built::Array => "an array".to_owned(),
            Built::Named(name) => format!("{} {name} value", article(name)),
        }
    }
}

/// One operand a newly built value holds, from the MIR operand and Flow:
/// how it got in (moved, copied, borrowed, a call's result, a constant).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Part {
    /// A binding's value moved in.
    Moved(String),
    /// A copy of a binding's value (or part).
    Copied(String),
    /// What a call returns; `resource` when its type needs drop.
    Returned { callee: String, resource: bool },
    /// A constant, as written.
    Constant(String),
    /// A nested value with no operands of its own (`None`).
    Empty(Built),
    /// Another nameable value: a reference to a place, a conversion.
    Other(String),
    /// A nested aggregate built in place, with its own operands (D21: the
    /// wording names one inner level).
    Nested { built: Built, parts: Vec<Part> },
    /// Flow doesn't name it.
    Unknown,
}

impl Part {
    /// Whether every operand, nested ones included, is named.
    pub(crate) fn named(&self) -> bool {
        match self {
            Part::Unknown => false,
            Part::Nested { parts, .. } => parts.iter().all(Part::named),
            _ => true,
        }
    }

    /// The values it stands for, counting a nested aggregate's operands.
    pub(crate) fn leaves(&self) -> usize {
        match self {
            Part::Nested { parts, .. } => parts.iter().map(Part::leaves).sum(),
            _ => 1,
        }
    }
}

/// A binding initialized with a newly built aggregate: the store, what it
/// builds and its operands, a nested aggregate as its own part (D21).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Construction {
    #[serde(serialize_with = "location")]
    pub at: Location,
    #[serde(skip)]
    pub local: Local,
    pub column: String,
    pub built: Built,
    pub parts: Vec<Part>,
    /// The binding gets one operand of the new value, not the value
    /// (`if let Some(x) = Some(n)`): `parts` are that operand's.
    pub inside: bool,
    /// D42: the operands of a struct or tuple literal that are evaluated
    /// on an earlier row than the store, for fields with a column of their
    /// own (`FieldPrep`).
    pub prepared: Vec<FieldPrep>,
    /// D42: operands moved or copied out of a drawn place into a field
    /// with a column of its own (`..user1` gives `user2.username` the
    /// value of `user1.username`): (the source's column, the field's).
    pub fed: Vec<(String, String)>,
    /// lfE: the field each of `parts` goes into, for a struct or enum
    /// variant built whole (the aggregate's operand order is its fields'
    /// declaration order); empty for a tuple, an array or an operand.
    pub fields: Vec<Option<String>>,
}

/// D42: one operand of a struct or tuple literal a binding gets, evaluated
/// on an earlier row than the store (`username: String::from(..),` above
/// the `};` where `let user1 = User { .. };` stores the value): the field's
/// column, the operand's row (its call's, or a constant's own span) and
/// what it is. The field gets its value at the store, not on that row.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct FieldPrep {
    pub column: String,
    /// The field, as the transfers name a component (`field username of user1`).
    pub destination: String,
    pub row: usize,
    /// The call whose result it is, when it is one.
    #[serde(skip)]
    pub call: Option<Location>,
    pub part: Part,
}

/// The constructors written in a body (not its closures), by expression
/// span: a struct literal's path, a tuple struct or variant constructor
/// called, a unit variant. The name is the path's last segment as
/// resolved by rustc (`Self` names nothing: the type's own name is used).
pub(crate) fn written_constructors(tcx: TyCtxt<'_>, body: &Body<'_>) -> BTreeMap<rustc_span::Span, String> {
    struct V<'tcx> { typeck: &'tcx rustc_middle::ty::TypeckResults<'tcx>, out: BTreeMap<rustc_span::Span, String> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::{def::{DefKind, Res}, ExprKind, QPath};
            let ctor = |q: &QPath<'_>, id| matches!(self.typeck.qpath_res(q, id), Res::Def(DefKind::Ctor(..), _));
            let qpath = match &e.kind {
                ExprKind::Struct(q, ..) => Some(*q),
                ExprKind::Call(callee, _) => match &callee.kind {
                    ExprKind::Path(q) if ctor(q, callee.hir_id) => Some(q),
                    _ => None,
                },
                ExprKind::Path(q) if ctor(q, e.hir_id) => Some(q),
                _ => None,
            };
            let segment = qpath.and_then(|q| match q {
                QPath::Resolved(_, path) => path.segments.last().map(|s| s.ident),
                QPath::TypeRelative(_, segment) => Some(segment.ident),
            });
            if let Some(ident) = segment.filter(|i| i.name != rustc_span::symbol::kw::SelfUpper && !e.span.from_expansion()) {
                self.out.insert(e.span, ident.to_string());
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let Some(def_id) = body.source.def_id().as_local() else { return BTreeMap::new() };
    let Some(hir) = tcx.hir_maybe_body_owned_by(def_id) else { return BTreeMap::new() };
    let mut v = V { typeck: tcx.typeck(def_id), out: BTreeMap::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, hir);
    v.out
}

/// What the aggregate at `at` builds, with its written constructor name.
pub(crate) fn built_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, written: &BTreeMap<rustc_span::Span, String>, at: Location) -> Option<Built> {
    let StatementKind::Assign(a) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let Rvalue::Aggregate(kind, _) = &a.1 else { return None };
    use rustc_middle::mir::AggregateKind;
    Some(match **kind {
        AggregateKind::Tuple => Built::Tuple,
        AggregateKind::Array(_) => Built::Array,
        AggregateKind::Adt(def, variant, ..) => Built::Named(written.get(&body.source_info(at).span).cloned()
            .unwrap_or_else(|| tcx.adt_def(def).variant(variant).name.to_string())),
        _ => return None,
    })
}

struct Labels<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    facts: &'a BodyFacts,
    flow: &'a ModelFlow<'a, 'tcx>,
    /// Where a temporary's source is named: the displayed bindings, without
    /// the desugared continuation bindings (named through what they hold).
    stop: BTreeSet<Local>,
    /// How the source spells its borrows (D36's implicit copies).
    spelling: crate::facts::borrow_spelling::BorrowSpelling<'tcx>,
}

impl<'tcx> Labels<'_, 'tcx> {
    fn proof(&self, op: &Operand<'tcx>, at: Location) -> TransportProof {
        let mut proof = TransportProof { read: Some(format!("{at:?}")), source: op.place().map(|p| TransientPlace::new(self.tcx, p)), ..Default::default() };
        if let Some(p) = op.place() {
            let value = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop));
            if let Some(v) = value.definite() {
                proof.producer = v.origin.call().map(|at| format!("{at:?}"));
                proof.definitions = v.via.iter().map(|at| format!("{at:?}")).collect();
                proof.selected = self.selected(&v.origin).map(|p| TransientPlace::new(self.tcx, p));
            }
        }
        proof
    }
    fn call(&self, at: Location) -> Option<String> {
        let TerminatorKind::Call { func, args, fn_span, .. } = &self.body[at.block].terminator().kind else { return None };
        if occurrence_protocol(self.tcx, self.body, at) == Some("closure-call") {
            let receiver = args.first()?.node.place()?;
            let receiver = if receiver.ty(self.body, self.tcx).ty.is_ref() {
                let traced = self.flow.flow.place_of(self.tcx.mk_place_deref(receiver), at, crate::facts::flow::Stop::At(&self.stop));
                let crate::facts::flow::Origin::Place(p) = traced.definite()?.origin else { return None }; p
            } else { receiver };
            // (The closure a call dispatches on is the one the student
            // called, also when MIR first moved it into a temporary.)
            let name = self.place(receiver, at, BTreeSet::new())?;
            let name = name.strip_prefix("the value previously taken from ").map_or_else(|| name.clone(), str::to_owned);
            return Some(format!("{name}()"));
        }
        if occurrence_protocol(self.tcx, self.body, at).is_some() { return None; }
        if fn_span.from_expansion() { return callee_name(self.tcx, func, *fn_span); }
        // (D19: an operator the student wrote is its expression, never the
        // trait's method.)
        if let Some(phrase) = operator_phrase_at(self.tcx, self.body, at) { return Some(phrase); }
        if let Some((def, _)) = func.const_fn_def() { return Some(format!("{}()", self.tcx.item_name(def))); }
        let value = self.flow.flow.value(func.place()?, at, crate::facts::flow::Stop::At(&self.stop));
        let crate::facts::flow::Origin::Place(source) = value.definite()?.origin else { return None };
        Some(format!("{}()", self.place(source, at, BTreeSet::new())?))
    }
    /// D17: a call's result, named by its callee as written (`String::from`,
    /// `s.clone`, `f` for a closure's call); D19: an operator's by its
    /// expression ("`a + b`", `written_callee_at`). Only a call with
    /// neither falls back to its method's name (`call`).
    fn returned_by(&self, at: Location) -> Option<String> {
        let callee = self.call(at)?;
        Some(written_callee_at(self.tcx, self.body, at).unwrap_or(callee))
    }
    /// Describe the selected operands of a newly constructed value. Reaching
    /// definitions and selection are exclusively Flow's job; this only
    /// composes its aggregate origin into teaching labels at the final store.
    fn parts(&self, op: &Operand<'tcx>, at: Location, destination: &str,
        seen: &mut BTreeSet<Location>) -> Vec<LabelledPart<'tcx>> {
        if let Some(label) = self.operand(op, at, &BTreeSet::new()) {
            return vec![(label, destination.to_owned(), op.ty(self.body, self.tcx), self.proof(op, at))];
        }
        let Some(p) = op.place() else { return Vec::new() };
        let value = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop));
        if let Some(v) = value.definite() {
            return self.built(v, destination, seen);
        }
        // A value selected at a join: Flow's complete alternatives, each
        // with the reaching definitions that select it. Every alternative
        // must be named, or none is (an incomplete list would mislead).
        let Some(alternatives) = value.complete().filter(|a| a.len() > 1) else { return Vec::new() };
        // In the order the program states them.
        let mut alternatives: Vec<_> = alternatives.iter().collect();
        alternatives.sort_by_key(|a| a.via.last().map(|&at| self.body.source_info(at).span.source_callsite().lo()));
        let mut result = Vec::new();
        for alternative in alternatives {
            let mut parts = match &alternative.origin {
                crate::facts::flow::Origin::New { what: "aggregate", .. } => self.built(alternative, destination, seen),
                _ => self.origin(p, alternative.clone(), at, BTreeSet::from([p.local])).map(|label| {
                    let mut proof = TransportProof { read: Some(format!("{at:?}")), source: Some(TransientPlace::new(self.tcx, p)), ..Default::default() };
                    proof.definitions = alternative.via.iter().map(|at| format!("{at:?}")).collect();
                    proof.selected = self.selected(&alternative.origin).map(|p| TransientPlace::new(self.tcx, p));
                    vec![(label, destination.to_owned(), op.ty(self.body, self.tcx), proof)]
                }).unwrap_or_default(),
            };
            if parts.is_empty() { return Vec::new(); }
            for (_, _, _, proof) in &mut parts {
                if proof.selected_by.is_none() { proof.selected_by = Some(alternative.via.clone()); }
            }
            result.extend(parts);
        }
        result
    }

    /// A newly constructed aggregate's parts, at their component paths.
    fn built(&self, value: &crate::facts::flow::Traced<'tcx>, destination: &str, seen: &mut BTreeSet<Location>) -> Vec<LabelledPart<'tcx>> {
        let crate::facts::flow::Origin::New { at: built, what: "aggregate" } = value.origin else { return Vec::new() };
        if !seen.insert(built) { return Vec::new(); }
        let result = self.aggregate(built, destination, seen);
        seen.remove(&built);
        result
    }

    /// The place an origin selects out of a binding or a call's result.
    fn selected(&self, origin: &crate::facts::flow::Origin<'tcx>) -> Option<Place<'tcx>> {
        match origin {
            crate::facts::flow::Origin::Place(p) | crate::facts::flow::Origin::Temporary(p) => Some(*p),
            crate::facts::flow::Origin::CallResult { call, projection } => match &self.body[call.block].terminator().kind {
                TerminatorKind::Call { destination, .. } => Some(destination.project_deeper(projection, self.tcx)),
                _ => None,
            },
            _ => None,
        }
    }

    fn aggregate(&self, at: Location, destination: &str, seen: &mut BTreeSet<Location>)
        -> Vec<LabelledPart<'tcx>> {
        let Some(StatementKind::Assign(a)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return Vec::new() };
        let Rvalue::Aggregate(kind, ops) = &a.1 else { return Vec::new() };
        let mut result = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            let Some(part) = self.aggregate_part(kind, i) else { continue };
            let mut parts = self.parts(op, at, &component(destination, std::slice::from_ref(&part)), seen);
            for (_, _, _, proof) in &mut parts {
                proof.operand.get_or_insert(i);
                proof.destination_component.insert(0, part.clone());
            }
            result.extend(parts);
        }
        result
    }

    /// The typed component operand `i` of an aggregate fills.
    fn aggregate_part(&self, kind: &rustc_middle::mir::AggregateKind<'tcx>, i: usize) -> Option<ReturnPart> {
        use rustc_middle::mir::AggregateKind;
        Some(match *kind {
            AggregateKind::Array(_) => ReturnPart::Array(i),
            AggregateKind::Tuple => ReturnPart::Tuple(i),
            AggregateKind::Adt(def, variant, _, _, active) => {
                let adt = self.tcx.adt_def(def);
                let v = adt.variant(variant);
                let field = active.unwrap_or_else(|| i.into());
                if adt.is_enum() { ReturnPart::Variant(v.name.to_string(), field.index(), v.fields.len()) }
                else { ReturnPart::Field(v.name.to_string(), v.fields[field].name.to_string()) }
            }
            _ => return None,
        })
    }

    /// The call at `call` as a receipt names it (D17): a path-qualified
    /// callee as written (`String::from`), else `number()`, `f()`.
    fn written_call(&self, call: Location) -> Option<String> {
        let TerminatorKind::Call { func, fn_span, args, .. } = &self.body[call.block].terminator().kind else { return None };
        // (A closure written where it is called, `(|| 7)()`: its definition
        // lies inside the call, and no binding names it.)
        let inline = || {
            let receiver = args.first()?.node.ty(self.body, self.tcx).peel_refs();
            let rustc_middle::ty::Closure(def, _) = receiver.kind() else { return None };
            fn_span.contains(self.tcx.def_span(*def)).then(|| "the inline closure call".to_owned())
        };
        // (A closure called by value, `FnOnce`, is moved into the call
        // through a temporary: name the binding Flow finds it came from.)
        if occurrence_protocol(self.tcx, self.body, call) == Some("closure-call") {
            use crate::facts::flow::{Origin, Stop};
            let receiver = args.first()?.node.place()?;
            let traced = if receiver.ty(self.body, self.tcx).ty.is_ref() {
                self.flow.flow.place_of(self.tcx.mk_place_deref(receiver), call, Stop::At(&self.stop))
            } else { self.flow.flow.value(receiver, call, Stop::At(&self.stop)) };
            return match traced.definite().map(|t| &t.origin) {
                Some(Origin::Place(p)) if self.stop.contains(&p.local) => Some(format!("{}()", self.place(*p, call, BTreeSet::new())?)),
                _ => inline(),
            };
        }
        let callee = self.call(call)?;
        Some(func.const_fn_def().filter(|_| occurrence_protocol(self.tcx, self.body, call).is_none())
            .and_then(|_| callee_name(self.tcx, func, *fn_span)).filter(|name| name.contains("::")).unwrap_or(callee))
    }

    /// A constant operand as written (`2`, `"a"`), else as MIR prints it.
    /// D42: `FieldPrep`s of the struct or tuple literal built at `built`
    /// and stored in `place`.
    fn field_preps(&self, place: Place<'tcx>, built: Location) -> (Vec<FieldPrep>, Vec<(String, String)>) {
        let tcx = self.tcx;
        let Some(StatementKind::Assign(a)) = self.body[built.block].statements.get(built.statement_index).map(|s| &s.kind) else { return Default::default() };
        let Rvalue::Aggregate(kind, ops) = &a.1 else { return Default::default() };
        let plain = match &**kind {
            rustc_middle::mir::AggregateKind::Tuple => true,
            rustc_middle::mir::AggregateKind::Adt(def, _, _, _, None) => tcx.adt_def(*def).is_struct(),
            _ => false,
        };
        if !plain { return Default::default(); }
        let line = |sp: rustc_span::Span| tcx.sess.source_map().lookup_char_pos(sp.source_callsite().lo()).line;
        // (The store takes effect on its expression's last row, rows' rule 2.)
        let store_row = tcx.sess.source_map().lookup_char_pos(self.body.source_info(built).span.source_callsite().hi()).line;
        let Some(name) = self.place(place, built, BTreeSet::new()) else { return Default::default() };
        let mut fed = Vec::new();
        let prepared = ops.iter_enumerated().filter_map(|(f, op)| {
            let field = tcx.mk_place_field(place, f, op.ty(self.body, tcx));
            let column = column_of_place(tcx, self.facts, field)?;
            if let Operand::Move(p) | Operand::Copy(p) = op {
                if self.stop.contains(&p.local) {
                    if let Some(source) = column_of_place(tcx, self.facts, *p) { fed.push((source, column.clone())); }
                }
            }
            let (row, call, part) = match op {
                Operand::Constant(c) if !c.span.from_expansion() => (line(c.span), None, Part::Constant(self.literal(c)?)),
                Operand::Move(p) | Operand::Copy(p) if !self.stop.contains(&p.local) => {
                    let value = self.flow.flow.value(*p, built, crate::facts::flow::Stop::At(&self.stop));
                    let Some(traced) = value.definite() else {
                        // (A value whose flow isn't followed, through a macro's
                        // tuple, `width: dbg!(30 * scale),`: the operand, a
                        // temporary MIR assigns once, gets it on that
                        // assignment's row; what it is isn't said.)
                        let temp = p.projection.is_empty() && !self.facts.bindings.locals.contains_key(&p.local);
                        let stores: Vec<rustc_span::Span> = self.body.basic_blocks.iter().flat_map(|d| &d.statements)
                            .filter_map(|st| match &st.kind { StatementKind::Assign(a) if a.0.local == p.local => Some(st.source_info.span), _ => None })
                            .collect();
                        let [span] = stores.as_slice() else { return None };
                        if !temp { return None; }
                        let label = self.aggregate_part(kind, f.as_usize())?;
                        let row = line(*span);
                        return (row < store_row).then(|| FieldPrep { column, destination: component(&name, &[label]), row, call: None, part: Part::Unknown });
                    };
                    match &traced.origin {
                        crate::facts::flow::Origin::CallResult { call, projection } if projection.is_empty() => {
                            let callee = self.written_call(*call)?;
                            let resource = op.ty(self.body, tcx).needs_drop(tcx, self.body.typing_env(tcx));
                            (line(self.body.source_info(*call).span), Some(*call), Part::Returned { callee, resource })
                        }
                        // (A value computed for it, `width: dbg!(30 * scale),`.)
                        crate::facts::flow::Origin::New { at, .. } => (line(self.body.source_info(*at).span), None, Part::Unknown),
                        _ => return None,
                    }
                }
                _ => return None,
            };
            let label = self.aggregate_part(kind, f.as_usize())?;
            (row < store_row).then(|| FieldPrep { column, destination: component(&name, &[label]), row, call, part })
        }).collect();
        (prepared, fed)
    }

    fn literal(&self, c: &rustc_middle::mir::ConstOperand<'tcx>) -> Option<String> {
        (!c.span.from_expansion()).then(|| self.tcx.sess.source_map().span_to_snippet(c.span).ok()).flatten()
            .or_else(|| self.constant(c))
    }

    /// The operands the aggregate built at `at` holds, in order; a nested
    /// aggregate's operands stand in its place (it owns them).
    fn construction_parts(&self, at: Location, seen: &mut BTreeSet<Location>) -> Vec<Part> {
        let Some(StatementKind::Assign(a)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return vec![Part::Unknown] };
        let Rvalue::Aggregate(_, ops) = &a.1 else { return vec![Part::Unknown] };
        ops.iter().flat_map(|op| self.construction_part(op, at, seen)).collect()
    }

    /// One aggregate operand: a binding's value moved or copied in (Flow
    /// follows MIR's operand temporaries back to it), a call's result, a
    /// constant, or a nested aggregate's own operands.
    fn construction_part(&self, op: &Operand<'tcx>, at: Location, seen: &mut BTreeSet<Location>) -> Vec<Part> {
        use crate::facts::flow::Origin;
        let tcx = self.tcx;
        let ty = op.ty(self.body, tcx);
        let copy = tcx.type_is_copy_modulo_regions(self.body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty));
        let held = |name: String, copied: bool| if copied || copy { Part::Copied(name) } else { Part::Moved(name) };
        let p = match op {
            Operand::Constant(c) => return vec![self.literal(c).map_or(Part::Unknown, Part::Constant)],
            Operand::Copy(p) | Operand::Move(p) => *p,
            _ => return vec![Part::Unknown],
        };
        if self.stop.contains(&p.local) {
            return vec![self.place(p, at, BTreeSet::new()).map_or(Part::Unknown, |name| held(name, matches!(op, Operand::Copy(_))))];
        }
        let value = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop));
        let Some(v) = value.definite() else { return vec![Part::Unknown] };
        match &v.origin {
            Origin::New { at: inner, what: "aggregate" } => {
                if !seen.insert(*inner) { return vec![Part::Unknown]; }
                let parts = self.construction_parts(*inner, seen);
                seen.remove(inner);
                let written = written_constructors(tcx, self.body);
                let built = built_at(tcx, self.body, &written, *inner);
                // (D21: a nested aggregate is its own value, holding its
                // operands; one we can't name stands for them.)
                if !parts.is_empty() {
                    return match built { Some(built) => vec![Part::Nested { built, parts }], None => parts };
                }
                vec![built.map_or(Part::Unknown, Part::Empty)]
            }
            Origin::Place(source) if self.stop.contains(&source.local) =>
                vec![self.place(*source, at, BTreeSet::new()).map_or(Part::Unknown, |name| held(name, v.copied))],
            Origin::CallResult { call, projection } if projection.is_empty()
                && occurrence_protocol(tcx, self.body, *call).is_none_or(|p| p == "closure-call")
                && matches!(&self.body[call.block].terminator().kind, TerminatorKind::Call { fn_span, .. } if !fn_span.from_expansion()) =>
                vec![self.written_call(*call).map_or(Part::Unknown, |callee| Part::Returned { callee, resource: ty.needs_drop(tcx, self.body.typing_env(tcx)) })],
            Origin::Constant { at: defined } => match self.body[defined.block].statements.get(defined.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => match &a.1 {
                    Rvalue::Use(Operand::Constant(c)) => vec![self.literal(c).map_or(Part::Unknown, Part::Constant)],
                    _ => vec![Part::Unknown],
                },
                _ => vec![Part::Unknown],
            },
            _ => vec![self.origin(p, v.clone(), at, BTreeSet::from([p.local])).map_or(Part::Unknown, Part::Other)],
        }
    }

    /// The library's list-form vec! conversion preserves the initialized
    /// array's elements. Find that array by its instantiated type, then ask
    /// Flow for its reaching construction. No macro spelling or row joins.
    fn vector_parts(&self, call: Location, destination: &str) -> Vec<LabelledPart<'tcx>> {
        let TerminatorKind::Call { func, args, .. } = &self.body[call.block].terminator().kind else { return Vec::new() };
        let Some((def, _)) = func.const_fn_def() else { return Vec::new() };
        if !self.tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), def) { return Vec::new(); }
        let Some(input) = args.first().and_then(|a| a.node.place()) else { return Vec::new() };
        let mut work = vec![(input, Vec::new())];
        let mut arrays = Vec::new();
        while let Some((p, mut seen)) = work.pop() {
            let ty = p.ty(self.body, self.tcx).ty;
            if seen.contains(&ty) { continue; }
            seen.push(ty);
            match ty.kind() {
                rustc_middle::ty::Array(..) => arrays.push(p),
                _ if ty.is_box() => work.push((self.tcx.mk_place_deref(p), seen)),
                rustc_middle::ty::Adt(adt, args) if !adt.is_enum() => {
                    for (i, field) in adt.non_enum_variant().fields.iter_enumerated() {
                        work.push((p.project_deeper(&[ProjectionElem::Field(i, field.ty(self.tcx, args))], self.tcx), seen.clone()));
                    }
                }
                _ => {}
            }
        }
        let [array] = arrays.as_slice() else { return Vec::new() };
        let value = self.flow.flow.value(*array, call, crate::facts::flow::Stop::At(&self.stop));
        let Some(crate::facts::flow::Traced { origin: crate::facts::flow::Origin::New { at, what: "aggregate" }, .. }) = value.definite() else { return Vec::new() };
        self.aggregate(*at, destination, &mut BTreeSet::new())
    }

    fn constant(&self, c: &rustc_middle::mir::ConstOperand<'tcx>) -> Option<String> {
        match c.const_ {
            Const::Unevaluated(c, _) if matches!(self.tcx.def_kind(c.def), rustc_hir::def::DefKind::Const { .. } | rustc_hir::def::DefKind::AssocConst { .. }) =>
                Some(self.tcx.def_path_str(c.def)),
            _ if c.const_.ty() == self.tcx.types.usize =>
                c.const_.try_eval_bits(self.tcx, self.body.typing_env(self.tcx)).map(|n| n.to_string()),
            _ if c.const_.ty().is_integral() || c.const_.ty().is_bool() || c.const_.ty().is_char() => {
                let mir = c.const_.to_string();
                Some(self.literal_as_written(c.span, &mir).unwrap_or(mir))
            }
            // (bkfix 17, Book m_06: a float literal, `6.4`, as written, when
            // the written text is the constant's own value; MIR prints
            // `6.4000000000000004f64`.)
            _ if c.const_.ty().is_floating_point() => self.float_as_written(c),
            _ => None,
        }
    }

    fn float_as_written(&self, c: &rustc_middle::mir::ConstOperand<'tcx>) -> Option<String> {
        if c.span.from_expansion() { return None; }
        let ty = c.const_.ty();
        let bits = c.const_.try_eval_bits(self.tcx, self.body.typing_env(self.tcx))?;
        let value = if ty == self.tcx.types.f32 { f64::from(f32::from_bits(u32::try_from(bits).ok()?)) }
            else if ty == self.tcx.types.f64 { f64::from_bits(u64::try_from(bits).ok()?) } else { return None };
        let written = self.tcx.sess.source_map().span_to_snippet(c.span).ok()?;
        let written = written.trim();
        let number: String = written.trim_end_matches("f32").trim_end_matches("f64").trim_end_matches('_').chars().filter(|c| *c != '_').collect();
        let parsed = if ty == self.tcx.types.f32 { f64::from(number.parse::<f32>().ok()?) } else { number.parse::<f64>().ok()? };
        (parsed.to_bits() == value.to_bits() && written.len() <= 24).then(|| written.to_owned())
    }

    /// A numeric literal as the source writes it (`1`, `5u8`, `-3`), not as
    /// MIR prints it (`1_i32`): the span's text, when it is that same number.
    fn literal_as_written(&self, span: rustc_span::Span, mir: &str) -> Option<String> {
        if span.from_expansion() { return None; }
        let written = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        let written = written.trim();
        let digits = |text: &str| -> String { text.chars().filter(|c| *c != '_').take_while(|c| c.is_ascii_digit() || *c == '-').collect() };
        let number = digits(written);
        let plain = !written.is_empty() && written.len() <= 24
            && written.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && number.chars().any(|c| c.is_ascii_digit()) && !written.starts_with("0x") && !written.starts_with("0b") && !written.starts_with("0o");
        (plain && number == digits(mir)).then(|| written.to_owned())
    }

    fn operand(&self, op: &Operand<'tcx>, at: Location, seen: &BTreeSet<Local>) -> Option<String> {
        match op {
            Operand::Copy(p) | Operand::Move(p) => self.place(*p, at, seen.clone()),
            Operand::Constant(c) => self.constant(c),
            _ => None,
        }
    }

    fn place(&self, p: Place<'tcx>, at: Location, mut seen: BTreeSet<Local>) -> Option<String> {
        let tcx = self.tcx;
        if let Some(name) = self.facts.bindings.locals.get(&p.local)
            .filter(|_| !self.facts.value_flow.continuation_bindings.contains(&p.local)) {
            return self.project(name.clone(), self.body.local_decls[p.local].ty, p.projection, at, &seen);
        }
        if !seen.insert(p.local) { return None; }
        // A source-level static has a MIR address local, not a user local.
        if let rustc_middle::mir::LocalInfo::StaticRef { def_id, .. } = self.body.local_decls[p.local].local_info() {
            if let [ProjectionElem::Deref, rest @ ..] = p.projection.as_slice() {
                let ty = self.body.local_decls[p.local].ty.builtin_deref(true)?;
                return self.project(tcx.def_path_str(*def_id), ty, rest, at, &seen);
            }
        }
        // A temporary: its one definite source on every path here, from the
        // value-flow service. Alternatives or an unknown source name nothing.
        let traced = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
        self.origin(p, traced, at, seen)
    }

    /// The place a reborrow `&mut *t` of a compiler temporary's reference
    /// denotes: the place that reference was taken of, by the value-flow
    /// service (`unsafe { &mut GRID[1][0] }` as a function's result
    /// reborrows `_3 = &mut (*_4)[_5][_7]` three times), cx-rv3-lfC.
    fn reborrowed(&self, p: Place<'tcx>, at: Location) -> Option<String> {
        if self.facts.bindings.locals.contains_key(&p.local) || p.projection.first() != Some(&ProjectionElem::Deref) { return None; }
        let traced = self.flow.flow.place_of(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
        // (Named where the first of those borrows was taken: its index
        // temporaries' storage can be dead by the reborrow, as W1 names a
        // referent where it was issued.)
        let issued = traced.through.first().copied().unwrap_or(at);
        match traced.origin {
            crate::facts::flow::Origin::Place(q) | crate::facts::flow::Origin::Temporary(q) if q.local != p.local => self.place(q, issued, BTreeSet::from([p.local])),
            _ => None,
        }
    }

    /// What the temporary place `p` holds at `at`, as a value: a binding's
    /// value is moved or copied out of it, a call's result is that result.
    fn contents(&self, p: Place<'tcx>, at: Location) -> Option<String> {
        let traced = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
        if let crate::facts::flow::Origin::Place(source) = traced.origin {
            if self.facts.bindings.locals.contains_key(&source.local) {
                let name = self.place(source, at, BTreeSet::new())?;
                return Some(if traced.copied { format!("a copy of {name}'s value") } else { format!("the value moved out of {name}") });
            }
        }
        if !matches!(traced.origin, crate::facts::flow::Origin::CallResult { .. }) { return None; }
        self.origin(p, traced, at, BTreeSet::from([p.local]))
    }

    /// Name one traced source of the temporary `p` read at `at`.
    fn origin(&self, p: Place<'tcx>, traced: crate::facts::flow::Traced<'tcx>, at: Location, seen: BTreeSet<Local>) -> Option<String> {
        let tcx = self.tcx;
        match traced.origin {
            crate::facts::flow::Origin::Place(source) if source.local != p.local => {
                let name = self.place(source, at, seen)?;
                // The named slot can already have been overwritten by the
                // time this staging temporary is installed (tuple swap).
                let transported = traced.via.iter().any(|defined| matches!(
                    self.body[defined.block].statements.get(defined.statement_index).map(|s| &s.kind),
                    Some(StatementKind::Assign(a)) if matches!(&a.1, Rvalue::Use(Operand::Move(p) | Operand::Copy(p))
                        if p.local == source.local && source.projection.starts_with(p.projection.as_slice()))));
                Some(if transported { format!("the value previously taken from {name}") } else { name })
            }
            crate::facts::flow::Origin::Constant { at: defined } => match &self.body[defined.block].statements.get(defined.statement_index)?.kind {
                StatementKind::Assign(a) => match &a.1 {
                    Rvalue::Use(op @ Operand::Constant(_)) => self.operand(op, defined, &seen),
                    _ => None,
                },
                _ => None,
            },
            crate::facts::flow::Origin::CallResult { call: call_at, projection } => {
                let TerminatorKind::Call { func, args, destination, .. } = &self.body[call_at.block].terminator().kind else { return None };
                // Index::index returns a reference to the indexed expression.
                if call_protocol(tcx, func) == Some("index") && std_impl(tcx, self.body, func) {
                    let reference = projection.is_empty();
                    let rest = match projection.as_slice() { [] => &[][..], [ProjectionElem::Deref, rest @ ..] => rest, _ => return None };
                    let base = self.place(tcx.mk_place_deref(args.first()?.node.place()?), call_at, seen.clone())?;
                    let index = self.operand(&args.get(1)?.node, call_at, &seen)?;
                    let elem_ty = destination.ty(self.body, tcx).ty.builtin_deref(true)?;
                    let label = self.project(format!("{base}[{index}]"), elem_ty, rest, at, &seen)?;
                    return Some(if reference { format!("a {} reference to {label}",
                        if destination.ty(self.body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mutable" } else { "shared" }) }
                        else { label });
                }
                // Try::branch's Continue payload is precisely the successful
                // Result/Option payload. No inference through arbitrary calls.
                if func.const_fn_def().is_some_and(|(id, _)| Some(id) == tcx.lang_items().branch_fn()) {
                    let [ProjectionElem::Downcast(_, variant), ProjectionElem::Field(field, ty), rest @ ..] = projection.as_slice() else { return None };
                    let adt = destination.ty(self.body, tcx).ty.ty_adt_def()?;
                    if Some(adt.variant(*variant).def_id) != tcx.lang_items().cf_continue_variant() || field.index() != 0 { return None; }
                    let arg = &args.first()?.node;
                    let arg_adt = arg.ty(self.body, tcx).ty_adt_def()?;
                    let variant = if tcx.is_diagnostic_item(rustc_span::sym::Result, arg_adt.did()) { "Ok" }
                        else if tcx.is_diagnostic_item(rustc_span::sym::Option, arg_adt.did()) { "Some" } else { return None };
                    let input = self.operand(arg, call_at, &seen)?;
                    return self.project(format!("the {variant} payload of {input} on the successful `?` path"), *ty, rest, at, &seen);
                }
                if occurrence_protocol(tcx, self.body, call_at).is_some() { return None; }
                // The call occurrence and item come from MIR. Do not infer
                // provenance from a source snippet's spelling of the call.
                let callee = self.returned_by(call_at)?;
                self.project(crate::facts::draw_model::result_label(&callee), destination.ty(self.body, tcx).ty, &projection, at, &seen)
            }
            crate::facts::flow::Origin::Borrow { at: issued, mutable, referent } => {
                let place = match *referent {
                    crate::facts::flow::Origin::Place(place) | crate::facts::flow::Origin::Temporary(place) => match self.box_coercion(place, issued, at, &seen) {
                        Some(inside) => inside,
                        None => self.place(place, at, seen)?,
                    },
                    crate::facts::flow::Origin::CallResult { call, projection } => {
                        let TerminatorKind::Call { destination, .. } = &self.body[call.block].terminator().kind else { return None };
                        let callee = self.returned_by(call)?;
                        self.project(crate::facts::draw_model::result_label(&callee), destination.ty(self.body, tcx).ty, &projection, at, &seen)?
                    }
                    _ => return None,
                };
                Some(format!("a {} reference to {place}", if mutable { "mutable" } else { "shared" }))
            }
            crate::facts::flow::Origin::New { at: built, what: "cast" } => {
                let StatementKind::Assign(a) = &self.body[built.block].statements.get(built.statement_index)?.kind else { return None };
                let Rvalue::Cast(_, op, ty) = &a.1 else { return None };
                let input = self.operand(op, built, &seen)?;
                Some(format!("the value obtained by converting {input} to {}", student_type(tcx, *ty)))
            }
            _ => None,
        }
    }

    /// #2025: the borrow a deref coercion makes of a Box's contents, `cur =
    /// next` for `next: &Box<List>` and `cur: &List` (MIR `&(*(*next))`),
    /// which the source doesn't write: "the `List` inside next's Box", not
    /// `**next`. `None` for a borrow the source writes (`&**next`) or of
    /// anything but a whole Box's contents.
    fn box_coercion(&self, place: Place<'tcx>, issued: Location, at: Location, seen: &BTreeSet<Local>) -> Option<String> {
        let tcx = self.tcx;
        let StatementKind::Assign(a) = &self.body[issued.block].statements.get(issued.statement_index)?.kind else { return None };
        if !matches!(&a.1, Rvalue::Ref(_, _, borrowed) if *borrowed == place) || self.spelling.is_written(tcx, self.body, issued) { return None; }
        let (ProjectionElem::Deref, rest) = place.projection.split_last()? else { return None };
        let boxed = Place { local: place.local, projection: tcx.mk_place_elems(rest) };
        if !boxed.ty(self.body, tcx).ty.is_box() { return None; }
        let contents = student_type(tcx, place.ty(self.body, tcx).ty);
        // (Through a reference to the Box, `next: &Box<List>`, it is the Box
        // next refers to: "next's Box". Held directly, it is the Box itself.)
        let owner = match rest.split_last() {
            Some((ProjectionElem::Deref, inner)) => {
                let pointer = Place { local: place.local, projection: tcx.mk_place_elems(inner) };
                if !pointer.ty(self.body, tcx).ty.is_ref() { return None; }
                format!("{}'s Box", self.place(pointer, at, seen.clone())?)
            }
            _ => self.place(boxed, at, seen.clone())?,
        };
        Some(format!("the `{contents}` inside {owner}"))
    }

    fn project(&self, mut label: String, root_ty: rustc_middle::ty::Ty<'tcx>, projection: &[PlaceElem<'tcx>],
        at: Location, seen: &BTreeSet<Local>) -> Option<String> {
        let mut ty = PlaceTy::from_ty(root_ty);
        let mut variant = None;
        // (#2025: a field reached through references or Boxes as the student
        // writes it, `n.next` for `n: &mut Box<Node>`, never MIR's
        // `(*(*n)).next`: `*n.next` would dereference the field.)
        let implicit = crate::facts::places::auto_derefs(self.tcx, root_ty, projection, true);
        // (agg1: once the label is words, "field e of the Some payload of
        // w", a further field or index is words too: `.part` appended would
        // read as w's field, "… of w.part".)
        let worded = |l: &str| l.starts_with("the ") || l.starts_with("field ") || l.starts_with("element ");
        let mut prose = worded(&label);
        for (i, &elem) in projection.iter().enumerate() {
            let base = ty;
            ty = base.projection_ty(self.tcx, elem);
            prose = prose || worded(&label);
            label = match elem {
                ProjectionElem::Deref if implicit[i] => continue,
                ProjectionElem::Deref => format!("(*{label})"),
                ProjectionElem::Downcast(_, v) => { variant = Some(v); continue; }
                ProjectionElem::Field(field, _) => {
                    if let Some(v) = variant.take() {
                        let v = base.ty.ty_adt_def()?.variant(v);
                        prose = true;
                        if v.fields.len() == 1 { format!("the {} payload of {label}", v.name) }
                        else { format!("field {} of the {} variant of {label}", v.fields[field].name, v.name) }
                    } else {
                        let field = base.ty.ty_adt_def().map(|a| a.non_enum_variant().fields[field].name.to_string())
                            .unwrap_or_else(|| field.index().to_string());
                        if prose { format!("field {field} of {label}") } else { format!("{label}.{field}") }
                    }
                }
                // (A call's result, "the value returned by v.get", isn't
                // indexed as written: `v.get[0]` would read as code.)
                ProjectionElem::Index(local) if prose =>
                    format!("element {} of {label}", self.place(Place::from(local), at, seen.clone())?),
                ProjectionElem::Index(local) => format!("{label}[{}]", self.place(Place::from(local), at, seen.clone())?),
                ProjectionElem::ConstantIndex { offset, from_end: false, .. } if prose => format!("element {offset} of {label}"),
                ProjectionElem::ConstantIndex { offset, from_end: false, .. } => format!("{label}[{offset}]"),
                ProjectionElem::ConstantIndex { offset, from_end: true, .. } => crate::facts::places::from_end_element(offset, &label),
                ProjectionElem::Subslice { from, to, from_end } => if from_end {
                    format!("the subslice of {label} excluding {from} leading and {to} trailing elements")
                } else { format!("{label}[{from}..{to}]") },
                _ => return None,
            };
        }
        if variant.is_some() { return None; }
        Some(label)
    }
}

pub(crate) fn collect<'a, 'tcx>(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, facts: &'a BodyFacts, flow: &'a ModelFlow<'a, 'tcx>) -> Vec<Transfer> {
    let stop = facts.bindings.locals.keys().copied().filter(|l| !facts.value_flow.continuation_bindings.contains(l)).collect();
    let labels = Labels { tcx, body, facts, flow, stop, spelling: crate::facts::borrow_spelling::BorrowSpelling::collect(tcx, body.source.def_id().expect_local()) };
    let mut out = Vec::new();
    // Use the same value-flow graph that assigns operands to calls. Unlike
    // operator/condition reads, copies into bindings and returns keep clauses.
    for (read, destinations) in &facts.value_flow.transfers {
        let (source, how) = match &read.effect {
            OperandEffect::Copy(s) => (s, "copy"),
            OperandEffect::Move(s) => (s, "move"),
            OperandEffect::Borrow { source, mutable, .. } => (source, if *mutable { "mut" } else { "shared" }),
        };
        let at = read.site.at;
        let Some(st) = body[at.block].statements.get(at.statement_index) else { continue };
        let StatementKind::Assign(a) = &st.kind else { continue };
        let borrowed;
        let op = match &a.1 {
            Rvalue::Use(op) => Some(op),
            Rvalue::Aggregate(_, ops) => ops.get(rustc_abi::FieldIdx::from_usize(read.site.operand)),
            Rvalue::Ref(_, _, place) => { borrowed = Operand::Copy(*place); Some(&borrowed) },
            _ => None,
        };
        let Some(op) = op else { continue };
        let Some(label) = labels.operand(op, at, &BTreeSet::new()) else { continue };
        let ty = op.ty(body, tcx);
        let borrow = matches!(read.effect, OperandEffect::Borrow { .. });
        let how = if !borrow && tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { how };
        for dest in destinations {
            // The borrowed-place path belongs to the reference's referent,
            // not to a component of an owned destination aggregate.
            if borrow && !matches!(dest, ResultDestination::Argument(..)) { continue; }
            let (destination, returned) = match dest {
                // Whole-variable returns already have the source and caller
                // on their fact's dot. Keep that established explanation.
                ResultDestination::Return(path, _) if path.is_empty() && op.place().is_some_and(|p| p.as_local().is_some())
                    && facts.rows.iter().flat_map(|r| &r.facts).any(|ev| ev.occurrence.at == at
                        && matches!(&ev.fact, Fact::Copy { to, .. } | Fact::Move { to, .. } if is_return(to))) => continue,
                ResultDestination::Return(path, _) if !body.return_ty().is_unit() =>
                    (if path.is_empty() { "the caller".into() } else { component("the return value for the caller", path) }, true),
                ResultDestination::Binding(local, path, _) => {
                    let Some(name) = facts.bindings.locals.get(local) else { continue };
                    (component(name, path), false)
                }
                ResultDestination::Argument(call, arg, part) => {
                    let TerminatorKind::Call { fn_span, args, .. } = &body[call.block].terminator().kind else { continue };
                    // (CR16, D13: a string literal pattern's comparison,
                    // which the student never wrote, receives nothing.)
                    if occurrence_protocol(tcx, body, *call) == Some("pattern") { continue; }
                    let Some(callee) = labels.call(*call) else { continue };
                    if fn_span.from_expansion() || occurrence_protocol(tcx, body, *call) == Some("closure-call") { (callee, false) }
                    // A written call's direct argument is its operand's own
                    // move or copy. A component of an aggregate built for the
                    // argument is not: name the component the read fills, when
                    // Flow shows the argument is exactly that aggregate.
                    else {
                        let Some(field) = *part else { continue };
                        let stop = crate::facts::flow::Stop::At(&labels.stop);
                        let Some(place) = args.get(*arg).and_then(|a| a.node.place()) else { continue };
                        let value = flow.flow.value(place, *call, stop);
                        let Some(crate::facts::flow::Traced { origin: crate::facts::flow::Origin::New { at: built, what: "aggregate" }, .. }) = value.definite() else { continue };
                        let Some(StatementKind::Assign(built_as)) = body[built.block].statements.get(built.statement_index).map(|s| &s.kind) else { continue };
                        let Rvalue::Aggregate(kind, ops) = &built_as.1 else { continue };
                        let Some(filled) = ops.get(rustc_abi::FieldIdx::from_usize(field)) else { continue };
                        // The read is that operand, or the store Flow follows it through.
                        let exact = *built == at && field == read.site.operand || filled.place().is_some_and(|p|
                            flow.flow.value(p, *built, stop).definite().is_some_and(|v| v.via.contains(&at)));
                        if !exact { continue; }
                        let Some(part) = labels.aggregate_part(kind, field) else { continue };
                        (component(&format!("the argument passed to {callee}"), &[part]), false)
                    }
                }
                _ => continue,
            };
            // Owned fields have their own column. Keep their transfers off
            // the parent: acting on q.name must not manufacture a whole-q
            // boundary, fork, or move. Referent fields use the reference's
            // column because a reference does not own those fields.
            let column = if body.local_decls[source.local].ty.is_ref() { source.column.clone() }
                else { op.place().and_then(|p| column_of_place(tcx, facts, p)).unwrap_or_else(|| source.column.clone()) };
            let mut proof = labels.proof(op, at);
            proof.operand = Some(read.site.operand);
            if let ResultDestination::Binding(_, path, _) | ResultDestination::Return(path, _) = dest { proof.destination_component = path.clone(); }
            let target_at = match dest {
                ResultDestination::Binding(_, _, store) | ResultDestination::Return(_, store) => *store,
                ResultDestination::Argument(call, arg, _) => { proof.argument = Some(*arg); *call },
            };
            proof.final_at = Some(format!("{target_at:?}"));
            proof.store = body[target_at.block].statements.get(target_at.statement_index).and_then(|st|
                if let StatementKind::Assign(a) = &st.kind { Some(TransientPlace::new(tcx, a.0)) } else { None });
            out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: source.local, column, source: label.clone(),
                destination, how, reference: ty.is_ref() && !borrow, returned, source_side: true, alternative: false,
                staged: matches!(dest, ResultDestination::Binding(_, _, store) if *store != at), occurrence: None, copied_reference: None });
        }
    }
    // Receipts name the value at the *store*, rather than claiming a
    // branch's temporary value is already in a binding before the join.
    let runs = running_blocks(tcx, body);
    let mut receipts = Vec::new();
    let mut borrow_stores = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !runs.contains(&bb) { continue; }
        for (i, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            let borrowed = if let Rvalue::Ref(_, kind, p) = a.1 {
                labels.place(p, Location { block: bb, statement_index: i }, BTreeSet::new())
                    .or_else(|| labels.reborrowed(p, Location { block: bb, statement_index: i }))
                    .map(|name| format!("a {} reference to {name}", if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) { "mutable" } else { "shared" }))
            } else { None };
            // A binding that borrows (part of) a compiler temporary: what that
            // temporary holds, from Flow at the borrow. Its loan is the
            // fact's; this names only the referent's contents.
            if let Rvalue::Ref(_, _, p) = a.1 {
                let at = Location { block: bb, statement_index: i };
                if a.0.local != RETURN_PLACE && !p.is_indirect() && !facts.bindings.locals.contains_key(&p.local)
                    && !matches!(body.local_decls[p.local].local_info(), rustc_middle::mir::LocalInfo::StaticRef { .. }) {
                    if let (Some(column), Some(referent), Some(contents)) = (column_of_place(tcx, facts, a.0),
                        super::reference_place_label(tcx, body, facts, p), labels.contents(p, at)) {
                        let proof = TransportProof { read: Some(format!("{at:?}")), source: Some(TransientPlace::new(tcx, p)),
                            store: Some(TransientPlace::new(tcx, a.0)), ..Default::default() };
                        borrow_stores.push((a.0, at));
                        out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: a.0.local, column,
                            source: contents, destination: referent, how: "holds", reference: false, returned: false,
                            source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None });
                    }
                }
            }
            let op = match &a.1 { Rvalue::Use(op) | Rvalue::Cast(_, op, _) => Some(op), Rvalue::Aggregate(..) => None,
                Rvalue::Ref(..) if a.0.local == RETURN_PLACE && borrowed.is_some() => None, _ => continue };
            // A literal creates a new value; the copy-source task concerns
            // named constants and transfers of existing values.
            if let Some(Operand::Constant(c)) = op {
                if !matches!(c.const_, Const::Unevaluated(c, _) if matches!(tcx.def_kind(c.def),
                    rustc_hir::def::DefKind::Const { .. } | rustc_hir::def::DefKind::AssocConst { .. })) { continue; }
            }
            let dest = a.0;
            let returned = dest.local == RETURN_PLACE;
            let column = if returned { String::new() } else {
                let Some(column) = column_of_place(tcx, facts, dest) else { continue }; column
            };
            let at = Location { block: bb, statement_index: i };
            let destination = if returned { "the caller".to_owned() } else {
                let Some(destination) = labels.place(dest, at, BTreeSet::new()) else { continue }; destination
            };
            // (A part of the returned value is part of the return value, not
            // of "the caller": `element 0 of the return value for the caller`.)
            let root = if returned { "the return value for the caller".to_owned() } else { destination.clone() };
            let mut parts = match op {
                Some(op) => labels.parts(op, at, &root, &mut BTreeSet::new()),
                None if borrowed.is_some() => {
                    let Rvalue::Ref(_, _, place) = a.1 else { unreachable!() };
                    vec![(borrowed.unwrap(), destination.clone(), dest.ty(body, tcx).ty,
                        TransportProof { read: Some(format!("{at:?}")), source: Some(TransientPlace::new(tcx, place)), ..Default::default() })]
                }
                None => labels.aggregate(at, &root, &mut BTreeSet::new()),
            };
            for (_, part, _, _) in &mut parts { if returned && *part == root { part.clone_from(&destination); } }
            if let Rvalue::Cast(_, _, ty) = &a.1 {
                for (source, _, source_ty, _) in &mut parts {
                    *source = format!("the value obtained by converting {source} to {}", student_type(tcx, *ty));
                    *source_ty = *ty;
                }
            }
            receipts.push((dest, at));
            // D36: `x = y;` of a shared reference, where MIR reborrows `*y`
            // at the coercion site: a copy of y, named so.
            // (bkfix 11: and a whole shared reference returned as written,
            // `largest` for `_0 = &(*largest)`: the copy of it the caller gets.)
            let copied = op.and_then(Operand::place).filter(|_| !returned && dest.projection.is_empty() && facts.bindings.locals.contains_key(&dest.local))
                .and_then(|p| labels.flow.flow.value(p, at, crate::facts::flow::Stop::At(&labels.stop)).definite().cloned())
                .and_then(|v| match v.origin {
                    crate::facts::flow::Origin::Borrow { at: issued, mutable: false, .. } => labels.spelling.implicit_shared_copy(tcx, body, issued),
                    _ => None,
                })
                .or_else(|| (returned && op.is_none() && dest.projection.is_empty()).then(|| labels.spelling.implicit_shared_copy(tcx, body, at)).flatten())
                .filter(|y| *y != dest.local && facts.bindings.locals.contains_key(y))
                .and_then(|y| Some((labels.place(Place::from(y), at, BTreeSet::new())?, y)));
            for (source, destination, ty, proof) in parts {
            let alternative = proof.selected_by.is_some();
            let (source, copied_reference) = match &copied { Some((y, local)) if !alternative => (y.clone(), Some(*local)), _ => (source, None) };
            out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: dest.local, column: column.clone(), source, destination,
                how: if returned { "return" } else if matches!(op, Some(Operand::Constant(_))) { "constant" }
                    else if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { "move" },
                reference: ty.is_ref(), returned, source_side: false, alternative, staged: false, occurrence: None, copied_reference });
            }
            // A whole aggregate's move also carries every displayed field.
            // Keep the field's typed path at the receiver; a Copy field in a
            // non-Copy aggregate is carried by that move, not independently
            // copied out of the original slot.
            if let Rvalue::Use(Operand::Move(source)) = &a.1 {
                if !tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty)) {
                    let prefix = TransientPlace::new(tcx, dest);
                    for ((local, column), places) in &facts.projected_columns {
                        if *local != dest.local { continue; }
                        for p in places {
                            if p.projection.len() <= prefix.projection.len() || !p.projection.starts_with(&prefix.projection) { continue; }
                            let Some(target) = mir_place(tcx, body, p) else { continue };
                            let suffix = &target.projection[dest.projection.len()..];
                            // (#2024: past a reference, the data is the
                            // referent's, not part of the moved value: moving
                            // `n: &mut Node` moves the reference, and n.next
                            // stays where it is. A Box's payload is owned by
                            // the Box, so it does travel with it.)
                            let behind_reference = target.iter_projections().skip(dest.projection.len())
                                .any(|(base, step)| step == ProjectionElem::Deref && !base.ty(body, tcx).ty.is_box());
                            if behind_reference { continue; }
                            let from = source.project_deeper(suffix, tcx);
                            let mut proof = labels.proof(&Operand::Move(*source), at);
                            proof.selected = Some(TransientPlace::new(tcx, from));
                            proof.store = Some(p.clone());
                            proof.final_at = Some(format!("{at:?}"));
                            let Some(source) = labels.place(from, at, BTreeSet::new()) else { continue };
                            let Some(destination) = labels.place(target, at, BTreeSet::new()) else { continue };
                            out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: dest.local,
                                column: column.clone(), source, destination, how: "carried", reference: target.ty(body, tcx).ty.is_ref(),
                                returned: false, source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None });
                        }
                    }
                }
            }
        }
    }
    // Caller receipts are facts even when pointer provenance is unknown.
    // Bind at the actual store, retaining the selected aggregate component;
    // never identify a transformed value with the whole producer result.
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !runs.contains(&bb) { continue; }
        let TerminatorKind::Call { func, args, fn_span, destination: dest, target: Some(_), .. } = &data.terminator().kind else { continue };
        let call = body.terminator_loc(bb);
        if fn_span.from_expansion() {
            for (arg_slot, arg) in args.iter().enumerate() {
                let Some(place) = arg.node.place() else { continue };
                let value = flow.flow.value(place, call, crate::facts::flow::Stop::At(&labels.stop));
                let Some(origin) = value.definite().map(|v| &v.origin) else { continue };
                let producer = match origin {
                    crate::facts::flow::Origin::CallResult { call, .. } => Some(*call),
                    crate::facts::flow::Origin::Borrow { at, referent, .. } => match &**referent {
                        crate::facts::flow::Origin::CallResult { call, .. } => Some(*call),
                        crate::facts::flow::Origin::Temporary(p) => flow.flow.value(*p, *at, crate::facts::flow::Stop::At(&labels.stop))
                            .definite().and_then(|v| v.origin.call()),
                        _ => None,
                    },
                    _ => None,
                };
                let named_input = match origin {
                    crate::facts::flow::Origin::Borrow { referent, .. } => matches!(&**referent,
                        crate::facts::flow::Origin::Place(p) if column_of_place(tcx, facts, *p).is_some()),
                    crate::facts::flow::Origin::Place(p) => column_of_place(tcx, facts, *p).is_some(),
                    _ => false,
                };
                if let Some(producer) = producer {
                    if !matches!(&body[producer.block].terminator().kind, TerminatorKind::Call { fn_span, .. } if !fn_span.from_expansion()) { continue; }
                } else if !named_input { continue; }
                let Some(source) = labels.operand(&arg.node, call, &BTreeSet::new()) else { continue };
                // (A call the `?` or `for` the student wrote makes, `branch`
                // or `into_iter`, is the construct itself, D22.)
                let destination = match occurrence_protocol(tcx, body, call) {
                    Some("try") => Some(TRY_OPERATOR.to_owned()),
                    Some("for-loop") => Some(FOR_LOOP.to_owned()),
                    _ => callee_name(tcx, func, *fn_span),
                };
                let Some(destination) = destination else { continue };
                let mut proof = labels.proof(&arg.node, call);
                proof.argument = Some(arg_slot);
                proof.final_at = Some(format!("{call:?}"));
                out.push(Transfer { proof, row: 0, leg: String::new(), producer: producer.map(|at| format!("{at:?}")), at: call, local: dest.local,
                    column: String::new(), source, destination, how: "argument", reference: arg.node.ty(body, tcx).is_ref(),
                    returned: false, source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None });
            }
        }
        let ty = dest.ty(body, tcx).ty;
        if ty.is_unit() { continue; }
        let Some(callee) = labels.returned_by(call) else { continue };
        let mut targets = Vec::new();
        if dest.local == RETURN_PLACE {
            targets.push((call, RETURN_PLACE, String::new(), "the caller".to_owned(), Vec::new()));
        } else if let Some(column) = column_of_place(tcx, facts, *dest) {
            if let Some(destination) = labels.place(*dest, call, BTreeSet::new()) {
                targets.push((call, dest.local, column, destination, Vec::new()));
            }
        } else {
            for destination in facts.value_flow.call_result_destinations(call) {
                if let ResultDestination::Binding(local, path, store) = destination {
                    if whole_result_reaches(body, flow, call, store).is_none() { continue; }
                    let Some(column) = column_of_return_path(facts, local, &path) else { continue };
                    let Some(name) = facts.bindings.locals.get(&local) else { continue };
                    targets.push((store, local, column, component(name, &path), path));
                }
            }
        }
        for (at, local, column, destination, path) in targets {
            let alternative = at != call && flow.flow.operands(at).iter().any(|(_, p)|
                flow.flow.contains_result(*p, at, call, crate::facts::flow::Stop::At(&labels.stop)).is_some()
                    && flow.flow.value(*p, at, crate::facts::flow::Stop::At(&labels.stop)).definite().is_none());
            // (A returned `vec!`'s elements are its `Vec`'s, not the caller's:
            // "element 0 of the `Vec` that `vec!` creates", which is returned.)
            let elements_of = if local == RETURN_PLACE { VEC_CREATED.to_owned() } else { destination.clone() };
            for (source, target, part_ty, mut proof) in labels.vector_parts(call, &elements_of) {
                // (Stored after a join: the producing call's path selects it.)
                if at != call { proof.selected_by = Some(vec![call]); }
                out.push(Transfer { proof, row: 0, leg: String::new(), producer: Some(format!("{call:?}")), at, local, column: column.clone(), source, destination: target,
                    how: if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(part_ty)) { "copy" } else { "move" },
                    reference: part_ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None });
            }
            let store = body[at.block].statements.get(at.statement_index).and_then(|s| match &s.kind {
                StatementKind::Assign(a) => Some(TransientPlace::new(tcx, a.0)), _ => None,
            }).or_else(|| (at == call).then(|| TransientPlace::new(tcx, *dest)));
            let proof = TransportProof { producer: Some(format!("{call:?}")), selected: Some(TransientPlace::new(tcx, *dest)),
                store, final_at: Some(format!("{at:?}")), destination_component: path, ..Default::default() };
            // The producer occurrence explains a staged result on its own
            // path. A join's binding span can start before that call runs.
            let staged = at != call;
            out.push(Transfer { proof, row: 0, leg: String::new(), producer: Some(format!("{call:?}")), at: call, local,
                column: if staged { String::new() } else { column }, source: crate::facts::draw_model::result_label(&callee), destination,
                how: if local == RETURN_PLACE { "return" } else { "receipt" }, reference: ty.is_ref(), returned: local == RETURN_PLACE,
                source_side: false, alternative: alternative && !staged, staged, occurrence: None, copied_reference: None });
        }
    }
    // IteratorStorage proves the standard collection-to-item relationship.
    // Arbitrary IntoIterator implementations can manufacture unrelated items.
    for iter in &facts.iterators {
        if !iter.collection && !iter.direct_items { continue; }
        let Some(head) = &iter.head else { continue };
        for binding in &iter.bindings {
            let Some(part) = &binding.part else { continue };
            let Some(column) = column_of_place(tcx, facts, Place::from(binding.local)) else { continue };
            let ty = body.local_decls[binding.local].ty;
            let source = if part.is_empty() { format!("each element of {}", head.place.name) }
                else {
                    // (A part `.0.name`, in words: "field name of field 0 of each
                    // element of v", never the bare path run into "the .0 part".)
                    let fields: Vec<&str> = part.split('.').filter(|f| !f.is_empty()).collect();
                    let outer = fields.iter().fold(format!("each element of {}", head.place.name), |inner, field| format!("field {field} of {inner}"));
                    outer
                };
            let proof = match body[binding.at.block].statements.get(binding.at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => match &a.1 {
                    Rvalue::Use(op) => labels.proof(op, binding.at),
                    Rvalue::Ref(_, _, p) => labels.proof(&Operand::Copy(*p), binding.at),
                    _ => TransportProof::default(),
                },
                _ => TransportProof::default(),
            };
            out.push(Transfer { proof, row: 0, leg: String::new(), producer: Some(format!("{:?}", iter.next)), at: binding.at, local: binding.local, destination: column.clone(), column, source,
                how: match binding.access {
                    _ if iter.borrows_collection && ty.is_ref() && binding.derefs == 0 =>
                        if ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" },
                    IteratorInput::Shared => "shared", IteratorInput::Mutable => "mut",
                    _ if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) => "copy",
                    _ => "move",
                }, reference: ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None });
        }
    }
    // Different definitions of the same MIR place on incomparable CFG legs
    // may share one drawn dot (notably or-patterns). State their sources as
    // possibilities; do not imply that every alternative copy runs.
    // A leg's arms, outer first (samples list them in either order): the
    // same path is one label, said as the dot's own path qualifiers are.
    let outer_first = |leg: &[SourceArm]| {
        let mut arms = leg.to_vec();
        arms.sort_by_key(|arm| leg.iter().filter(|other| tcx.hir_parent_id_iter(arm.branch).any(|p| p == other.branch)).count());
        leg_label(&arms)
    };
    let leg_at = |at: Location| {
        let legs: BTreeSet<_> = facts.legs.samples.iter()
            .filter(|s| point_locations(s.output).contains(&at))
            .map(|s| outer_first(&s.leg)).collect();
        (legs.len() == 1).then(|| legs.into_iter().next().unwrap())
    };
    let calls: BTreeMap<String, Location> = body.basic_blocks.indices()
        .map(|bb| (format!("{:?}", body.terminator_loc(bb)), body.terminator_loc(bb))).collect();
    let dominators = body.basic_blocks.dominators();
    let alternatives: BTreeSet<_> = receipts.iter().filter_map(|&(dest, at)|
        receipts.iter().any(|&(place, there)| dest == place
            && !dominators.dominates(at.block, there.block) && !dominators.dominates(there.block, at.block))
            .then_some(at)).collect();
    // (Likewise a binding borrowing one of several temporaries' parts.)
    let borrowed_alternatives: BTreeSet<_> = borrow_stores.iter().filter_map(|&(dest, at)|
        receipts.iter().chain(&borrow_stores).any(|&(place, there)| dest == place
            && !dominators.dominates(at.block, there.block) && !dominators.dominates(there.block, at.block))
            .then_some(at)).collect();
    for transfer in &mut out {
        transfer.alternative |= alternatives.contains(&transfer.at)
            || transfer.how == "holds" && borrowed_alternatives.contains(&transfer.at);
        transfer.producer = transfer.producer.clone().or_else(|| transfer.proof.producer.clone());
        if transfer.proof.final_at.is_none() {
        transfer.proof.final_at = Some(format!("{:?}", transfer.at));
        transfer.proof.store = match body[transfer.at.block].statements.get(transfer.at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => Some(TransientPlace::new(tcx, a.0)),
            None => match &body[transfer.at.block].terminator().kind {
                TerminatorKind::Call { destination, .. } => Some(TransientPlace::new(tcx, *destination)), _ => None,
            },
            _ => None,
        };
        }
        transfer.row = tcx.sess.source_map().lookup_char_pos(body.source_info(transfer.at).span.source_callsite().lo()).line;
        if let Some(leg) = leg_at(transfer.at) { transfer.leg = leg; }
    }
    // An aggregate is built after the operands it reads are evaluated: a
    // struct literal over several rows (`User {\n active: true,\n username,\n
    // email,\n }`) is built where its last operand is taken, so its
    // transports are said there, never on the literal's first row, before
    // the moves they carry (D46). The row is the latest of the reaching
    // definitions of its operands that lie in its own span and run before
    // it on every path.
    let line = |at: Location| tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo()).line;
    let by_name: BTreeMap<String, Location> = body.basic_blocks.iter_enumerated().flat_map(|(block, data)| (0..=data.statements.len())
        .map(move |statement_index| Location { block, statement_index })).map(|at| (format!("{at:?}"), at)).collect();
    let mut built: BTreeMap<Location, usize> = BTreeMap::new();
    for transfer in &out {
        let Some(StatementKind::Assign(a)) = body[transfer.at.block].statements.get(transfer.at.statement_index).map(|s| &s.kind) else { continue };
        if !matches!(a.1, Rvalue::Aggregate(..)) { continue; }
        let span = body.source_info(transfer.at).span.source_callsite();
        let last = tcx.sess.source_map().lookup_char_pos(span.hi()).line;
        let row = transfer.proof.definitions.iter().filter_map(|d| by_name.get(d)).copied()
            .filter(|&d| d.dominates(transfer.at, dominators) && span.contains(body.source_info(d).span.source_callsite()))
            .map(line).filter(|&r| r <= last).max();
        if let Some(row) = row {
            let at = built.entry(transfer.at).or_insert(row);
            *at = (*at).max(row);
        }
    }
    for transfer in &mut out {
        if let Some(&row) = built.get(&transfer.at) { transfer.row = transfer.row.max(row); }
    }
    // CR30: `return S { a: s }` stages s in a temporary (`_4 = move s`)
    // that the return store installs (`_0 = S { a: move _4 }`). The read's
    // own transfer already says "Move from s to field a of the return value
    // for the caller" for that store (its `final_at`); the store's receipt
    // of "the value previously taken from s" into the same destination is
    // the same move said again, when both are on one row. (A literal over
    // several rows is built on its last operand's row, `built`: there the
    // receipt of an operand moved on an earlier row says when the field is
    // filled, c5_03's `username`, and stays. The rows are taken after
    // `built`, which the dropped receipts help compute for the literal's
    // other parts, `true` into `active`.)
    let receipt_row = |t: &Transfer| built.get(&t.at).copied().unwrap_or_else(|| line(t.at));
    let explained: BTreeSet<(String, String, String, usize)> = out.iter().filter(|t| t.source_side && t.returned)
        .filter_map(|t| Some((t.proof.final_at.clone()?, format!("the value previously taken from {}", t.source), t.destination.clone(), line(t.at))))
        .collect();
    out.retain(|t| t.source_side || t.how != "return"
        || !explained.contains(&(format!("{:?}", t.at), t.source.clone(), t.destination.clone(), receipt_row(t))));
    // The same transport at distinct positions on one row, each running
    // before the next: distinct occurrences, each said where it is. (Only on
    // its own row: a mark never names a later one, G6.)
    let site = |t: &Transfer| {
        let at = t.producer.as_ref().and_then(|p| calls.get(p)).copied().unwrap_or(t.at);
        let pos = tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo());
        (pos.line, pos.col.0 + 1)
    };
    let mut same: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, t) in out.iter().enumerate() {
        // (A statement note is one per row and destination, whatever local the store is in.)
        same.entry(((!t.column.is_empty()).then_some(t.local), t.column.clone(), t.row, t.source.clone(), t.destination.clone(), t.how, t.alternative, t.staged))
            .or_default().push(i);
    }
    for indices in same.values().filter(|v| v.len() > 1) {
        let sites: BTreeSet<_> = indices.iter().map(|&i| site(&out[i])).collect();
        let sequential = indices.iter().all(|&i| indices.iter().all(|&j|
            out[i].at.dominates(out[j].at, dominators) || out[j].at.dominates(out[i].at, dominators)));
        if sites.len() != indices.len() || !sequential || sites.iter().any(|&(line, _)| line != out[indices[0]].row) { continue; }
        for &i in indices { out[i].occurrence = Some(site(&out[i])); }
    }
    // A join's receipt of one of several sources is said on the path whose
    // definition selects that source, when each source has its own path
    // within the join's. Otherwise each stays a possibility.
    // (A definition with no sample of its own is on its block's leg.)
    let block_leg = |at: Location| leg_at(at).or_else(|| {
        let legs: BTreeSet<_> = facts.legs.samples.iter()
            .filter(|s| matches!(s.output, SegmentPoint::Before(l) | SegmentPoint::After(l) if l.block == at.block))
            .map(|s| outer_first(&s.leg)).collect();
        (legs.len() == 1).then(|| legs.into_iter().next().unwrap())
    });
    let mut selected: BTreeMap<(Location, String), Vec<usize>> = BTreeMap::new();
    for (i, transfer) in out.iter().enumerate() {
        if transfer.proof.selected_by.is_some() { selected.entry((transfer.at, transfer.destination.clone())).or_default().push(i); }
    }
    for indices in selected.values() {
        let own = &out[indices[0]].leg;
        let paths: Vec<_> = indices.iter().map(|&i| out[i].proof.selected_by.iter().flatten()
            .find_map(|&at| block_leg(at).filter(|leg| leg != own))).collect();
        let arms = |leg: &str| leg.split('/').filter(|c| !c.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        let distinct = paths.iter().all(|p| p.as_ref().is_some_and(|p| p != own && arms(p).starts_with(&arms(own))))
            && paths.iter().enumerate().all(|(i, a)| paths.iter().skip(i + 1).all(|b| {
                let (a, b) = (arms(a.as_deref().unwrap_or_default()), arms(b.as_deref().unwrap_or_default()));
                !a.starts_with(&b) && !b.starts_with(&a)
            }));
        if !distinct { continue; }
        for (&i, path) in indices.iter().zip(paths) {
            out[i].leg = path.unwrap();
            out[i].alternative = false;
        }
    }
    out
}

/// Every binding initialized or assigned with a newly built aggregate
/// (directly, or through the temporary MIR builds it in), with what it
/// builds and each operand's provenance (`Construction`).
pub(crate) fn constructions<'a, 'tcx>(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, facts: &'a BodyFacts, flow: &'a ModelFlow<'a, 'tcx>) -> Vec<Construction> {
    let stop = facts.bindings.locals.keys().copied().filter(|l| !facts.value_flow.continuation_bindings.contains(l)).collect();
    let labels = Labels { tcx, body, facts, flow, stop, spelling: crate::facts::borrow_spelling::BorrowSpelling::collect(tcx, body.source.def_id().expect_local()) };
    let written = written_constructors(tcx, body);
    let runs = running_blocks(tcx, body);
    let mut out = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !runs.contains(&bb) { continue; }
        for (i, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            let at = Location { block: bb, statement_index: i };
            if !a.0.projection.is_empty() || !labels.stop.contains(&a.0.local) { continue; }
            let new_value = |p: Place<'tcx>| match flow.flow.value(p, at, crate::facts::flow::Stop::At(&labels.stop)).definite() {
                Some(crate::facts::flow::Traced { origin: crate::facts::flow::Origin::New { at: built, what: "aggregate" }, .. }) => Some(*built),
                _ => None,
            };
            // (The whole new value, or one operand selected out of it: the
            // field a pattern binds, `[Downcast, Field]` or `[Field]`.)
            let built_here = match &a.1 {
                Rvalue::Aggregate(..) => Some((at, None)),
                Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) if !labels.stop.contains(&p.local) => match p.projection.as_slice() {
                    [] => new_value(*p).map(|built| (built, None)),
                    [ProjectionElem::Field(field, _)] | [ProjectionElem::Downcast(..), ProjectionElem::Field(field, _)] =>
                        new_value(Place::from(p.local)).map(|built| (built, Some(*field))),
                    _ => None,
                },
                _ => None,
            };
            let Some((built_loc, field)) = built_here else { continue };
            let Some(built) = built_at(tcx, body, &written, built_loc) else { continue };
            let Some(column) = column_of_place(tcx, facts, a.0) else { continue };
            let mut seen = BTreeSet::from([built_loc]);
            let parts = match field {
                None => labels.construction_parts(built_loc, &mut seen),
                Some(field) => match body[built_loc.block].statements.get(built_loc.statement_index).map(|s| &s.kind) {
                    Some(StatementKind::Assign(b)) => match &b.1 {
                        Rvalue::Aggregate(_, ops) => match ops.get(field) {
                            Some(op) => labels.construction_part(op, built_loc, &mut seen),
                            None => continue,
                        },
                        _ => continue,
                    },
                    _ => continue,
                },
            };
            let (prepared, fed) = if field.is_none() { labels.field_preps(a.0, built_loc) } else { (Vec::new(), Vec::new()) };
            let fields = match (field, body[built_loc.block].statements.get(built_loc.statement_index).map(|s| &s.kind)) {
                (None, Some(StatementKind::Assign(b))) => match &b.1 {
                    Rvalue::Aggregate(kind, ops) => match **kind {
                        rustc_middle::mir::AggregateKind::Adt(def, variant, _, _, None) => {
                            let fields = &tcx.adt_def(def).variant(variant).fields;
                            (0..ops.len()).map(|i| fields.get(rustc_abi::FieldIdx::from_usize(i)).map(|f| f.name.to_string())).collect()
                        }
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            out.push(Construction { at, local: a.0.local, column, built, parts, inside: field.is_some(), prepared, fed, fields });
        }
    }
    out
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}
