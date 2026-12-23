//! Copy receipts and returned operands, retaining their MIR occurrence and
//! aggregate component. These are explanations on existing model boundaries;
//! they do not introduce a second set of drawing events.
use crate::facts::type_parts::SamePart as _;
use crate::facts::draw_model::Leg;
use crate::row_space::RowOf;
use super::*;
use crate::facts::value_flow::{OperandEffect, ResultDestination, ReturnPart};
use crate::facts::schema::IteratorInput;
use crate::facts::place_wording::{self, PlacePhrase, Root, Style};
use rustc_middle::mir::{Const, Location, Operand, PlaceElem, RETURN_PLACE};

/// D22: where an argument goes when a `?` or a `for` the student wrote
/// makes the call. Backticked parts are set in code font.
pub(crate) const TRY_OPERATOR: &str = "the `?` operator";
pub(crate) const FOR_LOOP: &str = "the `for` loop";

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Transfer {
    #[serde(serialize_with = "location")]
    pub at: Location,
    pub row: usize,
    pub leg: Leg,
    #[serde(serialize_with = "crate::facts::draw_model::serialize_optional_location")]
    pub producer: Option<Location>,
    pub proof: TransportProof,
    #[serde(skip)]
    pub local: Local,
    pub column: String,
    pub source: String,
    #[serde(skip)]
    pub source_phrase: PlacePhrase,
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
    /// d46r1: an argument's drawn place, by MIR flow: the place it reads,
    /// or the one its reference borrows (`&animals` passed to the `for`
    /// loop's `into_iter`). Its statement is about that place's column.
    #[serde(skip)]
    pub input: Option<Local>,
    /// d46r1: that place's own column, when it has one (`x.n`, not x).
    #[serde(skip)]
    pub input_column: Option<String>,
}

/// Evidence survives presentation folding. Neither labels nor display rows
/// participate in selecting the operand, producer, component or store.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct TransportProof {
    pub effects: Vec<EffectId>,
    #[serde(serialize_with = "crate::facts::draw_model::serialize_optional_location")]
    pub read: Option<Location>,
    #[serde(serialize_with = "crate::facts::draw_model::serialize_optional_location")]
    pub producer: Option<Location>,
    pub operand: Option<usize>,
    pub source: Option<PlaceId>,
    pub selected: Option<PlaceId>,
    #[serde(serialize_with = "super::location_list")]
    pub definitions: Vec<Location>,
    pub store: Option<PlaceId>,
    #[serde(serialize_with = "crate::facts::draw_model::serialize_optional_location")]
    pub final_at: Option<Location>,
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

