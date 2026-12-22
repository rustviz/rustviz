//! Stated transfers. Keep the displayed endpoints separate from the MIR
//! operands used to check them. In particular an aggregate containing a
//! reference isn't itself a reference argument.
use super::{
    stated::{Registry, Request, Template},
    *,
};
use rustc_middle::{mir::*, ty::TyCtxt};
use serde::Serialize;
use std::collections::BTreeMap;

pub type Point = [usize; 2];
pub fn point(at: Location) -> Point {
    [at.block.index(), at.statement_index]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum P {
    #[serde(skip)]
    SourceMove(TransferId),
    UnusableAfterCall,
    Moved {
        from: PlaceId,
        to: Option<usize>,
        part: bool,
        callee: Option<Point>,
    },
    Copied {
        from: PlaceId,
        to: Option<usize>,
        callee: Option<Point>,
    },
    ClosureInit {
        local: usize,
    },
    Prepared {
        mutable: bool,
        call: Point,
    },
    Replaced {
        call: Point,
    },
    Derived {
        producer: Option<Point>,
        to: usize,
        relation: Relation,
    },
    PassedByRef {
        mutable: bool,
        callee: Point,
        arg: Option<usize>,
    },
    ReturnedRef {
        lender: usize,
    },
    IteratorInput {
        call: Point,
    },
    Returned {
        producer: Option<Point>,
        to: usize,
    },
    StoredInto {
        from: PlaceId,
        place: PlaceId,
        copy: bool,
        reborrow: bool,
    },
    WrittenThrough {
        place: usize,
        through: Option<usize>,
        indexed: bool,
    },
    Captured {
        by: Point,
        mutable: bool,
        call: Option<Point>,
    },
    Called {
        callee: Point,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Relation {
    Reborrow(bool),
    Through,
    Wrapped,
    Success,
    ShortCircuit(bool),
}

impl P {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::ClosureInit { .. } => "flow.closure_init",
            Self::Derived { .. } => "flow.derived",
            Self::Prepared { .. } => "flow.prepared",
            Self::Replaced { .. } => "flow.replaced",
            Self::Moved { .. } => "flow.moved",
            Self::Copied { .. } => "flow.copied",
            Self::PassedByRef { .. } => "flow.passed",
            Self::IteratorInput { .. } => "flow.iterator",
            Self::ReturnedRef { .. } => "flow.return_ref",
            Self::Returned { .. } => "flow.returned",
            Self::StoredInto { .. } => "flow.stored",
            Self::WrittenThrough { .. } => "flow.write",
            Self::Captured { .. } => "flow.capture",
            Self::Called { .. } => "flow.called",
            _ => unreachable!(),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
enum Kind {
    Move,
    Copy,
    Shared,
    Mutable,
}
#[derive(Default)]
pub(crate) struct Event {
    inputs: Vec<(usize, PlaceId, Kind, Option<bool>)>,
    dest: Option<PlaceId>,
    variant: Option<String>,
    aggregate: Option<Vec<EndProjection>>,
    call: bool,
    arity: usize,
    receives_closure: bool,
    closure: bool,
    projected: bool,
    constant: Option<bool>,
    cleanup: bool,
}
/// Shared by the renderer and the optional claim registry. Never make a
/// wording decision depend on whether an audit was requested.
#[derive(Default)]
pub(crate) struct Operands {
    pub(crate) references: references::References,
    slice_stores: BTreeMap<Location, (Local, Option<u128>, Option<String>)>,
    events: BTreeMap<Location, Event>,
    pub(crate) guards: BTreeSet<Local>,
    /// Exact std::mem::drop calls. A local function can also be named drop.
    pub(crate) mem_drop: BTreeSet<Location>,
    pub(crate) local_iter: BTreeSet<Location>,
    pub(crate) result_iter: BTreeSet<Location>,
    /// Local calls whose MIR body does not derive its return value from any
    /// reference argument (e.g. `Wrapped::deref_mut` or `produce` returning
    /// `Box::leak`). A write through the returned reference must not claim to
    /// write to the lender's data.
    pub(crate) opaque_return_calls: BTreeSet<Location>,
    // Multiple formatting arguments can share an outer call and a
    // source span. Select each constructor by the actual tuple slot.
    format_pack: BTreeMap<Location, Local>,
    format_uses: BTreeMap<(Local, PlaceId), Vec<Location>>,
}
impl std::ops::Deref for Operands {
    type Target = BTreeMap<Location, Event>;
    fn deref(&self) -> &Self::Target {
        &self.events
    }
}
impl Operands {
    /// When the base is partially moved, can that loss only have
    /// been a move of the entire referent? A move of a nested field
    /// could still leave another field readable.
    pub(crate) fn only_referent_moves(&self, owner: &PlaceId) -> bool {
        let mut found = false;
        for e in self.values().filter(|e| !e.cleanup) {
            for (_, place, kind, _) in &e.inputs {
                if *kind != Kind::Move || !owner.contains(place) || place == owner {
                    continue;
                }
                if !place.projection[owner.projection.len()..].iter()
                    .all(|part| matches!(part,crate::facts::EndProjection::Deref)) {
                    return false;
                }
                found = true;
            }
        }
        found
    }

    /// A different array element may still need drop. It is not an
    /// ordinary field that the program can access by name.
    pub(crate) fn array_pattern_moves(&self, owner: &PlaceId) -> bool {
        use crate::facts::EndProjection::{ConstantIndex, Subslice};
        let mut found = false;
        for e in self.values().filter(|e| !e.cleanup) {
            for (_, place, kind, _) in &e.inputs {
                if *kind != Kind::Move || !owner.contains(place) || place == owner {
                    continue;
                }
                if !matches!(place.projection.get(owner.projection.len()),
                    Some(ConstantIndex { .. } | Subslice { .. })) {
                    return false;
                }
                found = true;
            }
        }
        found
    }
}
mod wording;
mod places;
mod references;
pub(crate) fn freeze<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>) -> Operands {
    let mut out = Operands::default();
    for (l, d) in b.local_decls.iter_enumerated() {
        if d.ty
            .ty_adt_def()
            .is_some_and(|adt| tcx.is_diagnostic_item(rustc_span::Symbol::intern("RefCellRefMut"), adt.did()))
        {
            out.guards.insert(l);
        }
    }
    let map = &mut out.events;
    let input = |e: &mut Event, i, op: &Operand<'tcx>| {
        if let Some(p) = op.place() {
            let ty = p.ty(b, tcx).ty;
            let k = if matches!(op, Operand::Copy(_)) {
                Kind::Copy
            } else {
                Kind::Move
            };
            e.inputs
                .push((i, PlaceId::new(tcx, p), k, ty.is_ref().then(|| ty.is_mutable_ptr())));
        }
    };
    for (block, data) in b.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &s.kind else { continue };
            let mut e = Event {
                cleanup:data.is_cleanup,
                dest: Some(PlaceId::new(tcx, a.0)),
                projected: !a.0.projection.is_empty(),
                ..Default::default()
            };
            match &a.1 {
                Rvalue::Use(Operand::Constant(k)) if k.const_.ty().is_bool() => {
                    // Literal written on the short-circuit edge, never a switch decision.
                    e.constant = k.const_.try_to_scalar_int().map(|n| n.to_bits_unchecked() != 0);
                }
                Rvalue::Use(op) => input(&mut e, 0, op),
                Rvalue::Ref(_, k, p) => e.inputs.push((
                    0,
                    PlaceId::new(tcx, *p),
                    if matches!(k, BorrowKind::Mut { .. }) {
                        Kind::Mutable
                    } else {
                        Kind::Shared
                    },
                    None,
                )),
                Rvalue::Aggregate(kind, ops) => {
                    e.closure = matches!(**kind, AggregateKind::Closure(..));
                    e.aggregate = Some(match **kind {
                        AggregateKind::Adt(id, v, ..) if tcx.adt_def(id).is_enum() => {
                            e.variant = Some(tcx.adt_def(id).variant(v).name.to_string());
                            vec![EndProjection::Downcast(v.index())]
                        }
                        _ => vec![],
                    });
                    for (i, op) in ops.iter().enumerate() {
                        input(&mut e, i, op)
                    }
                }
                Rvalue::BinaryOp(_, ops) => {
                    input(&mut e, 0, &ops.0);
                    input(&mut e, 1, &ops.1);
                }
                _ => (),
            }
            map.insert(Location { block, statement_index }, e);
        }
        if let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind {
            if func.const_fn_def().is_some_and(|(id, _)| tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id)) {
                out.mem_drop.insert(b.terminator_loc(block));
            }
            if let Some((id, types)) = func.const_fn_def() {
                let at = b.terminator_loc(block);
                if tcx.is_lang_item(id, rustc_hir::LangItem::IntoIterIntoIter) {
                    if types.type_at(0).peel_refs().ty_adt_def().is_some_and(|d| tcx.is_diagnostic_item(rustc_span::sym::Result, d.did())) {
                        out.result_iter.insert(at);
                    }
                    if rustc_middle::ty::Instance::try_resolve(tcx, b.typing_env(tcx), id, tcx.erase_and_anonymize_regions(types))
                        .ok().flatten().is_some_and(|i| i.def_id().is_local()) {
                        out.local_iter.insert(at);
                    }
                }
                if let Some(local_def) = rustc_middle::ty::Instance::try_resolve(
                    tcx,
                    b.typing_env(tcx),
                    id,
                    tcx.erase_and_anonymize_regions(types),
                )
                .ok()
                .flatten()
                .and_then(|i| i.def_id().as_local())
                {
                    let has_ref_arg = args.iter().any(|a| a.node.ty(b, tcx).is_ref());
                    if has_ref_arg && !local_callee_flows_arg_to_return(tcx, local_def) {
                        out.opaque_return_calls.insert(at);
                    }
                }
            }
            let mut e = Event {
                call: true,
                arity: args.len(),
                receives_closure: args
                    .iter()
                    .any(|a| matches!(a.node.ty(b, tcx).kind(), rustc_middle::ty::Closure(..))),
                dest: Some(PlaceId::new(tcx, *destination)),
                ..Default::default()
            };
            for (i, a) in args.iter().enumerate() {
                input(&mut e, i, &a.node)
            }
            map.insert(b.terminator_loc(block), e);
        }
    }
    // Temporary assignments and constructors are linked by MIR
    // locals, never by iteration order or the printed argument.
    let mut unique = BTreeMap::new();
    for (at, event) in &out.events {
        if let Some(p) = &event.dest {
            unique
                .entry(p.local)
                .and_modify(|v| *v = None)
                .or_insert(Some(*at));
        }
    }
    let def = |l: &Local| {
        unique
            .get(l)
            .copied()
            .flatten()
            .and_then(|a| out.events.get(&a))
    };
    for (&at, event) in out.events.iter().filter(|(_, e)| e.call && e.arity == 1) {
        let TerminatorKind::Call { func, .. } = &b.basic_blocks[at.block].terminator().kind else {
            continue;
        };
        let Some((id, _)) = func.const_fn_def() else {
            continue;
        };
        if !tcx
            .def_path_str(id)
            .starts_with("core::fmt::rt::Argument::")
        {
            continue;
        }
        let Some((_, arg, _, _)) = event.inputs.first() else {
            continue;
        };
        let Some(read) = def(&arg.local) else {
            continue;
        };
        let [(_, place, Kind::Shared, _)] = read.inputs.as_slice() else {
            continue;
        };
        let [EndProjection::Field(field), EndProjection::Deref] = place.projection.as_slice()
        else {
            continue;
        };
        let Some(pack) = def(&place.local).filter(|e| e.aggregate.is_some()) else {
            continue;
        };
        let Some((_, item, _, _)) = pack.inputs.iter().find(|(i, _, _, _)| i == field) else {
            continue;
        };
        let Some(borrow) = def(&item.local) else {
            continue;
        };
        let [(_, source, Kind::Shared, _)] = borrow.inputs.as_slice() else {
            continue;
        };
        out.format_pack.insert(at, place.local);
        out.format_uses
            .entry((place.local, source.clone()))
            .or_default()
            .push(at);
    }
    out.places(tcx, b);
    out.references = out.references_in_calls(tcx, b);
    out
}

