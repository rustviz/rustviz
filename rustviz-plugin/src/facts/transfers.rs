//! Copy receipts and returned operands, retaining their MIR occurrence and
//! aggregate component. These are explanations on existing model boundaries;
//! they do not introduce a second set of drawing events.
use super::*;
use crate::facts::value_flow::{OperandEffect, ResultDestination, ReturnPart};
use crate::facts::schema::IteratorInput;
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
}

/// A type as the student would write it: no inference regions (`'?5`)
/// and no module paths the program didn't spell (`Box<dyn Fn(i32)>`).
fn student_type<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> String {
    rustc_middle::ty::print::with_forced_trimmed_paths!(tcx.erase_and_anonymize_regions(ty).to_string())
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

struct Labels<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    facts: &'a BodyFacts,
    flow: &'a ModelFlow<'a, 'tcx>,
    /// Where a temporary's source is named: the displayed bindings, without
    /// the desugared continuation bindings (named through what they hold).
    stop: BTreeSet<Local>,
}

impl<'tcx> Labels<'_, 'tcx> {
    fn proof(&self, op: &Operand<'tcx>, at: Location) -> TransportProof {
        let mut proof = TransportProof { read: Some(format!("{at:?}")), source: op.place().map(|p| TransientPlace::new(self.tcx, p)), ..Default::default() };
        if let Some(p) = op.place() {
            let value = self.flow.flow.value(p, at, crate::facts::flow::Stop::At(&self.stop));
            if let Some(v) = value.definite() {
                proof.producer = v.origin.call().map(|at| format!("{at:?}"));
                proof.definitions = v.via.iter().map(|at| format!("{at:?}")).collect();
                let selected = match &v.origin {
                    crate::facts::flow::Origin::Place(p) | crate::facts::flow::Origin::Temporary(p) => Some(*p),
                    crate::facts::flow::Origin::CallResult { call, projection } => match &self.body[call.block].terminator().kind {
                        TerminatorKind::Call { destination, .. } => Some(destination.project_deeper(projection, self.tcx)),
                        _ => None,
                    },
                    _ => None,
                };
                proof.selected = selected.map(|p| TransientPlace::new(self.tcx, p));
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
            return Some(format!("{}()", self.place(receiver, at, BTreeSet::new())?));
        }
        if occurrence_protocol(self.tcx, self.body, at).is_some() { return None; }
        if fn_span.from_expansion() { return callee_name(self.tcx, func, *fn_span); }
        if let Some((def, _)) = func.const_fn_def() { return Some(format!("{}()", self.tcx.item_name(def))); }
        let value = self.flow.flow.value(func.place()?, at, crate::facts::flow::Stop::At(&self.stop));
        let crate::facts::flow::Origin::Place(source) = value.definite()?.origin else { return None };
        Some(format!("{}()", self.place(source, at, BTreeSet::new())?))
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
        let Some(crate::facts::flow::Traced { origin: crate::facts::flow::Origin::New { at: built, what: "aggregate" }, .. }) = value.definite() else { return Vec::new() };
        if !seen.insert(*built) { return Vec::new(); }
        let result = self.aggregate(*built, destination, seen);
        seen.remove(built);
        result
    }

    fn aggregate(&self, at: Location, destination: &str, seen: &mut BTreeSet<Location>)
        -> Vec<LabelledPart<'tcx>> {
        let Some(StatementKind::Assign(a)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return Vec::new() };
        let Rvalue::Aggregate(kind, ops) = &a.1 else { return Vec::new() };
        let mut result = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            use rustc_middle::mir::AggregateKind;
            let part = match **kind {
                AggregateKind::Array(_) => ReturnPart::Array(i),
                AggregateKind::Tuple => ReturnPart::Tuple(i),
                AggregateKind::Adt(def, variant, _, _, active) => {
                    let adt = self.tcx.adt_def(def);
                    let v = adt.variant(variant);
                    let field = active.unwrap_or_else(|| i.into());
                    if adt.is_enum() { ReturnPart::Variant(v.name.to_string(), field.index(), v.fields.len()) }
                    else { ReturnPart::Field(v.name.to_string(), v.fields[field].name.to_string()) }
                }
                _ => continue,
            };
            let mut parts = self.parts(op, at, &component(destination, std::slice::from_ref(&part)), seen);
            for (_, _, _, proof) in &mut parts {
                proof.operand.get_or_insert(i);
                proof.destination_component.insert(0, part.clone());
            }
            result.extend(parts);
        }
        result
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
            _ if c.const_.ty().is_integral() || c.const_.ty().is_bool() || c.const_.ty().is_char() => Some(c.const_.to_string()),
            _ => None,
        }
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
                let callee = self.call(call_at)?;
                self.project(format!("the value returned by {callee}"), destination.ty(self.body, tcx).ty, &projection, at, &seen)
            }
            crate::facts::flow::Origin::Borrow { mutable, referent, .. } => {
                let place = match *referent {
                    crate::facts::flow::Origin::Place(place) | crate::facts::flow::Origin::Temporary(place) => self.place(place, at, seen)?,
                    crate::facts::flow::Origin::CallResult { call, projection } => {
                        let TerminatorKind::Call { destination, .. } = &self.body[call.block].terminator().kind else { return None };
                        let callee = self.call(call)?;
                        self.project(format!("the value returned by {callee}"), destination.ty(self.body, tcx).ty, &projection, at, &seen)?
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

    fn project(&self, mut label: String, root_ty: rustc_middle::ty::Ty<'tcx>, projection: &[PlaceElem<'tcx>],
        at: Location, seen: &BTreeSet<Local>) -> Option<String> {
        let mut ty = PlaceTy::from_ty(root_ty);
        let mut variant = None;
        for &elem in projection {
            let base = ty;
            ty = base.projection_ty(self.tcx, elem);
            label = match elem {
                ProjectionElem::Deref => format!("(*{label})"),
                ProjectionElem::Downcast(_, v) => { variant = Some(v); continue; }
                ProjectionElem::Field(field, _) => {
                    if let Some(v) = variant.take() {
                        let v = base.ty.ty_adt_def()?.variant(v);
                        if v.fields.len() == 1 { format!("the {} payload of {label}", v.name) }
                        else { format!("field {} of the {} variant of {label}", v.fields[field].name, v.name) }
                    } else {
                        let field = base.ty.ty_adt_def().map(|a| a.non_enum_variant().fields[field].name.to_string())
                            .unwrap_or_else(|| field.index().to_string());
                        if label.starts_with("the ") { format!("field {field} of {label}") } else { format!("{label}.{field}") }
                    }
                }
                ProjectionElem::Index(local) => format!("{label}[{}]", self.place(Place::from(local), at, seen.clone())?),
                ProjectionElem::ConstantIndex { offset, from_end: false, .. } => format!("{label}[{offset}]"),
                ProjectionElem::ConstantIndex { offset, from_end: true, .. } => format!("element {offset} from the end of {label}"),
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
    let labels = Labels { tcx, body, facts, flow, stop };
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
                ResultDestination::Argument(call, _, _) => {
                    let TerminatorKind::Call { fn_span, .. } = &body[call.block].terminator().kind else { continue };
                    if !fn_span.from_expansion() && occurrence_protocol(tcx, body, *call) != Some("closure-call") { continue; }
                    let Some(callee) = labels.call(*call) else { continue };
                    (callee, false)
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
                staged: matches!(dest, ResultDestination::Binding(_, _, store) if *store != at) });
        }
    }
    // Receipts name the value at the *store*, rather than claiming a
    // branch's temporary value is already in a binding before the join.
    let runs = running_blocks(tcx, body);
    let mut receipts = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !runs.contains(&bb) { continue; }
        for (i, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            let borrowed = if let Rvalue::Ref(_, kind, p) = a.1 {
                labels.place(p, Location { block: bb, statement_index: i }, BTreeSet::new())
                    .map(|name| format!("a {} reference to {name}", if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) { "mutable" } else { "shared" }))
            } else { None };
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
            let mut parts = match op {
                Some(op) => labels.parts(op, at, &destination, &mut BTreeSet::new()),
                None if borrowed.is_some() => {
                    let Rvalue::Ref(_, _, place) = a.1 else { unreachable!() };
                    vec![(borrowed.unwrap(), destination.clone(), dest.ty(body, tcx).ty,
                        TransportProof { read: Some(format!("{at:?}")), source: Some(TransientPlace::new(tcx, place)), ..Default::default() })]
                }
                None => labels.aggregate(at, &destination, &mut BTreeSet::new()),
            };
            if let Rvalue::Cast(_, _, ty) = &a.1 {
                for (source, _, source_ty, _) in &mut parts {
                    *source = format!("the value obtained by converting {source} to {}", student_type(tcx, *ty));
                    *source_ty = *ty;
                }
            }
            receipts.push((dest, at));
            for (source, destination, ty, proof) in parts {
            out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: dest.local, column: column.clone(), source, destination,
                how: if returned { "return" } else if matches!(op, Some(Operand::Constant(_))) { "constant" }
                    else if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { "move" },
                reference: ty.is_ref(), returned, source_side: false, alternative: false, staged: false });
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
                            let from = source.project_deeper(suffix, tcx);
                            let mut proof = labels.proof(&Operand::Move(*source), at);
                            proof.selected = Some(TransientPlace::new(tcx, from));
                            proof.store = Some(p.clone());
                            proof.final_at = Some(format!("{at:?}"));
                            let Some(source) = labels.place(from, at, BTreeSet::new()) else { continue };
                            let Some(destination) = labels.place(target, at, BTreeSet::new()) else { continue };
                            out.push(Transfer { proof, row: 0, leg: String::new(), producer: None, at, local: dest.local,
                                column: column.clone(), source, destination, how: "carried", reference: target.ty(body, tcx).ty.is_ref(),
                                returned: false, source_side: false, alternative: false, staged: false });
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
                let Some(destination) = callee_name(tcx, func, *fn_span) else { continue };
                let mut proof = labels.proof(&arg.node, call);
                proof.argument = Some(arg_slot);
                proof.final_at = Some(format!("{call:?}"));
                out.push(Transfer { proof, row: 0, leg: String::new(), producer: producer.map(|at| format!("{at:?}")), at: call, local: dest.local,
                    column: String::new(), source, destination, how: "argument", reference: arg.node.ty(body, tcx).is_ref(),
                    returned: false, source_side: false, alternative: false, staged: false });
            }
        }
        let ty = dest.ty(body, tcx).ty;
        if ty.is_unit() { continue; }
        let Some(callee) = labels.call(call) else { continue };
        // (A receipt names a path-qualified callee as written, as the
        // call's result arrow does: `String::from`, not `from()`.)
        let callee = func.const_fn_def().filter(|_| occurrence_protocol(tcx, body, call).is_none())
            .and_then(|_| callee_name(tcx, func, *fn_span)).filter(|name| name.contains("::")).unwrap_or(callee);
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
            for (source, target, part_ty, proof) in labels.vector_parts(call, &destination) {
                out.push(Transfer { proof, row: 0, leg: String::new(), producer: Some(format!("{call:?}")), at, local, column: column.clone(), source, destination: target,
                    how: if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(part_ty)) { "copy" } else { "move" },
                    reference: part_ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false });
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
                column: if staged { String::new() } else { column }, source: format!("the value returned by {callee}"), destination,
                how: if local == RETURN_PLACE { "return" } else { "receipt" }, reference: ty.is_ref(), returned: local == RETURN_PLACE,
                source_side: false, alternative: alternative && !staged, staged });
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
                else { format!("the {part} part of each element of {}", head.place.name) };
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
                }, reference: ty.is_ref(), returned: false, source_side: false, alternative: false, staged: false });
        }
    }
    // Different definitions of the same MIR place on incomparable CFG legs
    // may share one drawn dot (notably or-patterns). State their sources as
    // possibilities; do not imply that every alternative copy runs.
    let dominators = body.basic_blocks.dominators();
    let alternatives: BTreeSet<_> = receipts.iter().filter_map(|&(dest, at)|
        receipts.iter().any(|&(place, there)| dest == place
            && !dominators.dominates(at.block, there.block) && !dominators.dominates(there.block, at.block))
            .then_some(at)).collect();
    for transfer in &mut out {
        transfer.alternative |= alternatives.contains(&transfer.at);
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
        let legs: BTreeSet<_> = facts.legs.samples.iter()
            .filter(|s| point_locations(s.output).contains(&transfer.at))
            .map(|s| leg_label(&s.leg)).collect();
        if legs.len() == 1 { transfer.leg = legs.into_iter().next().unwrap(); }
    }
    out
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}