type LabelledPart<'tcx> = (PlacePhrase, PlacePhrase, rustc_middle::ty::Ty<'tcx>, TransportProof);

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
    pub(crate) fn noun_phrase(&self) -> PlacePhrase {
        match self {
            Built::Tuple => PlacePhrase::plain("a tuple"),
            Built::Array => PlacePhrase::plain("an array"),
            Built::Named(name) => PlacePhrase::plain(format!("{} ", article(name))).with_code(name.clone()).with_plain(" value"),
        }
    }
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
        let mut proof = TransportProof { read: Some(at), source: op.place().map(|p| PlaceId::new(self.tcx, p)), ..Default::default() };
        if let Some(p) = op.place() {
            let value = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop));
            if let Some(v) = value.definite() {
                proof.producer = v.origin.call();
                proof.definitions = v.via.clone();
                proof.selected = self.selected(&v.origin).map(|p| PlaceId::new(self.tcx, p));
            }
        }
        proof
    }
    fn call(&self, at: Location) -> Option<PlacePhrase> {
        let TerminatorKind::Call { func, args, fn_span, .. } = &self.body[at.block].terminator().kind else { return None };
        if occurrence_protocol(self.tcx, self.body, at) == Some("closure-call") {
            let receiver = args.first()?.node.place()?;
            let receiver = if receiver.ty(self.body, self.tcx).ty.is_ref() {
                let traced = self.flow.flow.place_of(self.tcx.mk_place_deref(receiver), at, crate::facts::flow::Stop::At(&self.stop));
                let crate::facts::flow::Origin::Place(p) = traced.definite()?.origin else { return None }; p
            } else { receiver };
            // (The closure a call dispatches on is the one the student
            // called, also when MIR first moved it into a temporary.)
            let mut name = if self.facts.bindings.locals.contains_key(&receiver.local)
                && !self.facts.value_flow.continuation_bindings.contains(&receiver.local) {
                self.place(receiver, at, BTreeSet::new())?
            } else {
                let traced = self.flow.flow.value(receiver, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
                match traced.origin {
                    crate::facts::flow::Origin::Place(source) if source.local != receiver.local =>
                        self.place(source, at, BTreeSet::from([receiver.local]))?,
                    _ => self.origin(receiver, traced, at, BTreeSet::from([receiver.local]))?,
                }
            };
            name.push_code("()");
            return Some(name);
        }
        if occurrence_protocol(self.tcx, self.body, at).is_some() { return None; }
        if fn_span.from_expansion() { return callee_name(self.tcx, func, *fn_span).map(PlacePhrase::code); }
        // (D19: an operator the student wrote is its expression, never the
        // trait's method.)
        if let Some(phrase) = operator_phrase_at_phrase(self.tcx, self.body, at) { return Some(phrase); }
        if let Some((def, _)) = func.const_fn_def() { return Some(PlacePhrase::code(format!("{}()", self.tcx.item_name(def)))); }
        let value = self.flow.flow.value(func.place()?, at, crate::facts::flow::Stop::At(&self.stop));
        let crate::facts::flow::Origin::Place(source) = value.definite()?.origin else { return None };
        Some(self.place(source, at, BTreeSet::new())?.with_code("()"))
    }
    /// D17: a call's result, named by its callee as written (`String::from`,
    /// `s.clone`, `f` for a closure's call); D19: an operator's by its
    /// expression ("`a + b`", `written_callee_at`). Only a call with
    /// neither falls back to its method's name (`call`).
    fn returned_by(&self, at: Location) -> Option<String> {
        let callee = self.call(at)?;
        // The written closure call omits the column's shadow suffix.
        // call() follows the receiver through MIR moves to the binding.
        if occurrence_protocol(self.tcx, self.body, at) == Some("closure-call") {
            return Some(callee.to_plain().trim_end_matches("()").to_owned());
        }
        Some(written_callee_at(self.tcx, self.body, at, &self.facts.bindings.locals).unwrap_or_else(|| callee.to_plain()))
    }
    /// Describe the selected operands of a newly constructed value. Reaching
    /// definitions and selection are exclusively Flow's job; this only
    /// composes its aggregate origin into teaching labels at the final store.
    fn parts(&self, op: &Operand<'tcx>, at: Location, destination: &PlacePhrase,
        seen: &mut BTreeSet<Location>) -> Vec<LabelledPart<'tcx>> {
        if let Some(label) = self.operand(op, at, &BTreeSet::new()) {
            return vec![(label, destination.clone(), op.ty(self.body, self.tcx), self.proof(op, at))];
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
                    let mut proof = TransportProof { read: Some(at), source: Some(PlaceId::new(self.tcx, p)), ..Default::default() };
                    proof.definitions = alternative.via.clone();
                    proof.selected = self.selected(&alternative.origin).map(|p| PlaceId::new(self.tcx, p));
                    vec![(label, destination.clone(), op.ty(self.body, self.tcx), proof)]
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

    /// txp1 item 6: an operator's result handed on whole (`_0 = Ok(move
    /// _k)` with `_k = Mul(copy n, 2)`): "the value computed from `n * 2`",
    /// its proof's source the first operand that is a displayed binding.
    fn computed(&self, op: &Operand<'tcx>, at: Location, destination: &PlacePhrase) -> Option<LabelledPart<'tcx>> {
        let p = op.place()?;
        let made = match self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.origin {
            crate::facts::flow::Origin::New { at: made, what: "operator" } => made,
            _ => return None,
        };
        let StatementKind::Assign(a) = &self.body[made.block].statements.get(made.statement_index)?.kind else { return None };
        let operands: Vec<&Operand<'tcx>> = match &a.1 {
            Rvalue::BinaryOp(_, ops) => vec![&ops.0, &ops.1],
            Rvalue::UnaryOp(_, o) => vec![o],
            _ => return None,
        };
        let span = self.body.source_info(made).span;
        if span.from_expansion() { return None; }
        let text = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        // (Each operand as flow traces it: `copy _12` is a copy of n.)
        let read = operands.iter().filter_map(|o| o.place()).find_map(|p| {
            if self.facts.bindings.locals.contains_key(&p.local) { return Some(p); }
            match self.flow.flow.value(p, made, crate::facts::flow::Stop::At(&self.stop)).definite().map(|v| &v.origin) {
                Some(crate::facts::flow::Origin::Place(q)) if self.facts.bindings.locals.contains_key(&q.local) => Some(*q),
                _ => None,
            }
        })?;
        let mut proof = self.proof(op, at);
        proof.source = Some(PlaceId::new(self.tcx, read));
        Some((PlacePhrase::plain("the value computed from ").with_code(text), destination.clone(), op.ty(self.body, self.tcx), proof))
    }

    /// A newly constructed aggregate's parts, at their component paths.
    fn built(&self, value: &crate::facts::flow::Traced<'tcx>, destination: &PlacePhrase, seen: &mut BTreeSet<Location>) -> Vec<LabelledPart<'tcx>> {
        let crate::facts::flow::Origin::New { at: built, what: "aggregate" } = value.origin else { return Vec::new() };
        if !seen.insert(built) { return Vec::new() };
        let result = self.aggregate(built, destination, seen);
        seen.remove(&built);
        result
    }

    /// The place an origin selects out of a binding or a call's result.
    fn selected(&self, origin: &crate::facts::flow::Origin<'tcx>) -> Option<Place<'tcx>> {
        match origin {
            crate::facts::flow::Origin::Place(p) | crate::facts::flow::Origin::Temporary(p) => Some(*p),
            crate::facts::flow::Origin::CallResult { call, projection } => match &self.body[call.block].terminator().kind {
                TerminatorKind::Call { destination, .. } => Some(destination.same_part(projection, self.body, self.tcx)),
                _ => None,
            },
            _ => None,
        }
    }

    fn aggregate(&self, at: Location, destination: &PlacePhrase, seen: &mut BTreeSet<Location>)
        -> Vec<LabelledPart<'tcx>> {
        let Some(StatementKind::Assign(a)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return Vec::new() };
        let Rvalue::Aggregate(kind, ops) = &a.1 else { return Vec::new() };
        let mut result = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            let Some(part) = self.aggregate_part(kind, i) else { continue };
            let comp = place_wording::component_phrase(destination.clone(), std::slice::from_ref(&part));
            let mut parts = self.parts(op, at, &comp, seen);
            for (_, _, _, proof) in &mut parts {
                proof.operand.get_or_insert(i);
                proof.destination_component.insert(0, part.clone());
            }
            result.extend(parts);
        }
        result
    }

    /// r57k1 A1: the aggregates the student wrote that the value stored at
    /// `at` goes into, outermost first, before it reaches a macro's own
    /// code (`vec![(&m, &n)]`: field 0 of a tuple, `vec![Holder { r: &a }]`:
    /// field r of a Holder value). By the one MIR statement that reads each
    /// temporary (moved, copied, or reborrowed whole); None when the value
    /// enters no written aggregate.
    fn written_aggregate(&self, at: Location) -> Option<(Built, Vec<ReturnPart>)> {
        let StatementKind::Assign(a) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let mut local = a.0.as_local()?;
        let (mut outer, mut path) = (None, Vec::new());
        let mut seen = BTreeSet::new();
        while seen.insert(local) && !self.facts.bindings.locals.contains_key(&local) {
            let reads = |op: &Operand<'tcx>| op.place().is_some_and(|p| p.as_local() == Some(local));
            let mut readers = self.body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
                .flat_map(|(block, d)| d.statements.iter().enumerate().map(move |(i, st)| (Location { block, statement_index: i }, st)))
                .filter_map(|(there, st)| match &st.kind {
                    StatementKind::Assign(b) => match &b.1 {
                        Rvalue::Use(op) | Rvalue::Cast(_, op, _) if reads(op) => Some((there, b.0, None)),
                        Rvalue::Ref(_, _, p) if p.local == local && p.projection.as_slice() == [PlaceElem::Deref] => Some((there, b.0, None)),
                        Rvalue::Aggregate(kind, ops) => ops.iter().position(reads).map(|i| (there, b.0, Some((kind, i)))),
                        _ => None,
                    },
                    _ => None,
                });
            let Some((there, into, aggregate)) = readers.next() else { break };
            if readers.next().is_some() { return None; }
            if let Some((kind, i)) = aggregate {
                if self.body.source_info(there).span.from_expansion() { break; }
                path.insert(0, self.aggregate_part(kind, i)?);
                outer = Some(built_at(self.tcx, self.body, &BTreeMap::new(), there)?);
            }
            local = into.as_local()?;
        }
        Some((outer?, path))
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
                else { ReturnPart::Field(field.index(), v.name.to_string(), v.fields[field].name.to_string()) }
            }
            _ => return None,
        })
    }

    /// The library's list-form vec! conversion preserves the initialized
    /// array's elements. Find that array by its instantiated type, then ask
    /// Flow for its reaching construction. No macro spelling or row joins.
    fn vector_parts(&self, call: Location, destination: &PlacePhrase) -> Vec<LabelledPart<'tcx>> {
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
                        work.push((p.project_deeper(&[ProjectionElem::Field(i, crate::facts::type_parts::field_ty(self.tcx, self.body, field, args))], self.tcx), seen.clone()));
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
                c.const_.try_to_scalar_int().map(|n| n.to_bits_unchecked().to_string()),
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
        let bits = c.const_.try_to_scalar_int()?.to_bits_unchecked();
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

    fn operand(&self, op: &Operand<'tcx>, at: Location, seen: &BTreeSet<Local>) -> Option<PlacePhrase> {
        match op {
            Operand::Copy(p) | Operand::Move(p) => self.place(*p, at, seen.clone()),
            Operand::Constant(c) => self.constant(c).map(PlacePhrase::code),
            _ => None,
        }
    }

    fn place(&self, p: Place<'tcx>, at: Location, seen: BTreeSet<Local>) -> Option<PlacePhrase> {
        self.place_then(p, at, seen, None)
    }

    /// `place`, then indexed with `index` as the source writes it.
    fn place_then(&self, p: Place<'tcx>, at: Location, mut seen: BTreeSet<Local>, index: Option<&PlacePhrase>) -> Option<PlacePhrase> {
        let tcx = self.tcx;
        if let Some(name) = self.facts.bindings.locals.get(&p.local)
            .filter(|_| !self.facts.value_flow.continuation_bindings.contains(&p.local)) {
            return self.spell_then(PlacePhrase::code(name.clone()), self.body.local_decls[p.local].ty, p.projection, at, &seen, index);
        }
        if !seen.insert(p.local) { return None; }
        // A source-level static has a MIR address local, not a user local.
        if let rustc_middle::mir::LocalInfo::StaticRef { def_id, .. } = self.body.local_decls[p.local].local_info() {
            if let [ProjectionElem::Deref, rest @ ..] = p.projection.as_slice() {
                let ty = self.body.local_decls[p.local].ty.builtin_deref(true)?;
                return self.spell_then(PlacePhrase::code(tcx.def_path_str(*def_id)), ty, rest, at, &seen, index);
            }
        }
        // A temporary: its one definite source on every path here, from the
        // value-flow service. Alternatives or an unknown source name nothing.
        let traced = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
        self.origin_then(p, traced, at, seen, index)
    }

    /// The named slot can already have been overwritten by the time the
    /// staging temporary `traced` reads is installed (tuple swap).
    fn transported(&self, traced: &crate::facts::flow::Traced<'tcx>, source: Place<'tcx>) -> bool {
        traced.via.iter().any(|defined| matches!(
            self.body[defined.block].statements.get(defined.statement_index).map(|s| &s.kind),
            Some(StatementKind::Assign(a)) if matches!(&a.1, Rvalue::Use(Operand::Move(p) | Operand::Copy(p))
                if p.local == source.local && source.projection.starts_with(p.projection.as_slice()))))
    }

    /// The place a reborrow `&mut *t` of a compiler temporary's reference
    /// denotes: the place that reference was taken of, by the value-flow
    /// service (`unsafe { &mut GRID[1][0] }` as a function's result
    /// reborrows `_3 = &mut (*_4)[_5][_7]` three times), cx-rv3-lfC.
    fn reborrowed(&self, p: Place<'tcx>, at: Location) -> Option<PlacePhrase> {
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
    fn contents(&self, p: Place<'tcx>, at: Location) -> Option<PlacePhrase> {
        let traced = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop)).definite()?.clone();
        if let crate::facts::flow::Origin::Place(source) = traced.origin {
            if self.facts.bindings.locals.contains_key(&source.local) {
                let name = self.place(source, at, BTreeSet::new())?;
                return Some(if traced.copied {
                    let mut out = PlacePhrase::lead("a copy of ", name);
                    out.push_plain("'s value");
                    out
                } else {
                    PlacePhrase::lead("the value moved out of ", name)
                });
            }
        }
        if !matches!(traced.origin, crate::facts::flow::Origin::CallResult { .. }) { return None; }
        self.origin(p, traced, at, BTreeSet::from([p.local]))
    }

    /// Name one traced source of the temporary `p` read at `at`.
    fn origin(&self, p: Place<'tcx>, traced: crate::facts::flow::Traced<'tcx>, at: Location, seen: BTreeSet<Local>) -> Option<PlacePhrase> {
        self.origin_then(p, traced, at, seen, None)
    }

    /// `origin`, then indexed with `then` as the source writes it: a place
    /// or a call's result takes the index into its spelling (`v[0]` for
    /// `v: &Vec<T>`), anything else is followed by it.
    fn origin_then(&self, p: Place<'tcx>, traced: crate::facts::flow::Traced<'tcx>, at: Location, seen: BTreeSet<Local>, then: Option<&PlacePhrase>) -> Option<PlacePhrase> {
        let spelt = match traced.origin {
            crate::facts::flow::Origin::Place(source) => source.local != p.local && !self.transported(&traced, source),
            crate::facts::flow::Origin::CallResult { .. } => true,
            _ => false,
        };
        let mut label = self.origin_inner(p, traced, at, seen, then.filter(|_| spelt))?;
        if let Some(index) = then.filter(|_| !spelt) {
            label.push_code("[");
            label.extend(index.clone());
            label.push_code("]");
        }
        Some(label)
    }

    fn origin_inner(&self, p: Place<'tcx>, traced: crate::facts::flow::Traced<'tcx>, at: Location, seen: BTreeSet<Local>, then: Option<&PlacePhrase>) -> Option<PlacePhrase> {
        let tcx = self.tcx;
        match traced.origin {
            crate::facts::flow::Origin::Place(source) if source.local != p.local => {
                let name = self.place_then(source, at, seen, then)?;
                Some(if self.transported(&traced, source) { PlacePhrase::taken_from(name) } else { name })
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
                    let index = self.operand(&args.get(1)?.node, call_at, &seen)?;
                    let indexed = self.place_then(tcx.mk_place_deref(args.first()?.node.place()?), call_at, seen.clone(), Some(&index))?;
                    let elem_ty = destination.ty(self.body, tcx).ty.builtin_deref(true)?;
                    let label = self.spell_then(indexed, elem_ty, rest, at, &seen, then)?;
                    return Some(if reference {
                        PlacePhrase::ref_to(destination.ty(self.body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()), label)
                    } else { label });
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
                    return self.spell_then(PlacePhrase::try_continue_payload(variant, input), *ty, rest, at, &seen, then);
                }
                if occurrence_protocol(tcx, self.body, call_at).is_some() { return None; }
                // The call occurrence and item come from MIR. Do not infer
                // provenance from a source snippet's spelling of the call.
                let callee = self.returned_by(call_at)?;
                self.spell_then(crate::facts::draw_model::result_phrase(&callee), destination.ty(self.body, tcx).ty, &projection, at, &seen, then)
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
                        self.spell(crate::facts::draw_model::result_phrase(&callee), destination.ty(self.body, tcx).ty, &projection, at, &seen)?
                    }
                    _ => return None,
                };
                Some(PlacePhrase::ref_to(mutable, place))
            }
            crate::facts::flow::Origin::New { at: built, what: "cast" } => {
                let StatementKind::Assign(a) = &self.body[built.block].statements.get(built.statement_index)?.kind else { return None };
                let Rvalue::Cast(_, op, ty) = &a.1 else { return None };
                let input = self.operand(op, built, &seen)?;
                Some(PlacePhrase::converted_to(input, student_type(tcx, *ty)))
            }
            _ => None,
        }
    }

    /// #2025: the borrow a deref coercion makes of a Box's contents, `cur =
    /// next` for `next: &Box<List>` and `cur: &List` (MIR `&(*(*next))`),
    /// which the source doesn't write: "the `List` inside next's Box", not
    /// `**next`. `None` for a borrow the source writes (`&**next`) or of
    /// anything but a whole Box's contents.
    fn box_coercion(&self, place: Place<'tcx>, issued: Location, at: Location, seen: &BTreeSet<Local>) -> Option<PlacePhrase> {
        let tcx = self.tcx;
        let StatementKind::Assign(a) = &self.body[issued.block].statements.get(issued.statement_index)?.kind else { return None };
        if !matches!(&a.1, Rvalue::Ref(_, _, borrowed) if *borrowed == place) || self.spelling.is_written(tcx, self.body, issued) { return None; }
        let (ProjectionElem::Deref, rest) = place.projection.split_last()? else { return None };
        let boxed = Place { local: place.local, projection: tcx.mk_place_elems(rest) };
        if !boxed.ty(self.body, tcx).ty.is_box() { return None; }
        let contents = student_type(tcx, place.ty(self.body, tcx).ty);
        // (Through a reference to the Box, `next: &Box<List>`, it is the Box
        // next refers to: "next's Box". Held directly, it is the Box itself.)
        let (owner, via_ref) = match rest.split_last() {
            Some((ProjectionElem::Deref, inner)) => {
                let pointer = Place { local: place.local, projection: tcx.mk_place_elems(inner) };
                if !pointer.ty(self.body, tcx).ty.is_ref() { return None; }
                (self.place(pointer, at, seen.clone())?, true)
            }
            _ => (self.place(boxed, at, seen.clone())?, false),
        };
        Some(PlacePhrase::box_coercion(contents, owner, via_ref))
    }

    /// The place `root.projection`, as the student writes it
    /// (`place_wording`), an index variable named like any other place.
    fn spell(&self, root: PlacePhrase, root_ty: rustc_middle::ty::Ty<'tcx>, projection: &[PlaceElem<'tcx>],
        at: Location, seen: &BTreeSet<Local>) -> Option<PlacePhrase> {
        self.spell_then(root, root_ty, projection, at, seen, None)
    }

    /// `spell`, then indexed with `then` as the source writes it.
    fn spell_then(&self, root: PlacePhrase, root_ty: rustc_middle::ty::Ty<'tcx>, projection: &[PlaceElem<'tcx>],
        at: Location, seen: &BTreeSet<Local>, then: Option<&PlacePhrase>) -> Option<PlacePhrase> {
        let root = Root::phrase(root);
        let index = |local: Local| self.place(Place::from(local), at, seen.clone());
        match then {
            Some(then) => place_wording::spell_indexed_phrase(self.tcx, root, root_ty, projection, Style::CodePhrase(&index), then.clone()),
            None => place_wording::spell_phrase(self.tcx, root, root_ty, projection, Style::CodePhrase(&index)),
        }
    }
}