impl Registry {
    pub(crate) fn flow(
        &self,
        m: &BodyModel,
        p: P,
        local: Local,
        marks: impl IntoIterator<Item = Location>,
        slot: String,
        leg: &Leg,
    ) -> String {
        let mut flows = self.flows.borrow_mut();
        let i = flows.len();
        flows.push(p);
        let marks = marks
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(MarkRef::Operand)
            .collect();
        self.record(
            m,
            Request {
                template: Template::Flow(i),
                local,
                marks,
                source_use: None,
                segment: None,
                leg: leg.clone(),
                slot,
                qualifier: Some(String::new()),
            },
        )
    }
    pub(crate) fn format_use(&self, anchor: Location, src: &PlaceId) -> Option<Location> {
        let pack = *self.transfers.format_pack.get(&anchor)?;
        let [at] = self
            .transfers
            .format_uses
            .get(&(pack, src.clone()))?
            .as_slice()
        else {
            return None;
        };
        Some(*at)
    }
    pub(crate) fn single_argument(&self, call: Location) -> Option<usize> {
        (self.transfers.get(&call)?.arity == 1).then_some(0)
    }
    pub(crate) fn stores(&self, l: Local) -> impl Iterator<Item = Location> + '_ {
        self.transfers.defs(l)
    }
    pub(crate) fn closure_at(&self, issue: Location) -> Option<Location> {
        let tmp = self.transfers.get(&issue)?.dest.as_ref()?;
        let mut defs = self
            .transfers
            .iter()
            .filter(|(_, e)| e.closure && e.inputs.iter().any(|(_, p, ..)| p == tmp));
        let at = *defs.next()?.0;
        defs.next().is_none().then_some(at)
    }
    // fam-2b supplies one typed trace. fam-2a solves it over the final
    // domain, never combining support buckets from separate observations.
    pub(super) fn transfer_provenance(&self, q: &Request, i: usize) -> Option<Trace<'_>> {
        let p = self.flows.borrow().get(i)?.clone();
        // These need compound provenance (e.g. the success edge of
        // Try::branch). Do not audit them as whole-value transfers.
        if matches!(
            p,
            P::ClosureInit { .. }
                | P::Derived { .. }
                | P::Replaced { .. }
                | P::Prepared { .. }
                | P::StoredInto { reborrow: true, .. }
        ) {
            return None;
        }
        let local = match p {
            P::ReturnedRef { lender } => Local::from_usize(lender),
            _ => q.local,
        };
        Some(Trace {
            events: &self.transfers,
            local,
            p,
        })
    }
    pub(super) fn transfer_support(&self, f: &BodyFacts, d: &Domain, t: Trace<'_>) -> Option<Support> {
        Some(solve(f, d, &t, Budget::default()))
    }
}

