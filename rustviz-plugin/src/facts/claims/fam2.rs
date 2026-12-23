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
                marks,
                leg: leg.clone(),
                slot,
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
}

/// Returns `true` iff a local callee's MIR body has a value-flow path from any
/// reference argument (`_1..=arg_count`) into `RETURN_PLACE` (`_0`).
/// If `false` (e.g. `Wrapped::deref_mut` or `produce` returning `Box::leak`),
/// the returned reference does not point into the argument despite the lifetime
/// constraint in the signature.
fn local_callee_flows_arg_to_return(tcx: TyCtxt<'_>, local_def: rustc_hir::def_id::LocalDefId) -> bool {
    if !crate::portable::has_body(tcx, local_def)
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