/// Output of stage 2 (`collect_store_receipts`): the MIR destination/location
/// pairs for value receipts and temporary-borrow stores, used in stage 5 to
/// detect alternative definitions on incomparable CFG legs.
struct StoreReceiptSites<'tcx> {
    receipts: Vec<(Place<'tcx>, Location)>,
    borrow_stores: Vec<(Place<'tcx>, Location)>,
}

/// Stage 1 of `transfers::collect`: translates `facts.value_flow.transfers`
/// operand reads (moves, copies, borrows) into source-side `Transfer` entries.
fn collect_source_transfers<'a, 'tcx>(labels: &Labels<'a, 'tcx>, out: &mut Vec<Transfer>) {
    let tcx = labels.tcx;
    let body = labels.body;
    let facts = labels.facts;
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
        let base_how = if !borrow && tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { how };
        for dest in destinations {
            // The borrowed-place path belongs to the reference's referent,
            // not to a component of an owned destination aggregate.
            if borrow && !matches!(dest, ResultDestination::Argument(..)) { continue; }
            let how = if borrow && base_how == "mut" {
                match dest {
                    ResultDestination::Argument(call, arg, _, Some(path))
                        if !path.is_empty() && argument_part_is_shared_ref(tcx, body, *call, *arg, path) => "shared",
                    _ => base_how,
                }
            } else {
                base_how
            };
            let mut argument_part = Vec::new();
            let (destination_phrase, returned, _) = match dest {
                // Whole-variable returns already have the source and caller
                // on their fact's dot. Keep that established explanation.
                ResultDestination::Return(path, _) if path.is_empty() && op.place().is_some_and(|p| p.as_local().is_some())
                    && facts.rows.iter().flat_map(|r| &r.facts).any(|ev| ev.occurrence.at == at
                        && matches!(&ev.fact, Fact::Copy { .. } | Fact::Move { .. })
                        && matches!(ev.dest, Some(crate::facts::schema::FactDest::Return))) => continue,
                ResultDestination::Return(path, _) if !body.return_ty().is_unit() => (
                    if path.is_empty() { PlacePhrase::plain("the caller") }
                    else { place_wording::component_phrase(PlacePhrase::plain("the return value for the caller"), path) },
                    true, Some("the return value for the caller".to_owned()),
                ),
                ResultDestination::Binding(local, path, _) => {
                    let Some(name) = facts.bindings.locals.get(local) else { continue };
                    (place_wording::component_phrase(PlacePhrase::code(name.clone()), path), false, Some(name.clone()))
                }
                ResultDestination::Argument(call, _, _, path) => {
                    let TerminatorKind::Call { fn_span, .. } = &body[call.block].terminator().kind else { continue };
                    // (CR16, D13: a string literal pattern's comparison,
                    // which the student never wrote, receives nothing.)
                    if occurrence_protocol(tcx, body, *call) == Some("pattern") { continue; }
                    let component = path.as_ref().filter(|p| !p.is_empty());
                    // A static address has no lending local or borrow
                    // arrow. Do not give its argument transfer to an
                    // unrelated local on the same row.
                    let static_address = borrow && matches!(body.local_decls[source.local].local_info(), rustc_middle::mir::LocalInfo::StaticRef { .. });
                    // (r57k1 A1: a reference that is a part of what a `for`
                    // loop iterates over, `for (x, y) in [(&e, &g)]`:
                    // into_iter takes the array by value, and the reference
                    // is a component of it, never passed by reference itself.
                    // A copy or move into it is said as going into the loop's
                    // iterator, which holds it, `for i in 0..n`.)
                    if let (Some(path), Some("for-loop"), true) = (component, occurrence_protocol(tcx, body, *call), borrow) {
                        if static_address { continue; }
                        argument_part = path.clone();
                        (place_wording::component_phrase(PlacePhrase::plain("the value the ").with_code("for").with_plain(" loop iterates over"), path), false, None)
                    } else {
                        let Some(callee) = labels.call(*call) else { continue };
                        // (r57k1 A1: into an aggregate the student wrote
                        // inside the macro call, `vec![(&m, &n)]`: the macro
                        // gets the tuple, not the reference.)
                        let written = (fn_span.from_expansion() && path.as_ref().is_none_or(|p| !p.is_empty()))
                            .then(|| labels.written_aggregate(at)).flatten();
                        if let Some((built, parts)) = written {
                            if static_address { continue; }
                            argument_part = parts.clone();
                            (place_wording::component_phrase(built.noun_phrase().with_plain(" passed to ").with(callee), &parts), false, None)
                        }
                        else if occurrence_protocol(tcx, body, *call) == Some("closure-call") {
                            // The tuple is the Fn ABI, but the components
                            // inside each argument belong to the student.
                            if let Some([ReturnPart::Tuple(_), inner @ ..])=component.map(Vec::as_slice) {
                                argument_part.extend_from_slice(inner);
                            }
                            (callee,false,None)
                        }
                        else if fn_span.from_expansion() { (callee, false, None) }
                        // A written call's direct argument is its operand's own
                        // move or copy. A component of an aggregate built for the
                        // argument is not: name the component the read fills.
                        // (r57k1 A1: the whole component value flow traced it
                        // into, through branch values, reborrows and nested
                        // aggregates, `push((if c { r } else { &b }, &c))`,
                        // `extend([(&a, &mut b)])`, not only one level.)
                        else {
                            let Some(path) = component else { continue };
                            if static_address { continue; }
                            argument_part = path.clone();
                            (place_wording::component_phrase(PlacePhrase::lead("the argument passed to ", callee), path), false, None)
                        }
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
                ResultDestination::Argument(call, arg, _, _) => {
                    proof.argument = Some(*arg);
                    proof.destination_component.extend(argument_part);
                    *call
                },
            };
            proof.final_at = Some(target_at);
            proof.store = body[target_at.block].statements.get(target_at.statement_index).and_then(|st|
                if let StatementKind::Assign(a) = &st.kind { Some(PlaceId::new(tcx, a.0)) } else { None });
            out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: None, at, local: source.local, column,
                source: label.to_plain(), source_phrase: label.clone(),
                destination: destination_phrase.to_plain(),
                how, reference: ty.is_ref() && !borrow, returned, source_side: true, alternative: false,
                staged: matches!(dest, ResultDestination::Binding(_, _, store) if *store != at), occurrence: None, input: None, input_column: None});
        }
    }
}