pub(super) struct Trace<'a> {
    events: &'a Operands,
    local: Local,
    p: P,
}
impl Monitor for Trace<'_> {
    // A source can reach several temporaries and individual fields.
    type S = BTreeSet<PlaceId>;
    fn init(&self) -> Self::S {
        BTreeSet::new()
    }
    fn needs_via(&self, _: &Self::S) -> bool {
        false
    }
    fn at_end(&self, _: &Self::S) -> bool {
        false
    }
    fn observes_interruption(&self) -> bool {
        !matches!(self.p, P::Called { .. })
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let Cut::At(at) = cut else {
            return Step::Continue(s.clone());
        };
        let Some(e) = self.events.get(&at) else {
            return Step::Continue(s.clone());
        };
        if let P::Called { callee } = self.p {
            return if ph != Phase::Before && e.call && point(at) == callee {
                Step::Yes
            } else {
                Step::Continue(s.clone())
            };
        }
        let mut next = s.clone();
        if let Some(d) = &e.dest {
            next.retain(|p| !d.contains(p));
        }
        let mut hit = false;
        let dest = e.dest.as_ref().unwrap();
        if let P::Returned {
            producer: Some(loc), ..
        } = self.p
        {
            if point(at) == loc && e.call {
                next.insert(dest.clone());
            }
        }
        for (i, src, k, reference) in &e.inputs {
            let root = src.local == self.local;
            let carried = s.contains(src);
            let mut target = dest.clone();
            if let Some(base) = &e.aggregate {
                target.projection.extend_from_slice(base);
                target.projection.push(EndProjection::Field(*i));
            }
            let direct = match &self.p {
                P::Moved { from, .. } => src == from && *k == Kind::Move,
                P::Copied { from, .. } => src == from && *k == Kind::Copy,
                P::StoredInto { from, copy, .. } => src == from && *k == if *copy { Kind::Copy } else { Kind::Move },
                P::ReturnedRef { .. } | P::PassedByRef { .. } | P::Captured { .. } | P::WrittenThrough { .. } => root,
                P::Returned { producer, .. } => producer.is_none() && root,
                P::IteratorInput { .. } => root && *k == Kind::Move,
                P::Called { .. } => root,
                _ => false,
            };
            let reaches = direct || carried;
            let reference_flow = matches!(
                self.p,
                P::ReturnedRef { .. } | P::PassedByRef { .. } | P::Captured { .. } | P::WrittenThrough { .. }
            );
            let indirect = reference_flow
                && src.projection.first() == Some(&EndProjection::Deref)
                && s.contains(&PlaceId::local(src.local));
            if (reaches || indirect)
                && !e.call
                && (e.inputs.len() == 1 || e.aggregate.is_some())
                && (reference_flow || matches!(k, Kind::Move | Kind::Copy))
            {
                next.insert(target.clone());
            }
            if *k == Kind::Move {
                next.retain(|p| !src.contains(p) || dest.contains(p));
            }
            if *k == Kind::Move || *k == Kind::Copy {
                for p in s.iter().filter(|p| src.contains(p) && p != &src) {
                    let mut carried = target.clone();
                    carried
                        .projection
                        .extend_from_slice(&p.projection[src.projection.len()..]);
                    if !e.call && carried.projection.len() <= 16 {
                        next.insert(carried);
                    }
                }
            }
            hit |= match &self.p {
                P::Moved { to, callee, .. } | P::Copied { to, callee, .. } => {
                    reaches
                        && to.is_none_or(|l| l == dest.local.index())
                        && callee.is_none_or(|c| e.call && c == point(at))
                }
                P::IteratorInput { call } => e.call && point(at) == *call && reaches,
                P::PassedByRef { mutable, callee, arg } => {
                    e.call
                        && *callee == point(at)
                        && reaches
                        && arg.is_none_or(|a| a == *i)
                        && reference == &Some(*mutable)
                }
                P::StoredInto { place, .. } => reaches && target == *place,
                P::Captured { by, mutable, call } => {
                    *by == point(at)
                        && e.closure
                        && reaches
                        && reference == &Some(*mutable)
                        && call.is_none_or(|c| {
                            self.events
                                .iter()
                                .any(|(loc, ev)| point(*loc) == c && ev.receives_closure)
                        })
                }
                _ => false,
            };
        }
        if let P::StoredInto { place, .. } = &self.p {
            hit |= dest.contains(place) && next.contains(place);
        }
        hit |= match self.p {
            P::ReturnedRef { .. } => dest.local == RETURN_PLACE && next.contains(dest),
            P::Returned { to, .. } => dest.local.index() == to && !e.projected && next.contains(dest),
            P::Called { callee } => e.call && point(at) == callee,
            P::WrittenThrough { through, .. } => {
                e.projected
                    && through.is_none_or(|l| {
                        dest.local.index() == l && dest.projection.first() == Some(&EndProjection::Deref)
                    })
                    && (dest.local == self.local || s.contains(&PlaceId::local(dest.local)))
            }
            _ => false,
        };
        if ph == Phase::Inside {
            if hit {
                Step::Yes
            } else {
                Step::No
            }
        } else {
            Step::Continue(next)
        }
    }
}

