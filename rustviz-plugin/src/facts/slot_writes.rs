//! fubatch1 item 1: one rule for what a write through a mutable reference
//! does to the place the reference points to, from MIR alone.
//!
//! A reference slot (a place whose type holds a reference: `r1: &String`,
//! `slot: Option<&String>`) can be given a new value without being named:
//! `*r2 = &mut b` with `r2 = &mut r1`; `mem::swap(&mut r1, &mut r2)`;
//! `mem::replace(&mut r, &c)`. Where the pointer written through
//! definitely points to one slot, the write is that slot's definition, as
//! an assignment to it would be:
//! - a statement `*p.. = value` stores `value` into the slot;
//! - `mem::swap(p, q)` stores, on its return edge, each slot's value from
//!   before the call into the other;
//! - `mem::replace(p, value)` stores `value` into the slot on its return
//!   edge.
//!
//! "Definitely points to" is decided without any dataflow: the pointer's
//! value comes from a chain of single assignments to compiler locals
//! nobody borrows mutably (`_7 = &mut _3`, `_9 = &mut (*_7)`, `_t =
//! (move _7, ..)` then `(*(_t.0))`), ending at a mutable borrow of a place
//! with no dereference and no runtime index. A pointer with more than one
//! assignment, a parameter, a call's result or a value read through
//! another reference is not followed: its write stays unknown to its
//! readers (`flow::Unknown::Clobbered`, `repoints::Edge::Unknown`).
//!
//! The value flow (`flow::Flow`), the reference-slot stores
//! (`repoints::IncomingStores`) and the region holder of D2 all read their
//! indirect stores from here, so a swap (#1957) is one case of the rule.
use rustc_middle::mir::{Body, BorrowKind, Local, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{Ty, TyCtxt};
use std::collections::{BTreeMap, BTreeSet};

/// Where a slot write's value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteFrom<'tcx> {
    /// The statement's own right-hand side (`*p = value`).
    Rvalue,
    /// The value this other slot had before the call (`mem::swap`).
    Slot(Place<'tcx>),
    /// The call's argument at this index (`mem::replace`'s second).
    Argument(usize),
}

/// One slot given a new value at a location (a statement, or a call on its
/// return edge).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotWrite<'tcx> {
    /// The written place: no dereference, no runtime index.
    pub slot: Place<'tcx>,
    pub from: WriteFrom<'tcx>,
    /// The slot's type holds a reference (what the value flow follows:
    /// `flow::Flow` keeps any other written place unknown after the write,
    /// as before fubatch1).
    pub reference: bool,
}

#[derive(Default, Debug)]
pub(crate) struct SlotWrites<'tcx> {
    pub at: BTreeMap<Location, Vec<SlotWrite<'tcx>>>,
}

impl<'tcx> SlotWrites<'tcx> {
    /// The writes at `at`.
    pub(crate) fn at(&self, at: Location) -> &[SlotWrite<'tcx>] {
        self.at.get(&at).map_or(&[], Vec::as_slice)
    }

    /// The locations writing (all or part of) a slot of `local`.
    pub(crate) fn writing(&self, local: Local) -> Vec<Location> {
        self.at.iter().filter(|(_, ws)| ws.iter().any(|w| w.slot.local == local)).map(|(at, _)| *at).collect()
    }

    /// The locations writing the whole of `local` (a reference variable
    /// given another value, `*r2 = &mut b` with `r2 = &mut r1`).
    pub(crate) fn writing_whole(&self, local: Local) -> Vec<Location> {
        self.at.iter().filter(|(_, ws)| ws.iter().any(|w| w.slot.local == local && w.slot.projection.is_empty())).map(|(at, _)| *at).collect()
    }

    /// The swaps: each call's two slots.
    pub(crate) fn swaps(&self) -> Vec<(Location, [Place<'tcx>; 2])> {
        self.at.iter().filter_map(|(at, ws)| match ws.as_slice() {
            [SlotWrite { slot: a, from: WriteFrom::Slot(b), .. }, SlotWrite { slot: b2, from: WriteFrom::Slot(a2), .. }]
                if a == a2 && b == b2 => Some((*at, [*a, *b])),
            _ => None,
        }).collect()
    }
}

/// A type that holds a reference somewhere a write can replace it.
fn holds_reference(ty: Ty<'_>) -> bool {
    ty.walk().any(|arg| arg.as_type().is_some_and(|t| t.is_ref()))
}

/// Every slot write in `body`'s non-cleanup blocks.
pub(crate) fn slot_writes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> SlotWrites<'tcx> {
    let pointers = Pointers::new(tcx, body);
    let mut out = SlotWrites::default();
    let gate = |slot: Place<'tcx>| holds_reference(tcx.erase_and_anonymize_regions(slot.ty(body, tcx).ty));
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        for (statement_index, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &st.kind else { continue };
            let Some(slot) = pointers.written(assign.0) else { continue };
            out.at.entry(Location { block, statement_index }).or_default()
                .push(SlotWrite { slot, from: WriteFrom::Rvalue, reference: gate(slot) });
        }
        let TerminatorKind::Call { func, args, target: Some(_), .. } = &data.terminator().kind else { continue };
        let Some((def, _)) = func.const_fn_def() else { continue };
        let at = body.terminator_loc(block);
        let target = |op: &Operand<'tcx>| pointers.target(tcx.mk_place_deref(op.place()?));
        if tcx.is_diagnostic_item(rustc_span::sym::mem_swap, def) {
            let [left, right] = &args[..] else { continue };
            let (Some(left), Some(right)) = (target(&left.node), target(&right.node)) else { continue };
            if rustc_borrowck::consumers::places_conflict(tcx, body, left, right,
                rustc_borrowck::consumers::PlaceConflictBias::Overlap) { continue; }
            let reference = gate(left);
            out.at.entry(at).or_default().extend([
                SlotWrite { slot: left, from: WriteFrom::Slot(right), reference },
                SlotWrite { slot: right, from: WriteFrom::Slot(left), reference },
            ]);
        } else if tcx.is_diagnostic_item(rustc_span::Symbol::intern("mem_replace"), def) {
            let [dest, _] = &args[..] else { continue };
            let Some(slot) = target(&dest.node) else { continue };
            out.at.entry(at).or_default().push(SlotWrite { slot, from: WriteFrom::Argument(1), reference: gate(slot) });
        }
    }
    out
}