/// Stage 2 of `transfers::collect`: scans MIR `Assign` statements in `runs` to
/// emit temporary-borrow `holds`, store receipts, cast/return receipts, and
/// carried-field transfers, returning the receipt and borrow-store sites.
fn collect_store_receipts<'a, 'tcx>(
    labels: &Labels<'a, 'tcx>,
    runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    out: &mut Vec<Transfer>,
) -> StoreReceiptSites<'tcx> {
    let tcx = labels.tcx;
    let body = labels.body;
    let facts = labels.facts;
    // Receipts name the value at the *store*, rather than claiming a
    // branch's temporary value is already in a binding before the join.
    let mut receipts = Vec::new();
    let mut borrow_stores = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !runs.contains(&bb) { continue; }
        for (i, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            let borrowed = if let Rvalue::Ref(_, kind, p) = a.1 {
                labels.place(p, Location { block: bb, statement_index: i }, BTreeSet::new())
                    .or_else(|| labels.reborrowed(p, Location { block: bb, statement_index: i }))
                    .map(|name| PlacePhrase::ref_to(matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }), name))
            } else { None };
            // A binding that borrows (part of) a compiler temporary: what that
            // temporary holds, from Flow at the borrow. Its loan is the
            // fact's; this names only the referent's contents.
            if let Rvalue::Ref(_, _, p) = a.1 {
                let at = Location { block: bb, statement_index: i };
                if a.0.local != RETURN_PLACE && !p.is_indirect() && !facts.bindings.locals.contains_key(&p.local)
                    && !matches!(body.local_decls[p.local].local_info(), rustc_middle::mir::LocalInfo::StaticRef { .. }) {
                    if let (Some(column), Some(referent), Some(contents)) = (column_of_place(tcx, facts, a.0),
                        super::reference_place_phrase(tcx, body, facts, p), labels.contents(p, at)) {
                        let proof = TransportProof { read: Some(at), source: Some(PlaceId::new(tcx, p)),
                            store: Some(PlaceId::new(tcx, a.0)), ..Default::default() };
                        borrow_stores.push((a.0, at));
                        out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: None, at, local: a.0.local, column,
                            source: contents.to_plain(), source_phrase: contents,
                            destination: referent.to_plain(),
                            how: "holds", reference: false, returned: false,
                            source_side: false, alternative: false, staged: false, occurrence: None, input: None, input_column: None});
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
            let destination = if returned { PlacePhrase::plain("the caller") } else {
                let Some(destination) = labels.place(dest, at, BTreeSet::new()) else { continue }; destination
            };
            // (A part of the returned value is part of the return value, not
            // of "the caller": `element 0 of the return value for the caller`.)
            let root = if returned { PlacePhrase::plain("the return value for the caller") } else { destination.clone() };
            let mut parts = match op {
                Some(op) => labels.parts(op, at, &root, &mut BTreeSet::new()),
                None if borrowed.is_some() => {
                    let Rvalue::Ref(_, _, place) = a.1 else { unreachable!() };
                    vec![(borrowed.unwrap(), destination.clone(), dest.ty(body, tcx).ty,
                        TransportProof { read: Some(at), source: Some(PlaceId::new(tcx, place)), ..Default::default() })]
                }
                None => labels.aggregate(at, &root, &mut BTreeSet::new()),
            };
            // (txp1 item 6: the returned value, or an operand of it, an
            // operator's result, `Ok(n * 2)`: "the value computed from
            // `n * 2`", homed on the binding it reads.)
            if returned {
                match (op, &a.1) {
                    (Some(op), _) if parts.is_empty() => parts.extend(labels.computed(op, at, &root)),
                    (None, Rvalue::Aggregate(kind, ops)) => for (i, op) in ops.iter().enumerate() {
                        if parts.iter().any(|(_, _, _, proof)| proof.operand == Some(i)) { continue; }
                        let Some(component) = labels.aggregate_part(kind, i) else { continue };
                        let comp = place_wording::component_phrase(root.clone(), std::slice::from_ref(&component));
                        if let Some((src, dst, ty, mut proof)) = labels.computed(op, at, &comp) {
                            proof.operand = Some(i);
                            proof.destination_component.insert(0, component);
                            parts.push((src, dst, ty, proof));
                        }
                    },
                    _ => {}
                }
            }
            for (_, part, _, _) in &mut parts { if returned && *part == root { part.clone_from(&destination); } }
            if let Rvalue::Cast(_, _, ty) = &a.1 {
                for (source, _, source_ty, _) in &mut parts {
                    let prev = std::mem::take(source);
                    *source = PlacePhrase::converted_to(prev, student_type(tcx, *ty));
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
            // (d46r1: the drawn column the part reads or borrows, by MIR
            // flow: `m` for a returned `&*m`; none for a literal, a call's
            // result or an operator's.)
            // (And that place's own column, `x.n`, when it has one.)
            let column_local = |q: Place<'tcx>| column_of_place(tcx, facts, Place::from(q.local))
                .map(|_| (q.local, column_of_place(tcx, facts, q).filter(|_| !q.projection.is_empty())));
            let input_of = |p: Place<'tcx>, at: Location| column_local(p).or_else(|| {
                let v = labels.flow.flow.value(p, at, crate::facts::flow::Stop::At(&labels.stop)).definite().cloned()?;
                match v.origin {
                    crate::facts::flow::Origin::Place(q) => column_local(q),
                    crate::facts::flow::Origin::Borrow { referent, .. } => match *referent {
                        crate::facts::flow::Origin::Place(q) => column_local(q),
                        _ => None,
                    },
                    _ => None,
                }
            });
            for (source_phrase, destination_phrase, ty, proof) in parts {
                let read: Option<Place<'tcx>> = match (&a.1, proof.operand) {
                    (Rvalue::Aggregate(_, ops), Some(i)) => ops.iter().nth(i).and_then(Operand::place),
                    (Rvalue::Ref(_, _, place), _) => Some(*place),
                    _ => op.and_then(Operand::place),
                };
                // (A part of a nested aggregate, `r` in `Some((r, gate?))`:
                // its own operand, where it is read.)
                let (input, input_column) = read.and_then(|p| input_of(p, at)).or_else(|| proof.source.as_ref()
                    .and_then(|p| input_of(Place::from(p.local), proof.read.unwrap_or(at)))).map_or((None, None), |(l, c)| (Some(l), c));
                let alternative = proof.selected_by.is_some();
                let (source_phrase, _) = match &copied { Some((y, local)) if !alternative => (y.clone(), Some(*local)), _ => (source_phrase, None) };
                out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: None, at, local: dest.local, column: column.clone(),
                    source: source_phrase.to_plain(), source_phrase,
                    destination: destination_phrase.to_plain(),
                    how: if returned { "return" } else if matches!(op, Some(Operand::Constant(_))) { "constant" }
                        else if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { "move" },
                    reference: ty.is_ref(), returned, source_side: false, alternative, staged: false, occurrence: None, input, input_column});
            }
            // A whole aggregate's move also carries every displayed field.
            // Keep the field's typed path at the receiver; a Copy field in a
            // non-Copy aggregate is carried by that move, not independently
            // copied out of the original slot.
            // (txfix14: a temporary the student never named that MIR built
            // as an aggregate in place, `g2 = Holder { n: 2, ..g }`'s
            // `_t = Holder { r: copy g.r, .. }; g2 = move _t`: a field whose
            // operand was a copy didn't travel with any moved value; g still
            // holds it, and its own transfer says the copy. Fields the
            // aggregate's operands moved in do travel with `_t`.)
            let copied_into_aggregate = |p: &Place<'tcx>, suffix: &[PlaceElem<'tcx>]| {
                let [ProjectionElem::Field(f, _), ..] = suffix else { return false };
                p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local)
                    && body.basic_blocks.iter().flat_map(|d| &d.statements).any(|st| match &st.kind {
                        StatementKind::Assign(b) if b.0.as_local() == Some(p.local) => match &b.1 {
                            Rvalue::Aggregate(_, ops) => matches!(ops.get(*f), Some(Operand::Copy(_))),
                            _ => false,
                        },
                        _ => false,
                    })
            };
            if let Rvalue::Use(Operand::Move(source)) = &a.1 {
                if !tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty)) {
                    let prefix = PlaceId::new(tcx, dest);
                    for (p, column) in &facts.projected_columns {
                        if p.local != dest.local { continue; }
                        if p.projection.len() <= prefix.projection.len() || !p.projection.starts_with(&prefix.projection) { continue; }
                        let Some(target) = mir_place(tcx, body, p) else { continue };
                        let suffix = &target.projection[dest.projection.len()..];
                        if copied_into_aggregate(source, suffix) { continue; }
                        // (#2024: past a reference, the data is the
                        // referent's, not part of the moved value: moving
                        // `n: &mut Node` moves the reference, and n.next
                        // stays where it is. A Box's payload is owned by
                        // the Box, so it does travel with it.)
                        let behind_reference = target.iter_projections().skip(dest.projection.len())
                            .any(|(base, step)| step == ProjectionElem::Deref && !base.ty(body, tcx).ty.is_box());
                        if behind_reference { continue; }
                        let from = source.same_part(suffix, body, tcx);
                        let mut proof = labels.proof(&Operand::Move(*source), at);
                        proof.selected = Some(PlaceId::new(tcx, from));
                        proof.store = Some(p.clone());
                        proof.final_at = Some(at);
                        let Some(source_phrase) = labels.place(from, at, BTreeSet::new()) else { continue };
                        let Some(destination_phrase) = labels.place(target, at, BTreeSet::new()) else { continue };
                        out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: None, at, local: dest.local,
                            column: column.clone(),
                            source: source_phrase.to_plain(), source_phrase,
                            destination: destination_phrase.to_plain(),
                            how: "carried", reference: target.ty(body, tcx).ty.is_ref(),
                            returned: false, source_side: false, alternative: false, staged: false, occurrence: None, input: None, input_column: None});
                    }
                }
            }
        }
    }
    StoreReceiptSites { receipts, borrow_stores }
}

