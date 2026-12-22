//! Values read, borrowed, constructed, and produced by calls in borrowck MIR.
//! Source spans anchor occurrences to the source visitor. They do not identify
//! an operand: the MIR location and operand index do.

use crate::row_space::RowOf;
use super::places::Names;
use super::PlaceId;
use crate::svg_generator::data::TryMove;
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{
    AggregateKind, BasicBlock, Body, BorrowKind, Local, LocalInfo, Location, Operand, Place, ProjectionElem, Rvalue,
    StatementKind, TerminatorKind, RETURN_PLACE,
};
use rustc_middle::ty::{Ty, TyCtxt, TypingEnv};
use rustc_span::{sym, Span};
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub place: PlaceId,
    pub local: Local,
    pub column: String,
    pub label: String,
    pub through: Option<String>,
    pub through_element: Option<Span>,
    pub deref: bool,
    pub container: Option<String>,
    pub temporary: Option<Span>,
    pub element: bool,
    pub is_ref: bool,
    pub needs_drop: bool,
    pub guard: bool,
    pub downcast: bool,
    pub static_item: Option<DefId>,
    pub string_data: bool,
    pub string_data_field: bool,
    pub raw_pointer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OperandEffect {
    Copy(Source),
    Move(Source),
    Borrow { source: Source, mutable: bool, of_ref_slot: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Site {
    pub at: Location,
    pub operand: usize,
    pub row: usize,
    pub result: bool,
}

/// A returned operand's position, ordered from the enclosing value inward.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(crate) enum ReturnPart {
    Tuple(usize),
    Array(usize),
    Variant(String, usize, usize),
    Field(usize, String, String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ResultDestination {
    /// A call's argument: the call, the argument's index, the first field
    /// the value fills, and (r57k1 A1) the whole component of the argument
    /// it ends up in, from the enclosing value inward (empty: the value is
    /// the argument itself; None: a component the types don't spell).
    Argument(Location, usize, Option<usize>, Option<Vec<ReturnPart>>),
    Binding(Local, Vec<ReturnPart>, Location),
    Return(Vec<ReturnPart>, Location),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Destination {
    Argument(Location, usize, Option<usize>, Option<Vec<ReturnPart>>),
    Binding(Local, Vec<ReturnPart>, Location),
    Return(Vec<ReturnPart>, Location),
}

#[derive(Clone, Debug)]
pub(crate) struct Read {
    pub site: Site,
    pub exact: bool,
    pub effect: OperandEffect,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Call {
    pub site: Option<Site>,
    pub callee: Option<DefId>,
    pub has_result: bool,
    pub copyable: bool,
    pub std_ref_adapter: bool,
}

#[derive(Default)]
struct Operands {
    calls: HashMap<Span, Vec<Call>>,
}

impl Operands {
    fn call(&self, span: Span, callee: Option<DefId>) -> Option<Call> {
        let mut calls = self.calls.get(&span.with_parent(None))?.iter().filter(|call| call.callee == callee);
        let mut first = *calls.next()?;
        for other in calls {
            // A guard with alternative patterns can have more than one
            // occurrence. Its result type is shared, its order is not.
            if (first.has_result, first.copyable) != (other.has_result, other.copyable) {
                return None;
            }
            first.site = None;
            first.std_ref_adapter &= other.std_ref_adapter;
        }
        Some(first)
    }
}

#[derive(Default)]
pub(crate) struct ValueFlow {
    /// All stores, before a display or source-name filter. A call
    /// initializes its destination only on its normal return edge.
    pub(crate) storage_ends: BTreeMap<Location,Local>,
    pub(crate) writes: BTreeMap<Location,(PlaceId,Option<Location>)>,
    /// Stores through references, identified by MIR occurrence and typed place.
    pub reference_writes: Vec<ReferenceWrite>,
    /// A whole destination supplied by one Copy operand (not an aggregate operand).
    pub whole_copies: BTreeSet<(Location, Local, String)>,
    pub aggregate_copies: BTreeSet<(Location, Local, String)>,
    /// Executable operand transfers with exact binding/return component paths.
    /// Unlike the expression adapter, these proofs stop at value-changing casts.
    pub(crate) transfers: Vec<(Read, Vec<ResultDestination>)>,
    /// MIR locals extracting the Continue payload of Try::branch, including
    /// rustc's synthetic debug binding; they are transport, not source names.
    pub(crate) continuation_bindings: BTreeSet<Local>,
    /// F4 (cn2, `ResultKeeper`): the user bindings a `?` gives its success
    /// value to, `r` of `let r = v.first()?;` (assigned only from a
    /// continuation binding): they keep the loans that value carries, on
    /// the path where the `?` succeeds.
    pub(crate) try_keepers: BTreeSet<Local>,
    operands: Operands,
    try_inputs: HashMap<Span, Vec<(Read, TryMove)>>,
    results: BTreeMap<Location, BTreeSet<Destination>>,
    try_outputs: BTreeMap<Location, BTreeSet<Destination>>,
}

#[derive(Clone, Debug)]
pub(crate) struct ReferenceWrite {
    pub site: Site,
    /// Simple MIR staging reads that feed this store before a replacement drop.
    pub inputs: BTreeSet<Location>,
    pub local: Local,
    pub column: String,
    pub reference: String,
    pub place: String,
    pub referent: Option<String>,
    /// A definite whole local, from the slot contents at this store.
    /// The loan set can also include a superseded loop item.
    pub target_local: Option<Local>,
    /// The resolved place is reached through an incoming reference parameter.
    pub caller_referent: bool,
    /// The resolved place lies behind a nested incoming reference parameter
    /// (`**slot` for `slot: &mut &mut i32`), whose inner slot may be overwritten
    /// while this reborrow survives (`txfix11` C041).
    pub caller_nested_ref: bool,
    /// The parameter whose incoming referent the store reaches, when that
    /// parameter no longer holds it (`old = &mut *slot; slot = next;
    /// old.left += 2` changes the caller's value passed as slot), and
    /// whether it was repointed (rather than moved out).
    pub passed_as: Option<(String, bool)>,
    pub whole_referent: bool,
    pub update: bool,
    pub drops_old: bool,
    /// vfix5 (NC4): the store goes through two references or more (`**r`
    /// with `r` from `slot.as_mut()` of an `Option<&mut i32>`, `***r` of a
    /// `&mut Box<&mut i32>`): it lands behind the reference the writer's own
    /// borrow reaches, so the place that borrow borrows (`slot`, which
    /// stores that reference) is not written; what the stored reference
    /// points to is. By the MIR place's dereferences of reference types.
    pub through_stored_reference: bool,
}

impl ValueFlow {
    pub fn direct_result_binding(&self, at: Location) -> Option<(Local, &[ReturnPart])> {
        unique(self.results.get(&at)?.iter().filter_map(|destination| match destination {
            Destination::Binding(binding, path, _) => Some((*binding, path.as_slice())),
            _ => None,
        }))
    }

    /// agg2 (RESULT-WRAP): each call whose result the function returns,
    /// with where inside the returned value it goes (`Some(c())`: the
    /// `Some` payload); an empty path returns it whole.
    pub(crate) fn returned_paths(&self) -> Vec<(Location, Vec<ReturnPart>)> {
        self.results.iter().filter_map(|(at, destinations)|
            Some((*at, returned_part(self.try_output(destinations).unwrap_or(destinations))?.to_vec()))).collect()
    }

    /// All traced destinations of a call's return value (bindings, outer call
    /// arguments, and function returns).
    pub(crate) fn call_result_destinations(&self, at: Location) -> Vec<ResultDestination> {
        self.results.get(&at).into_iter().flatten().map(|destination| match destination {
            Destination::Binding(local, path, store) => ResultDestination::Binding(*local, path.clone(), *store),
            Destination::Argument(call, arg, field, path) => ResultDestination::Argument(*call, *arg, *field, path.clone()),
            Destination::Return(path, at) => ResultDestination::Return(path.clone(), *at),
        }).collect()
    }

    fn try_output(&self, destinations: &BTreeSet<Destination>) -> Option<&BTreeSet<Destination>> {
        unique(destinations.iter().filter_map(|destination| match destination {
            Destination::Argument(at, 0, None, _) => self.try_outputs.get(at),
            _ => None,
        }))
    }

    pub fn call(&self, span: Span, callee: Option<DefId>) -> Option<Call> {
        self.operands.call(span, callee)
    }

    pub fn try_input(&self, span: Span) -> Option<&(Read, TryMove)> {
        unique(self.try_inputs.get(&span.source_callsite().with_parent(None))?.iter())
    }
}

/// A call's destination type can prove cleanup only if every value of
/// that type owns a resource. `needs_drop` alone also admits an empty
/// variant and unknown generic payloads.
fn type_owns_resource<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, ty: Ty<'tcx>, known: &mut std::collections::HashMap<Ty<'tcx>, bool>) -> bool {
    use rustc_middle::ty::TyKind;
    // (`false` while it is looked at: a type that contains itself without a
    // pointer between has no value.)
    if let Some(&known) = known.get(&ty) { return known; }
    known.insert(ty, false);
    let mut owns_resource = |ty| type_owns_resource(tcx, env, ty, known);
    let owns = match *ty.kind() {
        TyKind::Adt(def, args) => {
            def.has_dtor(tcx)
                || (!def.is_manually_drop() && !def.is_union() && !def.variants().is_empty()
                    && def.variants().iter().all(|variant| {
                        variant.fields.iter().any(|field| owns_resource(super::type_parts::field_ty(tcx, env, field, args)))
                    }))
        }
        TyKind::Tuple(fields) => fields.iter().any(owns_resource),
        TyKind::Array(elem, len) => len.try_to_target_usize(tcx).is_some_and(|n| n != 0)
            && owns_resource(elem),
        TyKind::Closure(_, args) => owns_resource(args.as_closure().tupled_upvars_ty()),
        _ => false,
    };
    known.insert(ty, owns);
    owns
}

pub(crate) fn always_needs_drop<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, env: TypingEnv<'tcx>) -> bool {
    ty.needs_drop(tcx, env) && type_owns_resource(tcx, env, ty, &mut Default::default())
}

fn unique<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

fn returned_part(destinations: &BTreeSet<Destination>) -> Option<&[ReturnPart]> {
    unique(destinations.iter().filter_map(|destination| match destination {
        Destination::Return(path, _) => Some(path.as_slice()),
        _ => None,
    }))
}

#[derive(Clone)]
enum Target<'tcx> {
    Store(Place<'tcx>),
    BorrowResult(Place<'tcx>, BasicBlock),
    End(Destination),
}

struct Use<'tcx> {
    from: Place<'tcx>,
    at: Location,
    target: Target<'tcx>,
}

fn aggregate_field<'tcx>(
    tcx: TyCtxt<'tcx>, kind: &AggregateKind<'tcx>, place: Place<'tcx>,
    index: usize, ty: rustc_middle::ty::Ty<'tcx>, count: usize,
) -> Option<Place<'tcx>> {
    match kind {
        AggregateKind::Array(_) => Some(place.project_deeper(&[ProjectionElem::ConstantIndex {
            offset: index as u64, min_length: count as u64, from_end: false,
        }], tcx)),
        AggregateKind::Tuple => Some(place.project_deeper(&[ProjectionElem::Field(index.into(), ty)], tcx)),
        AggregateKind::Adt(def, variant, _, _, active) => {
            let adt = tcx.adt_def(*def);
            let field = ProjectionElem::Field(active.unwrap_or_else(|| index.into()), ty);
            let place = if adt.is_enum() {
                place.project_deeper(&[ProjectionElem::Downcast(Some(adt.variant(*variant).name), *variant)], tcx)
            } else {
                place
            };
            Some(place.project_deeper(&[field], tcx))
        }
        _ => None,
    }
}

fn projection_prefix<'a, 'tcx>(
    projection: &'a [rustc_middle::mir::PlaceElem<'tcx>], prefix: &[rustc_middle::mir::PlaceElem<'tcx>],
) -> Option<&'a [rustc_middle::mir::PlaceElem<'tcx>]> {
    if projection.len() < prefix.len() || !projection.iter().zip(prefix).all(|(a, b)| match (a, b) {
        (ProjectionElem::Field(a, _), ProjectionElem::Field(b, _)) => a == b,
        (ProjectionElem::Downcast(_, a), ProjectionElem::Downcast(_, b)) => a == b,
        _ => a == b,
    }) {
        return None;
    }
    Some(&projection[prefix.len()..])
}