/// The single-assignment pointer chains of one body.
struct Pointers<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    /// Each local's one direct store, if it has exactly one and nothing
    /// borrows it mutably or takes its address.
    single: BTreeMap<Local, Location>,
}

impl<'a, 'tcx> Pointers<'a, 'tcx> {
    fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>) -> Self {
        let mut stores: BTreeMap<Local, Vec<Location>> = BTreeMap::new();
        let mut addressed = BTreeSet::new();
        for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
            for (statement_index, st) in data.statements.iter().enumerate() {
                let at = Location { block, statement_index };
                match &st.kind {
                    StatementKind::Assign(assign) => {
                        if !assign.0.is_indirect() { stores.entry(assign.0.local).or_default().push(at); }
                        if let Rvalue::Ref(_, BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p) = assign.1 {
                            if !p.is_indirect() { addressed.insert(p.local); }
                        }
                    }
                    StatementKind::SetDiscriminant { place, .. } => { addressed.insert(place.local); }
                    _ => {}
                }
            }
            match &data.terminator().kind {
                TerminatorKind::Call { destination, .. } if !destination.is_indirect() => {
                    stores.entry(destination.local).or_default().push(body.terminator_loc(block));
                }
                TerminatorKind::InlineAsm { .. } => return Self { tcx, body, single: BTreeMap::new() },
                _ => {}
            }
        }
        let single = stores.into_iter()
            .filter(|(local, at)| at.len() == 1 && !addressed.contains(local) && local.index() > body.arg_count)
            .map(|(local, at)| (local, at[0])).collect();
        Self { tcx, body, single }
    }

    /// The slot a write to `place` stores into, when `place` writes through
    /// a reference that definitely points to one slot (`(*_7)`, `(*_7).0`).
    fn written(&self, place: Place<'tcx>) -> Option<Place<'tcx>> {
        let k = super::flow::reference_deref(self.tcx, self.body, place)?;
        let rest = &place.projection[k + 1..];
        if rest.iter().any(|p| !matches!(p, ProjectionElem::Field(..) | ProjectionElem::Downcast(..))) { return None; }
        self.target(place)
    }

    /// The place `place` denotes, its dereferences resolved through
    /// single-assignment mutable borrows: no dereference, no index.
    fn target(&self, place: Place<'tcx>) -> Option<Place<'tcx>> {
        self.resolve(place, 0)
    }

    fn resolve(&self, place: Place<'tcx>, depth: usize) -> Option<Place<'tcx>> {
        if depth > 32 { return None; }
        let Some(k) = place.projection.iter().position(|p| p == ProjectionElem::Deref) else {
            return place.projection.iter().all(|p| matches!(p, ProjectionElem::Field(..) | ProjectionElem::Downcast(..)))
                .then_some(place);
        };
        let base = Place { local: place.local, projection: self.tcx.mk_place_elems(&place.projection[..k]) };
        // (A Box's contents are part of the Box's own place.)
        if !base.ty(self.body, self.tcx).ty.is_ref() { return None; }
        let pointee = self.pointer(base, depth + 1)?;
        self.resolve(pointee.project_deeper(&place.projection[k + 1..], self.tcx), depth + 1)
    }

    /// The place the mutable reference stored in `base` (no dereference)
    /// points to.
    fn pointer(&self, base: Place<'tcx>, depth: usize) -> Option<Place<'tcx>> {
        if depth > 32 { return None; }
        let at = *self.single.get(&base.local)?;
        let StatementKind::Assign(assign) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let (dst, value) = &**assign;
        let suffix = base.projection.strip_prefix(dst.projection.as_slice())?;
        match value {
            Rvalue::Ref(_, BorrowKind::Mut { .. }, borrowed) if suffix.is_empty() => self.resolve(*borrowed, depth + 1),
            Rvalue::Use(Operand::Move(src) | Operand::Copy(src)) | Rvalue::CopyForDeref(src) if !src.is_indirect() =>
                self.pointer(src.project_deeper(suffix, self.tcx), depth + 1),
            Rvalue::Aggregate(kind, ops) => {
                use rustc_middle::mir::AggregateKind;
                let suffix = match (&**kind, suffix) {
                    (AggregateKind::Adt(id, ..), _) if self.tcx.adt_def(*id).is_union() => return None,
                    (AggregateKind::Adt(_, variant, ..), [ProjectionElem::Downcast(_, selected), rest @ ..]) =>
                        if selected == variant { rest } else { return None },
                    (AggregateKind::Adt(id, ..), _) if self.tcx.adt_def(*id).is_enum() => return None,
                    (_, suffix) => suffix,
                };
                let [ProjectionElem::Field(field, _), rest @ ..] = suffix else { return None };
                let Some(Operand::Move(src) | Operand::Copy(src)) = ops.get(*field) else { return None };
                if src.is_indirect() { return None; }
                self.pointer(src.project_deeper(rest, self.tcx), depth + 1)
            }
            _ => None,
        }
    }
}