/// Stage 3 of `transfers::collect`: scans MIR `Call` terminators in `runs` to
/// emit expansion-call argument transfers, `vec!` element parts, and direct or
/// staged call-result receipts.
fn collect_call_transfers<'a, 'tcx>(
    labels: &Labels<'a, 'tcx>,
    runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    out: &mut Vec<Transfer>,
) {
    let tcx = labels.tcx;
    let body = labels.body;
    let facts = labels.facts;
    let flow = labels.flow;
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
                let named = match origin {
                    crate::facts::flow::Origin::Borrow { referent, .. } => match &**referent {
                        crate::facts::flow::Origin::Place(p) if column_of_place(tcx, facts, *p).is_some() => Some(*p),
                        _ => None,
                    },
                    crate::facts::flow::Origin::Place(p) if column_of_place(tcx, facts, *p).is_some() => Some(*p),
                    _ => None,
                };
                let named_input = named.is_some();
                // (A field with a column of its own, `x.n`: that column first.)
                let input = named.map(|p| p.local);
                let input_column = named.filter(|p| !p.projection.is_empty()).and_then(|p| column_of_place(tcx, facts, p));
                if let Some(producer) = producer {
                    if !matches!(&body[producer.block].terminator().kind, TerminatorKind::Call { fn_span, .. } if !fn_span.from_expansion()) { continue; }
                } else if !named_input { continue; }
                let Some(source_phrase) = labels.operand(&arg.node, call, &BTreeSet::new()) else { continue };
                // (A call the `?` or `for` the student wrote makes, `branch`
                // or `into_iter`, is the construct itself, D22.)
                let destination = match occurrence_protocol(tcx, body, call) {
                    Some("try") => Some((TRY_OPERATOR.to_owned(), PlacePhrase::try_operator())),
                    Some("for-loop") => Some((FOR_LOOP.to_owned(), PlacePhrase::for_loop())),
                    _ => callee_name(tcx, func, *fn_span).map(|n| (n.clone(), PlacePhrase::code(n))),
                };
                let Some((destination, _)) = destination else { continue };
                let mut proof = labels.proof(&arg.node, call);
                proof.argument = Some(arg_slot);
                proof.final_at = Some(call);
                out.push(Transfer { proof, row: 0, leg: Leg::default(), producer, at: call, local: dest.local,
                    column: String::new(), source: source_phrase.to_plain(), source_phrase,
                    destination, how: "argument", reference: arg.node.ty(body, tcx).is_ref(),
                    returned: false, source_side: false, alternative: false, staged: false, occurrence: None, input, input_column});
            }
        }
        let ty = dest.ty(body, tcx).ty;
        if ty.is_unit() { continue; }
        let Some(callee) = labels.returned_by(call) else { continue };
        let mut targets = Vec::new();
        if dest.local == RETURN_PLACE {
            targets.push((call, RETURN_PLACE, String::new(), PlacePhrase::plain("the caller"), Vec::new()));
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
                    targets.push((store, local, column, place_wording::component_phrase(PlacePhrase::code(name.clone()), &path), path));
                }
            }
        }
        for (at, local, column, destination_phrase, path) in targets {
            let alternative = at != call && flow.flow.operands(at).iter().any(|(_, p)|
                flow.flow.contains_result(*p, at, call, crate::facts::flow::Stop::At(&labels.stop)).is_some()
                    && flow.flow.value(*p, at, crate::facts::flow::Stop::At(&labels.stop)).definite().is_none());
            // (A returned `vec!`'s elements are its `Vec`'s, not the caller's:
            // "element 0 of the `Vec` that `vec!` creates", which is returned.)
            let elements_of = if local == RETURN_PLACE { PlacePhrase::vec_created() } else { destination_phrase.clone() };
            for (source_phrase, target_phrase, part_ty, mut proof) in labels.vector_parts(call, &elements_of) {
                // (Stored after a join: the producing call's path selects it.)
                if at != call { proof.selected_by = Some(vec![call]); }
                out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: Some(call), at, local, column: column.clone(),
                    source: source_phrase.to_plain(), source_phrase,
                    destination: target_phrase.to_plain(),
                    how: if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(part_ty)) { "copy" } else { "move" },
                    reference: part_ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false, occurrence: None, input: None, input_column: None});
            }
            let store = body[at.block].statements.get(at.statement_index).and_then(|s| match &s.kind {
                StatementKind::Assign(a) => Some(PlaceId::new(tcx, a.0)), _ => None,
            }).or_else(|| (at == call).then(|| PlaceId::new(tcx, *dest)));
            let proof = TransportProof { producer: Some(call), selected: Some(PlaceId::new(tcx, *dest)),
                store, final_at: Some(at), destination_component: path, ..Default::default() };
            // The producer occurrence explains a staged result on its own
            // path. A join's binding span can start before that call runs.
            let staged = at != call;
            let source_phrase = crate::facts::draw_model::result_phrase(&callee);
            out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: Some(call), at: call, local,
                column: if staged { String::new() } else { column },
                source: crate::facts::draw_model::result_label(&callee), source_phrase,
                destination: destination_phrase.to_plain(),
                how: if local == RETURN_PLACE { "return" } else { "receipt" }, reference: ty.is_ref(), returned: local == RETURN_PLACE,
                source_side: false, alternative: alternative && !staged, staged, occurrence: None, input: None, input_column: None});
        }
    }
}