fn try_output_place<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, destination: Place<'tcx>) -> Option<Place<'tcx>> {
    let ty = destination.ty(&body.local_decls, tcx).ty;
    let rustc_middle::ty::Adt(adt, args) = ty.kind() else { return None };
    let (index, variant) = adt.variants().iter_enumerated()
        .find(|(_, variant)| Some(variant.def_id) == tcx.lang_items().cf_continue_variant())?;
    let field = rustc_abi::FieldIdx::from_usize(0);
    Some(destination.project_deeper(&[
        ProjectionElem::Downcast(Some(variant.name), index),
        ProjectionElem::Field(field, crate::facts::type_parts::field_ty(tcx, body, &variant.fields[field], args)),
    ], tcx))
}

fn aggregate_path<'tcx>(body: &Body<'tcx>, place: Place<'tcx>) -> Option<Vec<ReturnPart>> {
    let mut ty = body.local_decls[place.local].ty;
    let mut variant = None;
    let mut path = Vec::new();
    for elem in place.projection {
        match elem {
            ProjectionElem::Downcast(_, v) => variant = Some(v),
            ProjectionElem::Field(index, field_ty) => {
                let index = index.index();
                let part = if matches!(ty.kind(), rustc_middle::ty::Tuple(_)) {
                    ReturnPart::Tuple(index)
                } else {
                    let adt = ty.ty_adt_def()?;
                    if let Some(v) = variant.take() {
                        let v = adt.variant(v);
                        ReturnPart::Variant(v.name.to_string(), index, v.fields.len())
                    } else {
                        let v = adt.non_enum_variant();
                        ReturnPart::Field(index, v.name.to_string(), v.fields[rustc_abi::FieldIdx::from_usize(index)].name.to_string())
                    }
                };
                path.push(part);
                ty = field_ty;
            }
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } => {
                path.push(ReturnPart::Array(offset as usize));
                ty = ty.builtin_index()?;
            }
            _ => return None,
        }
    }
    Some(path)
}

