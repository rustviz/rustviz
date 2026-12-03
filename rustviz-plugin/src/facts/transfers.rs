//! Copy receipts and returned operands, retaining their MIR occurrence and
//! aggregate component. These are explanations on existing model boundaries;
//! they do not introduce a second set of drawing events.
use super::*;
use crate::facts::value_flow::{OperandEffect, ResultDestination, ReturnPart};
use rustc_middle::mir::{Const, Location, Operand, PlaceElem, PlaceTy, RETURN_PLACE};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Transfer {
    #[serde(skip)]
    pub at: Location,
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
}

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
}

impl<'tcx> Labels<'_, 'tcx> {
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
        // Single-definition temporaries only, with a dominating definition.
        // A different incoming value or a redefinition makes the origin unknown.
        let def = single_temp_def(self.body, p.local)?;
        let dominates = |def: Location| if def.block == at.block { def.statement_index < at.statement_index }
            else { self.body.basic_blocks.dominators().dominates(def.block, at.block) };
        match def {
            SingleDef::Assign(rhs) => {
                let defined = self.body.basic_blocks.iter_enumerated().find_map(|(bb, data)| data.statements.iter().enumerate()
                    .find_map(|(i, st)| matches!(&st.kind, StatementKind::Assign(a) if a.0.as_local() == Some(p.local))
                        .then_some(Location { block: bb, statement_index: i })))?;
                if !dominates(defined) { return None; }
                match (rhs, p.projection.as_slice()) {
                    (Rvalue::Use(op), rest) => {
                        if let Some(base) = op.place() { self.place(base.project_deeper(rest, tcx), defined, seen) }
                        else if rest.is_empty() { self.operand(op, defined, &seen) } else { None }
                    }
                    (Rvalue::Ref(_, _, base), [ProjectionElem::Deref, rest @ ..]) =>
                        self.place(base.project_deeper(rest, tcx), defined, seen),
                    _ => None,
                }
            }
            SingleDef::Call { at: call_at, func, args, destination, fn_span, target } => {
                if !self.body.basic_blocks.dominators().dominates(target, at.block) { return None; }
                // Index::index returns a reference to the indexed expression.
                if call_protocol(tcx, func) == Some("index") {
                    let [ProjectionElem::Deref, rest @ ..] = p.projection.as_slice() else { return None };
                    let base = self.place(tcx.mk_place_deref(args.first()?.node.place()?), call_at, seen.clone())?;
                    let index = self.operand(&args.get(1)?.node, call_at, &seen)?;
                    let elem_ty = destination.ty(self.body, tcx).ty.builtin_deref(true)?;
                    return self.project(format!("{base}[{index}]"), elem_ty, rest, at, &seen);
                }
                // Try::branch's Continue payload is precisely the successful
                // Result/Option payload. No inference through arbitrary calls.
                if func.const_fn_def().is_some_and(|(id, _)| Some(id) == tcx.lang_items().branch_fn()) {
                    let [ProjectionElem::Downcast(_, variant), ProjectionElem::Field(field, ty), rest @ ..] = p.projection.as_slice() else { return None };
                    let adt = destination.ty(self.body, tcx).ty.ty_adt_def()?;
                    if Some(adt.variant(*variant).def_id) != tcx.lang_items().cf_continue_variant() || field.index() != 0 { return None; }
                    let arg = &args.first()?.node;
                    let arg_adt = arg.ty(self.body, tcx).ty_adt_def()?;
                    let variant = if tcx.is_diagnostic_item(rustc_span::sym::Result, arg_adt.did()) { "Ok" }
                        else if tcx.is_diagnostic_item(rustc_span::sym::Option, arg_adt.did()) { "Some" } else { return None };
                    let input = self.operand(arg, call_at, &seen)?;
                    return self.project(format!("the {variant} payload of {input} on the successful `?` path"), *ty, rest, at, &seen);
                }
                if call_protocol(tcx, func).is_some() { return None; }
                if fn_span.from_expansion() { return None; }
                // The call occurrence and item come from MIR. Do not infer
                // provenance from a source snippet's spelling of the call.
                let (def, _) = func.const_fn_def()?;
                let callee = tcx.item_name(def);
                self.project(format!("the value returned by {callee}()"), destination.ty(self.body, tcx).ty, p.projection, at, &seen)
            }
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

pub(crate) fn collect<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> Vec<Transfer> {
    let labels = Labels { tcx, body, facts };
    let mut out = Vec::new();
    // Use the same value-flow graph that assigns operands to calls. Unlike
    // operator/condition reads, copies into bindings and returns keep clauses.
    for (read, destinations) in &facts.value_flow.transfers {
        let (source, how) = match &read.effect {
            OperandEffect::Copy(s) => (s, "copy"),
            OperandEffect::Move(s) => (s, "move"),
            _ => continue,
        };
        let at = read.site.at;
        let Some(st) = body[at.block].statements.get(at.statement_index) else { continue };
        let StatementKind::Assign(a) = &st.kind else { continue };
        let op = match &a.1 {
            Rvalue::Use(op) => Some(op),
            Rvalue::Aggregate(_, ops) => ops.get(rustc_abi::FieldIdx::from_usize(read.site.operand)),
            _ => None,
        };
        let Some(op) = op else { continue };
        let Some(label) = labels.operand(op, at, &BTreeSet::new()) else { continue };
        let ty = op.ty(body, tcx);
        let how = if tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { "copy" } else { how };
        for dest in destinations {
            let (destination, returned) = match dest {
                // Whole-variable returns already have the source and caller
                // on their fact's dot. Keep that established explanation.
                ResultDestination::Return(path) if path.is_empty() && op.place().is_some_and(|p| p.as_local().is_some())
                    && facts.rows.iter().flat_map(|r| &r.facts).any(|ev| ev.occurrence.at == at
                        && matches!(&ev.fact, Fact::Copy { to, .. } | Fact::Move { to, .. } if is_return(to))) => continue,
                ResultDestination::Return(path) if !body.return_ty().is_unit() =>
                    (if path.is_empty() { "the caller".into() } else { component("the return value for the caller", path) }, true),
                ResultDestination::Binding(local, path, store) if how == "copy" && *store == at => {
                    let Some(name) = facts.bindings.locals.get(local) else { continue };
                    (component(name, path), false)
                }
                _ => continue,
            };
            // Owned fields have their own column. Keep their transfers off
            // the parent: acting on q.name must not manufacture a whole-q
            // boundary, fork, or move. Referent fields use the reference's
            // column because a reference does not own those fields.
            let column = if body.local_decls[source.local].ty.is_ref() { source.column.clone() }
                else { op.place().and_then(|p| column_of_place(tcx, facts, p)).unwrap_or_else(|| source.column.clone()) };
            out.push(Transfer { at, local: source.local, column, source: label.clone(),
                destination, how, reference: ty.is_ref(), returned, source_side: true, alternative: false });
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
            let Rvalue::Use(op) = &a.1 else { continue };
            // A literal creates a new value; the copy-source task concerns
            // named constants and transfers of existing values.
            if let Operand::Constant(c) = op {
                if !matches!(c.const_, Const::Unevaluated(c, _) if matches!(tcx.def_kind(c.def),
                    rustc_hir::def::DefKind::Const { .. } | rustc_hir::def::DefKind::AssocConst { .. })) { continue; }
            }
            let dest = a.0;
            if dest.local == RETURN_PLACE || dest.projection.iter().any(|p| matches!(p, ProjectionElem::Deref)) { continue; }
            let Some(column) = column_of_place(tcx, facts, dest) else { continue };
            let ty = dest.ty(body, tcx).ty;
            if !tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(ty)) { continue; }
            let at = Location { block: bb, statement_index: i };
            let Some(source) = labels.operand(op, at, &BTreeSet::new()) else { continue };
            let Some(destination) = labels.place(dest, at, BTreeSet::new()) else { continue };
            receipts.push((dest, at));
            out.push(Transfer { at, local: dest.local, column, source, destination,
                how: if matches!(op, Operand::Constant(_)) { "constant" } else { "copy" }, reference: ty.is_ref(), returned: false, source_side: false, alternative: false });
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
    for transfer in &mut out { transfer.alternative = alternatives.contains(&transfer.at); }
    out
}