/// Stage 4 of `transfers::collect`: translates `facts.iterators` collection-to-item
/// loop bindings into `Transfer` records.
fn collect_iterator_transfers<'a, 'tcx>(labels: &Labels<'a, 'tcx>, out: &mut Vec<Transfer>) {
    let tcx = labels.tcx;
    let body = labels.body;
    let facts = labels.facts;
    // IteratorStorage proves the standard collection-to-item relationship.
    // Arbitrary IntoIterator implementations can manufacture unrelated items.
    for iter in &facts.iterators {
        if !iter.collection && !iter.direct_items { continue; }
        let Some(head) = &iter.head else { continue };
        for binding in &iter.bindings {
            let Some(part) = &binding.part else { continue };
            let Some(column) = column_of_place(tcx, facts, Place::from(binding.local)) else { continue };
            let ty = body.local_decls[binding.local].ty;
            let base = PlacePhrase::lead("each yielded element of ", PlacePhrase::code(head.place.name.clone()));
            let source_phrase = if part.is_empty() { base }
                else {
                    // (A part `.0.name`, in words: "field name of field 0 of each
                    // element of v", never the bare path run into "the .0 part".)
                    part.split('.').filter(|f| !f.is_empty()).fold(base, |inner, field| {
                        let mut out = PlacePhrase::plain("field ");
                        out.push_code(field.to_owned());
                        out.push_plain(" of ");
                        out.extend(inner);
                        out
                    })
                };
            let proof = match body[binding.at.block].statements.get(binding.at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => match &a.1 {
                    Rvalue::Use(op) => labels.proof(op, binding.at),
                    Rvalue::Ref(_, _, p) => labels.proof(&Operand::Copy(*p), binding.at),
                    _ => TransportProof::default(),
                },
                _ => TransportProof::default(),
            };
            out.push(Transfer { proof, row: 0, leg: Leg::default(), producer: Some(iter.next), at: binding.at, local: binding.local,
                destination: column.clone(), column,
                source: source_phrase.to_plain(), source_phrase,
                how: match binding.access {
                    _ if iter.borrows_collection && ty.is_ref() && binding.derefs == 0 =>
                        if ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" },
                    IteratorInput::Shared => "shared", IteratorInput::Mutable => "mut",
                    _ if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) => "copy",
                    _ => "move",
                }, reference: ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false, occurrence: None, input: None, input_column: None});
        }
    }
}