/// Resolve a reference at this store, not from all assignments sharing a
/// source name or lifetime: the value-flow service's one definite referent
/// (M0). Alternatives, address-taken reference slots and cycles are
/// inconclusive.
fn write_referent<'tcx>(flow: &super::flow::Flow<'_, 'tcx>, place: Place<'tcx>, at: Location) -> Option<Place<'tcx>> {
    match &flow.place_of(place, at, super::flow::Stop::Contents).definite()?.origin {
        super::flow::Origin::Place(p) => Some(*p),
        _ => None,
    }
}

/// Shared compiler and pre-scanned MIR definition tables for `value_flow::collect`.
struct ValueFlowCtx<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    names: &'a Names<'tcx>,
    rows: &'a BTreeMap<Location, usize>,
    env: TypingEnv<'tcx>,
    flow: super::flow::Flow<'a, 'tcx>,
    moved_slots: BTreeSet<Local>,
    writes: BTreeMap<Local, Vec<(Location, Place<'tcx>)>>,
    definitions: BTreeMap<Local, Vec<(Location, &'a Rvalue<'tcx>)>>,
    temporary_results: BTreeMap<Local, Vec<Span>>,
    projected_results: BTreeMap<Local, Vec<(BasicBlock, Place<'tcx>, bool)>>,
    try_results: Vec<(Span, Location, BasicBlock, Place<'tcx>)>,
    continuation_bindings: BTreeSet<Local>,
}

/// Output of stage 3 (`ValueFlowCtx::collect_staged_uses`): temporary-local
/// use edges, staged operand reads, and call result places ready for tracing.
struct StagedFlow<'tcx> {
    uses: BTreeMap<Local, Vec<Use<'tcx>>>,
    staged: Vec<(Read, Vec<Target<'tcx>>)>,
    results: Vec<(Location, BasicBlock, Place<'tcx>)>,
}

impl<'a, 'tcx> ValueFlowCtx<'a, 'tcx> {
    /// Stage 1 of `value_flow::collect`: runs `Flow::over`, collects moved reference
    /// slots, and scans `blocks` for writes, single-local definitions, temporary call
    /// results, index/`String::deref` projected results, and `?` continuation bindings.
    fn scan_definitions(
        tcx: TyCtxt<'tcx>,
        body: &'a Body<'tcx>,
        names: &'a Names<'tcx>,
        blocks: &BTreeSet<BasicBlock>,
        rows: &'a BTreeMap<Location, usize>,
        out: &mut ValueFlow,
    ) -> Self {
        let flow = super::flow::Flow::over(tcx, body, Some(blocks));
        // Provenance can name an incoming reference after the reference slot
        // has been moved. Its referent is still caller-provided, but that slot
        // is not a usable spelling for the target. Conservatively omit such
        // aliases even when the move is on another path.
        #[derive(Default)]
        struct MovedSlots(BTreeSet<Local>);
        impl<'tcx> rustc_middle::mir::visit::Visitor<'tcx> for MovedSlots {
            fn visit_operand(&mut self, operand: &Operand<'tcx>, _: Location) {
                if let Operand::Move(place) = operand {
                    if let Some(local) = place.as_local() { self.0.insert(local); }
                }
            }
        }
        let mut moved_slots = MovedSlots::default();
        rustc_middle::mir::visit::Visitor::visit_body(&mut moved_slots, body);
        let env = body.typing_env(tcx);
        let span_at = |at| body.source_info(at).span.with_parent(None);

        let mut writes = BTreeMap::<Local, Vec<(Location, Place<'tcx>)>>::new();
        let mut definitions = BTreeMap::<Local, Vec<(Location, &'a Rvalue<'tcx>)>>::new();
        let mut temporary_results = BTreeMap::<Local, Vec<Span>>::new();
        let mut projected_results = BTreeMap::<Local, Vec<(BasicBlock, Place<'tcx>, bool)>>::new();
        let mut try_results = Vec::new();

        for &bb in blocks {
            let data = &body[bb];
            if data.is_cleanup {
                continue;
            }
            for (statement_index, statement) in data.statements.iter().enumerate() {
                if let StatementKind::Assign(a) = &statement.kind {
                    let at = Location { block: bb, statement_index };
                    writes.entry(a.0.local).or_default().push((at, a.0));
                    if let Some(local) = a.0.as_local() {
                        definitions.entry(local).or_default().push((at, &a.1));
                    }
                }
            }
            if let TerminatorKind::Call { func, args, destination, target: Some(next), .. } = &data.terminator().kind {
                let at = body.terminator_loc(bb);
                writes.entry(destination.local).or_default().push((at, *destination));
                if span_at(at).desugaring_kind() == Some(rustc_span::DesugaringKind::QuestionMark)
                    && func.const_fn_def().is_some_and(|(def, _)| Some(def) == tcx.lang_items().branch_fn())
                {
                    if let Some(payload) = try_output_place(tcx, body, *destination) {
                        try_results.push((span_at(at).source_callsite().with_parent(None), at, *next, payload));
                    }
                }
                if let Some(local) = destination.as_local().filter(|l| !body.local_decls[*l].is_user_variable()) {
                    temporary_results.entry(local).or_default().push(span_at(body.terminator_loc(bb)));
                }
                if let Some((local, receiver)) = destination.as_local().zip(args.first().and_then(|a| a.node.place())) {
                    let traits = tcx.lang_items();
                    let trait_id = func.const_fn_def().and_then(|(id, _)| tcx.trait_of_assoc(id));
                    let indexed =
                        trait_id.is_some() && [traits.index_trait(), traits.index_mut_trait()].contains(&trait_id);
                    // String's Deref implementation exposes the borrow of its
                    // string data, including when rustc inserts the coercion
                    // while evaluating a returned reference.
                    let string_deref = trait_id.is_some()
                        && trait_id == traits.deref_trait()
                        && receiver
                            .ty(&body.local_decls, tcx)
                            .ty
                            .builtin_deref(true)
                            .and_then(|ty| ty.ty_adt_def())
                            .is_some_and(|adt| tcx.lang_items().string() == Some(adt.did()));
                    if indexed || string_deref {
                        projected_results.entry(local).or_default().push((*next, receiver, indexed));
                    }
                }
            }
        }

        let continuation_bindings: BTreeSet<_> = definitions.iter().filter_map(|(&local, defs)| {
            let [(_, Rvalue::Use(op))] = defs.as_slice() else { return None };
            let from = op.place()?;
            try_results.iter().any(|&(_, _, _, payload)| from.local == payload.local
                && from.projection.len() == payload.projection.len()
                && projection_prefix(from.projection.as_slice(), payload.projection.as_slice()).is_some())
                .then_some(local)
        }).collect();
        out.continuation_bindings = continuation_bindings.clone();
        out.try_keepers = definitions.iter().filter_map(|(&local, defs)| {
            let [(_, Rvalue::Use(op))] = defs.as_slice() else { return None };
            let from = op.place().filter(|p| p.projection.is_empty())?;
            (continuation_bindings.contains(&from.local) && !continuation_bindings.contains(&local) && names.root(Place::from(local)).is_some()).then_some(local)
        }).collect();

        Self {
            tcx,
            body,
            names,
            rows,
            env,
            flow,
            moved_slots: moved_slots.0,
            writes,
            definitions,
            temporary_results,
            projected_results,
            try_results,
            continuation_bindings,
        }
    }

    fn site(&self, at: Location, operand: usize) -> Site {
        Site {
            at,
            operand,
            result: false,
            row: self.rows.get(&at).copied().unwrap_or_else(|| {
                self.tcx.row_of(self.body.source_info(at).span.source_callsite()).0
            }),
        }
    }

    fn span_at(&self, at: Location) -> Span {
        self.body.source_info(at).span.with_parent(None)
    }

    fn dominates(&self, source: Location, use_at: Location) -> bool {
        if source.block == use_at.block {
            source.statement_index < use_at.statement_index
        } else {
            self.body.basic_blocks.dominators().dominates(source.block, use_at.block)
        }
    }

    fn temporary(&self, place: Place<'tcx>) -> bool {
        place.local != RETURN_PLACE
            && (self.names.root(place).is_none() || self.continuation_bindings.contains(&place.local))
    }

    /// Peels single-definition staging locals and index/`String::deref` results
    /// from `place` at `at` back to the underlying source place.
    fn normalize(&self, mut place: Place<'tcx>, at: Location) -> (Place<'tcx>, bool, Option<Span>, bool) {
        let doms = self.body.basic_blocks.dominators();
        let mut seen = BTreeSet::new();
        let mut indexed = false;
        let mut through_element = None;
        let mut projection_at = at;
        let mut string_data = false;
        while self.names.root(place).is_none() && seen.insert(place.local) {
            if let Some([(next, receiver, selects_index)]) = self.projected_results.get(&place.local).map(Vec::as_slice) {
                if doms.dominates(*next, at.block) && place.projection.first() == Some(&ProjectionElem::Deref) {
                    if *selects_index && place.projection.get(1) == Some(&ProjectionElem::Deref) {
                        through_element = Some(self.span_at(projection_at));
                    }
                    place = receiver.project_deeper(&[ProjectionElem::Deref], self.tcx);
                    indexed |= selects_index;
                    string_data |= !selects_index;
                    continue;
                }
            }
            let Some([(defined, value)]) = self.definitions.get(&place.local).map(Vec::as_slice) else {
                break;
            };
            if !self.dominates(*defined, at) {
                break;
            }
            let (base, rest) = match (value, place.projection.as_slice()) {
                (Rvalue::Ref(_, _, p), [ProjectionElem::Deref, rest @ ..]) => (*p, rest),
                (Rvalue::Use(op), [ProjectionElem::Deref, ..]) => {
                    let Some(p) = op.place().filter(|p| p.ty(&self.body.local_decls, self.tcx).ty.is_ref()) else {
                        break;
                    };
                    (p, place.projection.as_slice())
                }
                _ => break,
            };
            place = base.project_deeper(rest, self.tcx);
            projection_at = *defined;
        }
        (place, indexed, through_element, string_data)
    }

    /// Resolves a MIR `Place` at `at` into a typed `Source` description from
    /// `self.names`, `self.normalize`, and `self.body.local_decls`.
    fn source(&self, place: Place<'tcx>, at: Location) -> Option<Source> {
        let tcx = self.tcx;
        let body = self.body;
        let ty = place.ty(&body.local_decls, tcx).ty;
        let guard = body.local_decls[place.local].is_ref_for_guard();
        let (place, indexed, through_element, string_data) = self.normalize(place, at);
        let static_item = match body.local_decls[place.local].local_info() { LocalInfo::StaticRef { def_id, .. } => Some(*def_id), _ => None };
        let raw_pointer = place.projection.iter().enumerate().any(|(i, elem)| {
            elem == ProjectionElem::Deref && !(static_item.is_some() && i == 0)
                && rustc_middle::mir::PlaceRef { local: place.local, projection: &place.projection[..i] }
                    .ty(&body.local_decls, tcx).ty.is_raw_ptr()
        });
        let (column, label, through, skip) = if let Some((column, skip, _)) = self.names.root(place) {
            let label = self.names.name(tcx, body, place)?;
            (column, label, self.names.through(tcx, body, place), skip)
        } else if let (LocalInfo::StaticRef { def_id, .. }, [ProjectionElem::Deref, rest @ ..]) =
            (body.local_decls[place.local].local_info(), place.projection.as_slice())
        {
            let column = tcx.def_path_str(*def_id);
            let mut static_ty = tcx.type_of(*def_id).instantiate_identity().skip_normalization();
            let label = super::places::name_projections(column.clone(), &mut static_ty, rest);
            (column, label, None, 1)
        } else {
            return None;
        };
        let projection = &place.projection[skip..];
        Some(Source {
            place: PlaceId::new(tcx, place),
            local: place.local,
            label,
            through,
            through_element,
            deref: !indexed && projection.last() == Some(&ProjectionElem::Deref),
            container: projection.last().filter(|p| **p == ProjectionElem::Deref).and_then(|_| {
                let base = Place {
                    local: place.local,
                    projection: tcx.mk_place_elems(&place.projection[..place.projection.len() - 1]),
                };
                self.names.name(tcx, body, base)
            }),
            temporary: None,
            element: indexed
                || projection.iter().any(|p| {
                    matches!(
                        p,
                        ProjectionElem::Index(_)
                            | ProjectionElem::ConstantIndex { .. }
                            | ProjectionElem::Subslice { .. }
                    )
                }),
            column,
            is_ref: ty.is_ref(),
            needs_drop: tcx.erase_and_anonymize_regions(ty).needs_drop(tcx, self.env),
            guard, static_item, string_data, raw_pointer,
            string_data_field: string_data && matches!(projection.last(), Some(ProjectionElem::Field(..))),
            downcast: projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..))),
        })
    }

    /// Stage 2 helper of `value_flow::collect`: classifies a MIR store to an
    /// indirect `destination` at `at` as a `ReferenceWrite`, resolving its
    /// referent via `self.flow` and checking drop/update semantics.
    fn reference_write(&self, destination: Place<'tcx>, at: Location) -> Option<ReferenceWrite> {
        let tcx = self.tcx;
        let body = self.body;
        let written = self.source(destination, at)?;
        if written.raw_pointer { return None; }
        let reference = written.through?;
        let (normalized, indexed, _, _) = self.normalize(destination, at);
        // IndexMut's result denotes one element; normalization names its
        // receiver. Do not invent suffixes for more complex projections.
        if indexed && destination.projection.as_slice() != [ProjectionElem::Deref] { return None; }
        let place = if indexed { format!("{reference}[_]") } else { written.label };
        let resolved = write_referent(&self.flow, normalized, at);
        let caller_referent = resolved.is_some_and(|p| body.args_iter().any(|arg| arg == p.local)
            && body.local_decls[p.local].ty.is_ref() && p.projection.first() == Some(&ProjectionElem::Deref));
        // An incoming reference is a useful target too (`self.field`).
        // Its slot may since have been repointed: in that case the old
        // incoming value must not be named as the slot's current referent.
        let current_parameter = resolved.is_some_and(|p| !caller_referent ||
            !self.moved_slots.contains(&p.local)
                && self.flow.value(Place::from(p.local), at, super::flow::Stop::Contents).definite()
                    .is_some_and(|t| t.origin == super::flow::Origin::Place(Place::from(p.local))));
        // (Not named by the slot, then, but by the argument it was passed.)
        let passed_as = resolved.filter(|_| caller_referent && !current_parameter)
            .and_then(|p| self.names.name(tcx, body, Place::from(p.local)).map(|name| (name, !self.moved_slots.contains(&p.local))));
        let caller_nested_ref = caller_referent && resolved.is_some_and(|p|
            p != normalized && p.projection.iter().filter(|step| *step == ProjectionElem::Deref).count() > 1);
        let referent = resolved.filter(|p| current_parameter
                // Incoming nested reference slots can be overwritten
                // through their outer reference while a reborrow of the
                // old pointee survives. Provenance names that incoming
                // value, not the current contents of every nested slot.
                && (!caller_referent || *p == normalized
                    || p.projection.iter().filter(|step| *step == ProjectionElem::Deref).count() <= 1)
                // The generic place printer uses MIR downcast notation.
                // Until a source-level payload display is available here,
                // keep the written destination rather than leaking it.
                && !p.projection.iter().any(|step| matches!(step, ProjectionElem::Downcast(..)))
                && (caller_referent || self.names.through(tcx, body, *p).is_none()))
            .and_then(|p| self.names.name(tcx, body, p).map(|name| {
                if !indexed { name }
                else if p.projection.last() == Some(&ProjectionElem::Deref) { format!("({name})[_]") }
                else { format!("{name}[_]") }
            }));
        // Syntax supplies only assignment-vs-update wording. The written
        // place, reference, row and old-value drop all come from MIR.
        let id = body.location_to_hir_id(at);
        let update = std::iter::once(id).chain(tcx.hir_parent_id_iter(id)).find_map(|id| {
            let rustc_hir::Node::Expr(expr) = tcx.hir_node(id) else { return None };
            match expr.kind {
                rustc_hir::ExprKind::AssignOp(..) => Some(true),
                rustc_hir::ExprKind::Assign(..) | rustc_hir::ExprKind::Closure(..) => Some(false),
                _ => None,
            }
        }).unwrap_or(false);
        let drops_old = written.needs_drop && body.basic_blocks.iter().any(|bb| {
            !bb.is_cleanup && matches!(bb.terminator().kind,
                TerminatorKind::Drop { place, target, .. }
                if super::places::same_place(place, destination)
                    && super::places::replacement_store(body, place, target) == Some(at))
        });
        let mut inputs = BTreeSet::from([at]);
        let mut input_at = at;
        while let Some(StatementKind::Assign(a)) = body[input_at.block].statements.get(input_at.statement_index).map(|st| &st.kind) {
            let input = match &a.1 {
                Rvalue::Use(op) => op.place(),
                Rvalue::Ref(_, _, p) if p.is_indirect() => Some(*p),
                _ => None,
            };
            let Some(local) = input.filter(|p| self.names.root(*p).is_none()).map(|p| p.local) else { break };
            let Some([(defined, Rvalue::Use(_) | Rvalue::Ref(..))]) = self.definitions.get(&local).map(Vec::as_slice) else { break };
            if !self.dominates(*defined, input_at) || !inputs.insert(*defined) { break; }
            input_at = *defined;
        }
        // (vfix5, NC4: the dereferences of references or raw pointers on
        // the way to the written place, through the compiler temporaries
        // MIR copies an inner reference into, `_42 = copy (*_10); (*_42) =
        // …` for `**r = …`.)
        let reference_derefs = |p: Place<'tcx>| p.iter_projections().filter(|(base, step)| *step == ProjectionElem::Deref
            && { let ty = base.ty(body, tcx).ty; ty.is_ref() || ty.is_raw_ptr() }).count();
        let mut derefs = reference_derefs(destination);
        let mut staged = destination.local;
        let mut seen_staged = BTreeSet::new();
        while let Some([(_, Rvalue::CopyForDeref(p) | Rvalue::Use(Operand::Copy(p)))]) = self.definitions.get(&staged).map(Vec::as_slice) {
            if !seen_staged.insert(staged) || self.names.root(Place::from(staged)).is_some() || p.projection.is_empty() { break; }
            derefs += reference_derefs(*p);
            staged = p.local;
        }
        Some(ReferenceWrite { site: self.site(at, 0), inputs, local: written.local, column: written.column,
            reference, place, referent, caller_referent, caller_nested_ref, passed_as,
            target_local: resolved.filter(|_| !indexed && !caller_referent).and_then(|p| p.as_local()),
            whole_referent: normalized.projection.as_slice() == [ProjectionElem::Deref], update, drops_old,
            through_stored_reference: derefs >= 2 })
    }

    fn read(&self, op: &Operand<'tcx>, at: Location, operand: usize) -> Option<Read> {
        let place = op.place()?;
        let src = self.source(place, at).or_else(|| {
            if !matches!(op, Operand::Move(_)) || !matches!(place.projection.first(), Some(ProjectionElem::Field(..))) {
                return None;
            }
            let [span] = self.temporary_results.get(&place.local)?.as_slice() else {
                return None;
            };
            Some(Source {
                place: PlaceId::new(self.tcx, place),
                local: place.local,
                column: String::new(),
                label: String::new(),
                through: None,
                through_element: None,
                deref: false,
                container: None,
                element: false,
                is_ref: false,
                needs_drop: false,
                guard: false, downcast: false, static_item: None, string_data: false,
                string_data_field: false, raw_pointer: false,
                temporary: Some(*span),
            })
        })?;
        let effect = match op {
            Operand::Copy(_) => OperandEffect::Copy(src),
            Operand::Move(_) => OperandEffect::Move(src),
            _ => return None,
        };
        Some(Read { site: self.site(at, operand), exact: true, effect })
    }

    /// Stage 3 of `value_flow::collect`: scans statements and call terminators in
    /// `blocks` to record `reference_writes`, `whole_copies`, `aggregate_copies`,
    /// `calls`, `try_inputs`, temporary `uses`, `staged` reads, and call `results`.
    fn collect_staged_uses(&self, blocks: &BTreeSet<BasicBlock>, out: &mut ValueFlow) -> StagedFlow<'tcx> {
        let tcx = self.tcx;
        let body = self.body;
        let copyable = |ty| tcx.type_is_copy_modulo_regions(self.env, tcx.erase_and_anonymize_regions(ty));
        let try_kind = |ty: rustc_middle::ty::Ty<'tcx>| match ty.ty_adt_def() {
            Some(adt) if tcx.is_diagnostic_item(sym::Result, adt.did()) => TryMove::Result,
            Some(adt) if tcx.is_diagnostic_item(sym::Option, adt.did()) => TryMove::Option,
            _ => TryMove::Other,
        };
        let mut uses: BTreeMap<Local, Vec<Use<'tcx>>> = BTreeMap::new();
        let mut staged = Vec::new();
        let mut results = Vec::new();
        let mut record_use = |from: Place<'tcx>, at, target| {
            if self.temporary(from) {
                uses.entry(from.local).or_default().push(Use { from, at, target });
            }
        };

        for &bb in blocks {
            let data = &body[bb];
            if data.is_cleanup {
                continue;
            }
            for (statement_index, st) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &st.kind else {
                    continue;
                };
                let at = Location { block: bb, statement_index };
                out.reference_writes.extend(self.reference_write(a.0, at));
                if matches!(a.1, Rvalue::Use(Operand::Copy(_))) {
                    if let Some(name) = self.names.name(tcx, body, a.0) {
                        out.whole_copies.insert((at, a.0.local, name));
                    }
                }
                if matches!(&a.1, Rvalue::Aggregate(_, operands) if operands.iter().any(|op| matches!(op, Operand::Copy(_)))) {
                    if let Some(name) = self.names.name(tcx, body, a.0) {
                        out.aggregate_copies.insert((at, a.0.local, name));
                    }
                }
                let target = Target::Store(a.0);
                match &a.1 {
                    Rvalue::Use(op) | Rvalue::Cast(_, op, _) => {
                        if let Some(place) = op.place() {
                            record_use(place, at, target.clone());
                        }
                        if let Some(read) = self.read(op, at, 0) {
                            staged.push((read, vec![target]));
                        }
                    }
                    Rvalue::Ref(_, kind, p) => {
                        if p.projection.is_empty() || p.projection.first() == Some(&ProjectionElem::Deref) {
                            record_use(Place::from(p.local), at, target.clone());
                        }
                        if let Some(source) = self.source(*p, at) {
                            let of_ref_slot = source.is_ref && source.through.is_none();
                            let mutable = matches!(kind, BorrowKind::Mut { .. });
                            let effect = OperandEffect::Borrow { source, mutable, of_ref_slot };
                            staged.push((Read { site: self.site(at, 0), exact: true, effect }, vec![target]));
                        }
                    }
                    Rvalue::Aggregate(kind, ops) => {
                        for (index, op) in ops.iter().enumerate() {
                            let mut targets = Vec::new();
                            if let Some(field) = aggregate_field(tcx, kind, a.0, index, op.ty(&body.local_decls, tcx), ops.len()) {
                                targets.push(Target::Store(field));
                            }
                            if let Some(place) = op.place() {
                                for target in &targets {
                                    record_use(place, at, target.clone());
                                }
                            }
                            staged.extend(self.read(op, at, index).map(|read| (read, targets)));
                        }
                    }
                    _ => {}
                }
            }
            let term = data.terminator();
            let TerminatorKind::Call { func, args, destination, target, .. } = &term.kind else {
                continue;
            };
            out.reference_writes.extend(self.reference_write(*destination, body.terminator_loc(bb)));
            let at = body.terminator_loc(bb);
            let ty = destination.ty(&body.local_decls, tcx).ty;
            let func = match *func.ty(&body.local_decls, tcx).kind() {
                rustc_middle::ty::FnDef(id, args) => Some((id, args)),
                _ => None,
            };
            let def = func.map(|(id, _)| id);
            let try_branch = def.is_some_and(|id| tcx.lang_items().branch_fn() == Some(id));
            let trait_id = def.and_then(|id| tcx.trait_of_assoc(id));
            let lang = tcx.lang_items();
            let adapter = def.is_some_and(|id| trait_id == lang.iterator_trait()
                && matches!(tcx.item_name(id).as_str(), "zip" | "chain"))
                && args.get(1).is_some_and(|arg| {
                    let rustc_middle::ty::Ref(_, pointee, mutability) = *arg.node.ty(&body.local_decls, tcx).kind()
                        else { return false };
                    !mutability.is_mut() && (matches!(pointee.kind(), rustc_middle::ty::Slice(_) | rustc_middle::ty::Array(..))
                        || pointee.ty_adt_def().is_some_and(|adt| tcx.is_diagnostic_item(sym::Vec, adt.did())))
                });
            let instance = adapter.then(|| func.and_then(|(def, args)| {
                rustc_middle::ty::Instance::try_resolve(tcx, self.env, def, tcx.erase_and_anonymize_regions(args)).ok().flatten()
            })).flatten();
            let call = Call {
                site: Some(Site { result: true, ..self.site(at, 0) }),
                callee: def,
                has_result: target.is_some(),
                copyable: copyable(ty),
                std_ref_adapter: adapter && instance.is_some_and(|i| Some(i.def_id()) == def),
            };
            out.operands.calls.entry(self.span_at(at)).or_default().push(call);
            if let Some(next) = target {
                results.push((at, *next, *destination));
                // Rust's deref/index coercions can introduce a new temporary
                // reference. The borrow checker ties its lifetime to the
                // receiver's loan through these trait signatures.
                if trait_id.is_some() && [
                    lang.deref_trait(), lang.deref_mut_trait(), lang.index_trait(), lang.index_mut_trait(),
                ].contains(&trait_id) {
                    if let Some(receiver) = args.first().and_then(|arg| arg.node.place()) {
                        record_use(receiver, at, Target::BorrowResult(*destination, *next));
                    }
                }
            }
            for (i, arg) in args.iter().enumerate() {
                let receives = Target::End(Destination::Argument(at, i, None, Some(Vec::new())));
                if let Some(place) = arg.node.place() {
                    record_use(place, at, receives.clone());
                }
                let direct = self.read(&arg.node, at, i);
                if try_branch {
                    let staged_in = arg.node.place().and_then(|p| p.as_local()).and_then(|l| {
                        let [(from, Rvalue::Use(op))] = self.definitions.get(&l)?.as_slice() else {
                            return None;
                        };
                        self.dominates(*from, at).then(|| self.read(op, *from, 0)).flatten()
                    });
                    if let Some(input) = direct.clone().or(staged_in) {
                        let kind = try_kind(arg.node.ty(&body.local_decls, tcx));
                        out.try_inputs
                            .entry(self.span_at(at).source_callsite().with_parent(None))
                            .or_default()
                            .push((input, kind));
                    }
                }
                staged.extend(direct.map(|read| (read, vec![receives])));
            }
        }
        StagedFlow { uses, staged, results }
    }

    fn reaches_use(&self, at: Location, next: Option<BasicBlock>, place: Place<'tcx>, use_at: Location) -> bool {
        let doms = self.body.basic_blocks.dominators();
        let overlaps = |other: Place<'tcx>| {
            projection_prefix(place.projection.as_slice(), other.projection.as_slice()).is_some()
                || projection_prefix(other.projection.as_slice(), place.projection.as_slice()).is_some()
        };
        let writes = self.writes.get(&place.local).map_or(&[][..], Vec::as_slice);
        if writes.len() == 1 && next.map_or_else(
            || self.dominates(at, use_at), |bb| doms.dominates(bb, use_at.block),
        ) {
            return true;
        }
        // An arm may initialize the staged place even though it does
        // not dominate the call after the join. Stop on another write
        // to that place on the particular path being followed.
        let (block, first) = next.map_or((at.block, at.statement_index + 1), |bb| (bb, 0));
        let mut work = vec![(block, first)];
        let mut seen = BTreeSet::new();
        while let Some((block, first)) = work.pop() {
            if !seen.insert((block, first)) {
                continue;
            }
            let kill = writes.iter().filter(|(loc, dest)|
                loc.block == block && loc.statement_index >= first && overlaps(*dest))
                .map(|(loc, _)| loc.statement_index).min();
            if block == use_at.block && use_at.statement_index >= first
                && kill.is_none_or(|kill| use_at.statement_index <= kill)
            {
                return true;
            }
            if kill.is_none() {
                work.extend(super::rows::real_successor_blocks(self.body, block).into_iter().map(|bb| (bb, 0)));
            }
        }
        false
    }

    /// Follows temporary uses from `targets` until reaching final `Binding`,
    /// `Return`, or `Argument` destinations.
    fn trace(
        &self,
        uses: &BTreeMap<Local, Vec<Use<'tcx>>>,
        start: Location,
        next: Option<BasicBlock>,
        targets: Vec<Target<'tcx>>,
        borrow: bool,
        bindings: bool,
        value_only: bool,
    ) -> BTreeSet<Destination> {
        let mut found = BTreeSet::new();
        let mut seen = std::collections::HashSet::new();
        // (r57k1 A1: `through_call`: the value reached here through a
        // `Deref`/`Index` call's result, a different reference than the
        // borrow read, `E { part: &s }` with `part: &str`.)
        let mut pending: Vec<_> = targets.into_iter().map(|target| (start, next, target, false)).collect();
        while let Some((at, next, target, through_call)) = pending.pop() {
            let place = match target {
                Target::End(dest) => {
                    found.insert(dest);
                    continue;
                }
                Target::Store(place) => place,
                Target::BorrowResult(..) => continue,
            };
            if place.local == RETURN_PLACE {
                if let Some(path) = aggregate_path(self.body, place) {
                    found.insert(Destination::Return(path, at));
                }
                continue;
            }
            if !self.temporary(place) {
                if bindings {
                    if let Some(path) = aggregate_path(self.body, place) {
                        found.insert(Destination::Binding(place.local, path, at));
                    }
                }
                continue;
            }
            if !seen.insert((at, place)) {
                continue;
            }
            for usage in uses.get(&place.local).into_iter().flatten() {
                // A cast may change the value. Its input is useful to the old
                // expression/call adapter, but is not the returned value itself.
                if value_only && self.body[usage.at.block].statements.get(usage.at.statement_index)
                    .is_some_and(|st| matches!(&st.kind, StatementKind::Assign(a) if matches!(a.1, Rvalue::Cast(..)))) { continue; }
                let Some(rest) = projection_prefix(place.projection.as_slice(), usage.from.projection.as_slice()) else { continue };
                if !self.reaches_use(at, next, place, usage.at) {
                    continue;
                }
                let (target, next) = match &usage.target {
                    Target::End(Destination::Argument(at, i, _, _)) => {
                        // (Through an enum variant's downcast, `(_3 as Cons).1`,
                        // to the field of the argument it fills.)
                        let field = match rest.iter().find(|p| !matches!(p, ProjectionElem::Downcast(..))) {
                            Some(ProjectionElem::Field(field, _)) => Some(field.index()),
                            // An array literal stores the reference at a
                            // constant index instead of a field projection.
                            Some(ProjectionElem::ConstantIndex { offset, from_end: false, .. }) if borrow => Some(*offset as usize),
                            _ => None,
                        };
                        // (r57k1 A1: the whole component, by the argument's
                        // type: `push((if c { r } else { &b }, &c))` puts &b
                        // in field 0, `extend([(&a, &mut b)])` &mut b in
                        // field 1 of element 0.)
                        let path = if rest.is_empty() { Some(Vec::new()) } else if through_call && !matches!(self.body[at.block].terminator().kind,
                            TerminatorKind::Call{ref func,..} if func.const_fn_def().and_then(|(id,_)| self.tcx.trait_of_assoc(id))
                                .is_some_and(|tr| [self.tcx.lang_items().fn_trait(),self.tcx.lang_items().fn_mut_trait(),self.tcx.lang_items().fn_once_trait()].contains(&Some(tr)))) { None } else {
                            aggregate_path(self.body, usage.from.project_deeper(rest, self.tcx))
                        };
                        (Target::End(Destination::Argument(*at, *i, field, path)), None)
                    }
                    Target::End(dest) => (Target::End(dest.clone()), None),
                    Target::Store(to) => (Target::Store(to.project_deeper(rest, self.tcx)), None),
                    Target::BorrowResult(place, next) if borrow => (Target::Store(*place), Some(*next)),
                    Target::BorrowResult(..) => continue,
                };
                let through_call = through_call || matches!(usage.target, Target::BorrowResult(..));
                pending.push((usage.at, next, target, through_call));
            }
        }
        found
    }

    /// Stage 4 of `value_flow::collect`: traces `staged` operand reads, call
    /// `results`, and `try_results` through `staged_flow.uses` to populate
    /// `out.transfers`, `out.whole_copies`, `out.aggregate_copies`, `out.results`,
    /// and `out.try_outputs`.
    fn trace_destinations(&self, staged_flow: StagedFlow<'tcx>, out: &mut ValueFlow) {
        let StagedFlow { uses, staged, results } = staged_flow;
        for (read, targets) in staged {
            if matches!(read.effect, OperandEffect::Copy(_)) {
                for destination in self.trace(&uses, read.site.at, None, targets.clone(), false, true, false) {
                    if let Destination::Binding(local, parts, _) = destination {
                        if let Some(name) = self.names.locals.get(&local) {
                            let copies = if parts.is_empty() { &mut out.whole_copies } else { &mut out.aggregate_copies };
                            copies.insert((read.site.at, local, name.clone()));
                        }
                    }
                }
            }
            let destinations = self.trace(&uses, read.site.at, None, targets, matches!(read.effect, OperandEffect::Borrow { .. }), true, true)
                .into_iter().map(|d| match d {
                    Destination::Binding(local, path, at) => ResultDestination::Binding(local, path, at),
                    Destination::Return(path, at) => ResultDestination::Return(path, at),
                    Destination::Argument(at, arg, part, path) => ResultDestination::Argument(at, arg, part, path),
                }).collect::<Vec<_>>();
            if !destinations.is_empty() { out.transfers.push((read, destinations)); }
        }
        for (at, next, place) in results {
            out.results.insert(at, self.trace(&uses, at, Some(next), vec![Target::Store(place)], false, true, false));
        }
        for &(_, at, next, place) in &self.try_results {
            let destinations = self.trace(&uses, at, Some(next), vec![Target::Store(place)], false, true, false);
            out.try_outputs.insert(at, destinations);
        }
    }
}