/// Returns `true` iff a local callee's MIR body has a value-flow path from any
/// reference argument (`_1..=arg_count`) into `RETURN_PLACE` (`_0`).
/// If `false` (e.g. `Wrapped::deref_mut` or `produce` returning `Box::leak`),
/// the returned reference does not point into the argument despite the lifetime
/// constraint in the signature.
fn local_callee_flows_arg_to_return(tcx: TyCtxt<'_>, local_def: rustc_hir::def_id::LocalDefId) -> bool {
    if !tcx.is_mir_available(local_def.to_def_id())
        || !matches!(
            tcx.def_kind(local_def),
            rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn
        )
    {
        return true;
    }
    let callee = &crate::portable::get_body_with_borrowck_facts(tcx, local_def).body;
    let mut tainted: BTreeSet<Local> = BTreeSet::from([RETURN_PLACE]);
    let mut changed = true;
    while changed {
        changed = false;
        for bb in callee.basic_blocks.iter() {
            for stmt in &bb.statements {
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                if !tainted.contains(&a.0.local) {
                    continue;
                }
                let mut add_op = |op: &Operand<'_>| {
                    if let Some(p) = op.place() {
                        if tainted.insert(p.local) {
                            changed = true;
                        }
                    }
                };
                match &a.1 {
                    Rvalue::Use(op) | Rvalue::Cast(_, op, _) => add_op(op),
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => {
                        if tainted.insert(p.local) {
                            changed = true;
                        }
                    }
                    Rvalue::Aggregate(_, ops) => {
                        for op in ops.iter() {
                            add_op(op);
                        }
                    }
                    _ => {}
                }
            }
            if let TerminatorKind::Call { args, destination, .. } = &bb.terminator().kind {
                if tainted.contains(&destination.local) {
                    for arg in args {
                        if let Some(p) = arg.node.place() {
                            if tainted.insert(p.local) {
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
    }
    (1..=callee.arg_count).any(|i| {
        let local = Local::from_usize(i);
        callee.local_decls[local].ty.is_ref() && tainted.contains(&local)
    })
}

impl Operands {
    /// Whether `start`'s value-flow provenance passes through a local call in
    /// `opaque_return_calls` (whose body does not derive its return from its
    /// reference argument).
    pub(crate) fn derived_through_opaque_call(&self, start: Local) -> bool {
        let mut todo = vec![start];
        let mut seen = BTreeSet::new();
        while let Some(local) = todo.pop() {
            if !seen.insert(local) {
                continue;
            }
            for (&at, ev) in &self.events {
                if ev.dest.as_ref().is_some_and(|d| d.local == local) {
                    if self.opaque_return_calls.contains(&at) {
                        return true;
                    }
                    for &(_, ref p, _, _) in &ev.inputs {
                        todo.push(p.local);
                    }
                }
            }
        }
        false
    }
}