/// Stage 5 of `transfers::collect`: assigns rows, legs, alternative flags,
/// multiline aggregate build rows, CR30 return-receipt deduplication, same-row
/// sequential occurrence tags, and `selected_by` leg specialization.
fn finalize_transfers<'a, 'tcx>(
    labels: &Labels<'a, 'tcx>,
    sites: &StoreReceiptSites<'tcx>,
    out: &mut Vec<Transfer>,
) {
    let tcx = labels.tcx;
    let body = labels.body;
    let facts = labels.facts;
    // Different definitions of the same MIR place on incomparable CFG legs
    // may share one drawn dot (notably or-patterns). State their sources as
    // possibilities; do not imply that every alternative copy runs.
    // A leg's arms, outer first (samples list them in either order): the
    // same path is one label, said as the dot's own path qualifiers are.
    let outer_first = |leg: &[SourceArm]| {
        let mut arms = leg.to_vec();
        // (txfix14: two branches neither of which is inside the other, a
        // `let … else` and a later `if`, in source order: samples list them
        // in either order, and one path must get one label.)
        arms.sort_by_key(|arm| (leg.iter().filter(|other| tcx.hir_parent_id_iter(arm.branch).any(|p| p == other.branch)).count(),
            tcx.hir_span(arm.branch).lo(), arm.index));
        leg_label(&arms)
    };
    // The legs each location and each block is sampled on.
    let sampled = std::cell::OnceCell::new();
    let legs_of = || sampled.get_or_init(|| {
        let mut labels: rustc_data_structures::fx::FxHashMap<&[SourceArm], Leg> = Default::default();
        let (mut at, mut blocks): (BTreeMap<Location, BTreeSet<Leg>>, BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<Leg>>) = Default::default();
        for s in &facts.legs.samples {
            let leg = labels.entry(&s.leg).or_insert_with(|| outer_first(&s.leg));
            for l in point_locations(s.output) { if !at.get(&l).is_some_and(|legs| legs.contains(leg)) { at.entry(l).or_default().insert(leg.clone()); } }
            if let SegmentPoint::Before(l) | SegmentPoint::After(l) = s.output {
                if !blocks.get(&l.block).is_some_and(|legs| legs.contains(leg)) { blocks.entry(l.block).or_default().insert(leg.clone()); }
            }
        }
        (at, blocks)
    });
    let only = |legs: Option<&BTreeSet<Leg>>| legs.filter(|legs| legs.len() == 1).and_then(|legs| legs.first().cloned());
    let leg_at = |at: Location| only(legs_of().0.get(&at));
    // (A definition with no sample of its own is on its block's leg.)
    let block_leg = |at: Location| leg_at(at).or_else(|| only(legs_of().1.get(&at.block)));
    let dominators = body.basic_blocks.dominators();
    let alternatives: BTreeSet<_> = sites.receipts.iter().filter_map(|&(dest, at)|
        sites.receipts.iter().any(|&(place, there)| dest == place
            && !dominators.dominates(at.block, there.block) && !dominators.dominates(there.block, at.block))
            .then_some(at)).collect();
    // (Likewise a binding borrowing one of several temporaries' parts.)
    let borrowed_alternatives: BTreeSet<_> = sites.borrow_stores.iter().filter_map(|&(dest, at)|
        sites.receipts.iter().chain(&sites.borrow_stores).any(|&(place, there)| dest == place
            && !dominators.dominates(at.block, there.block) && !dominators.dominates(there.block, at.block))
            .then_some(at)).collect();
    for transfer in out.iter_mut() {
        transfer.alternative |= alternatives.contains(&transfer.at)
            || transfer.how == "holds" && borrowed_alternatives.contains(&transfer.at);
        transfer.producer = transfer.producer.clone().or_else(|| transfer.proof.producer.clone());
        if transfer.proof.final_at.is_none() {
            transfer.proof.final_at = Some(transfer.at);
            transfer.proof.store = match body[transfer.at.block].statements.get(transfer.at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => Some(PlaceId::new(tcx, a.0)),
                None => match &body[transfer.at.block].terminator().kind {
                    TerminatorKind::Call { destination, .. } => Some(PlaceId::new(tcx, *destination)), _ => None,
                },
                _ => None,
            };
        }
        transfer.row = tcx.row_of(body.source_info(transfer.at).span.source_callsite()).0;
        // (txfix29 C038: a staged transfer at a location no sample has, the
        // reborrow `_31 = &(*_32)` of a call's result in one arm of `if flag
        // { h.r = pick(..); } else { h.r = &a; }`, is on its block's leg, as
        // a selected definition is below: its "value being prepared" is
        // that arm's, never every path's.)
        if let Some(leg) = leg_at(transfer.at).or_else(|| block_leg(transfer.at).filter(|_| transfer.staged)) { transfer.leg = leg; }
    }
    // A macro operand can be reached both from the Index receiver
    // and the reborrow of its result. The receiver went to Index.
    // Keep the reborrow as the transfer to the consuming argument.
    let receivers: BTreeSet<_> = out.iter().filter_map(|t| {
        let call = t.producer?;
        if !t.source_side || !matches!(t.how, "shared" | "mut") || occurrence_protocol(tcx, body, call) != Some("index") { return None; }
        let TerminatorKind::Call { args, .. } = &body[call.block].terminator().kind else { return None };
        let receiver = args.first()?.node.place()?;
        let source = labels.flow.flow.value(receiver, call, crate::facts::flow::Stop::At(&labels.stop));
        let sites = source.definite()?.via.clone();
        Some((t.proof.final_at?, t.proof.argument?, sites))
    }).collect();
    out.retain(|t| !t.source_side || !matches!(t.how, "shared" | "mut") || !receivers.iter().any(|(call, arg, sites)|
        t.proof.final_at == Some(*call) && t.proof.argument == Some(*arg) && sites.contains(&t.at)));
    // An aggregate is built after the operands it reads are evaluated: a
    // struct literal over several rows (`User {\n active: true,\n username,\n
    // email,\n }`) is built where its last operand is taken, so its
    // transports are said there, never on the literal's first row, before
    // the moves they carry (D46). The row is the latest of the reaching
    // definitions of its operands that lie in its own span and run before
    // it on every path.
    let line = |at: Location| tcx.row_of(body.source_info(at).span.source_callsite()).0;
    let mut built: BTreeMap<Location, usize> = BTreeMap::new();
    for transfer in out.iter() {
        let Some(StatementKind::Assign(a)) = body[transfer.at.block].statements.get(transfer.at.statement_index).map(|s| &s.kind) else { continue };
        if !matches!(a.1, Rvalue::Aggregate(..)) { continue; }
        let span = body.source_info(transfer.at).span.source_callsite();
        let last = tcx.end_row_of(span).0;
        let row = transfer.proof.definitions.iter().copied()
            .filter(|&d| d.dominates(transfer.at, dominators) && span.contains(body.source_info(d).span.source_callsite()))
            .map(line).filter(|&r| r <= last).max();
        if let Some(row) = row {
            let at = built.entry(transfer.at).or_insert(row);
            *at = (*at).max(row);
        }
    }
    for transfer in out.iter_mut() {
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
    let explained: BTreeSet<(Location, String, String, usize)> = out.iter().filter(|t| t.source_side && t.returned)
        .filter_map(|t| Some((t.proof.final_at.clone()?, format!("the value previously taken from {}", t.source), t.destination.clone(), line(t.at))))
        .collect();
    out.retain(|t| t.source_side || t.how != "return"
        || !explained.contains(&(t.at, t.source.clone(), t.destination.clone(), receipt_row(t))));
    // The same transport at distinct positions on one row, each running
    // before the next: distinct occurrences, each said where it is. (Only on
    // its own row: a mark never names a later one, G6.)
    let site = |t: &Transfer| {
        let at = t.producer.unwrap_or(t.at);
        let (row, col) = tcx.start_of(body.source_info(at).span.source_callsite());
        (row.0, col)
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
    let mut selected: BTreeMap<(Location, String), Vec<usize>> = BTreeMap::new();
    for (i, transfer) in out.iter().enumerate() {
        if transfer.proof.selected_by.is_some() { selected.entry((transfer.at, transfer.destination.clone())).or_default().push(i); }
    }
    for indices in selected.values() {
        let own = &out[indices[0]].leg;
        let paths: Vec<_> = indices.iter().map(|&i| out[i].proof.selected_by.iter().flatten()
            .find_map(|&at| block_leg(at).filter(|leg| leg != own))).collect();
        let arms = |leg: &Leg| leg.0.clone();
        let distinct = paths.iter().all(|p| p.as_ref().is_some_and(|p| p != own && arms(p).starts_with(&arms(own))))
            && paths.iter().enumerate().all(|(i, a)| paths.iter().skip(i + 1).all(|b| {
                let (a, b) = (arms(a.as_ref().unwrap_or(&Leg::default())), arms(b.as_ref().unwrap_or(&Leg::default())));
                !a.starts_with(&b) && !b.starts_with(&a)
            }));
        if !distinct { continue; }
        for (&i, path) in indices.iter().zip(paths) {
            out[i].leg = path.unwrap();
            out[i].alternative = false;
        }
    }
}

pub(crate) fn collect<'a, 'tcx>(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, facts: &'a BodyFacts, flow: &'a ModelFlow<'a, 'tcx>) -> Vec<Transfer> {
    let stop = facts.bindings.locals.keys().copied().filter(|l| !facts.value_flow.continuation_bindings.contains(l)).collect();
    let labels = Labels { tcx, body, facts, flow, stop, spelling: crate::facts::borrow_spelling::BorrowSpelling::collect(tcx, body.source.def_id().expect_local()) };
    let runs = running_blocks(body);
    let mut out = Vec::new();
    collect_source_transfers(&labels, &mut out);
    let sites = collect_store_receipts(&labels, &runs, &mut out);
    collect_call_transfers(&labels, &runs, &mut out);
    collect_iterator_transfers(&labels, &mut out);
    finalize_transfers(&labels, &sites, &mut out);
    out
}

/// Whether the destination component `path` inside call `call`'s argument `arg`
/// has a final MIR type that is a shared reference (`&T`, not `&mut T`).
/// Used so `&mut b` coerced to `&i32` inside `v.push((&mut a, &mut b))` reports
/// the stored field as a shared reference rather than mutable.
fn argument_part_is_shared_ref<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    call: Location,
    arg: usize,
    path: &[ReturnPart],
) -> bool {
    let TerminatorKind::Call { args, .. } = &body[call.block].terminator().kind else {
        return false;
    };
    let Some(mut ty) = args.get(arg).map(|a| a.node.ty(body, tcx)) else {
        return false;
    };
    for step in path {
        ty = match (step, ty.kind()) {
            (ReturnPart::Tuple(i), rustc_middle::ty::TyKind::Tuple(tys)) => match tys.get(*i) {
                Some(&t) => t,
                None => return false,
            },
            (ReturnPart::Array(_), rustc_middle::ty::TyKind::Array(elem, _) | rustc_middle::ty::TyKind::Slice(elem)) => *elem,
            (ReturnPart::Field(i, _, _), rustc_middle::ty::TyKind::Adt(adt, substs)) if !adt.is_enum() => {
                match adt.non_enum_variant().fields.get(rustc_abi::FieldIdx::from_usize(*i)) {
                    Some(f) => crate::facts::type_parts::field_ty(tcx, body, f, substs),
                    None => return false,
                }
            }
            (ReturnPart::Variant(vname, i, _), rustc_middle::ty::TyKind::Adt(adt, substs)) if adt.is_enum() => {
                match adt.variants().iter().find(|v| v.name.as_str() == vname)
                    .and_then(|v| v.fields.get(rustc_abi::FieldIdx::from_usize(*i)))
                {
                    Some(f) => crate::facts::type_parts::field_ty(tcx, body, f, substs),
                    None => return false,
                }
            }
            _ => return false,
        };
    }
    matches!(ty.kind(), rustc_middle::ty::TyKind::Ref(_, _, rustc_middle::ty::Mutability::Not))
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}