pub(super) fn collect<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    names: &Names<'tcx>,
    blocks: &BTreeSet<BasicBlock>,
    rows: &BTreeMap<Location, usize>,
) -> ValueFlow {
    let mut out = ValueFlow::default();
    if crate::text_oracle::v2::enabled() {
        let bindings=body.var_debug_info.iter().filter_map(|info|{
            let rustc_middle::mir::VarDebugInfoContents::Place(p)=info.value else{return None};
            p.as_local()
        }).collect::<BTreeSet<_>>();
        for (bb,data) in body.basic_blocks.iter_enumerated(){
            for (statement_index,step) in data.statements.iter().enumerate(){
                if let StatementKind::StorageDead(l)=step.kind{
                    if !bindings.contains(&l){continue}
                    out.storage_ends.insert(Location{block:bb,statement_index},l);
                }
                if let StatementKind::Assign(store)=&step.kind {
                    out.writes.insert(Location{block:bb,statement_index},(PlaceId::new(tcx,store.0),None));
                }
            }
            if let TerminatorKind::Call{destination,target:Some(next),..}=data.terminator().kind{
                out.writes.insert(body.terminator_loc(bb),(PlaceId::new(tcx,destination),Some(next.start_location())));
            }
        }
    }
    let ctx = ValueFlowCtx::scan_definitions(tcx, body, names, blocks, rows, &mut out);
    let staged = ctx.collect_staged_uses(blocks, &mut out);
    ctx.trace_destinations(staged, &mut out);
    out
}
