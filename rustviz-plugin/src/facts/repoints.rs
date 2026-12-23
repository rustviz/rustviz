//! Incoming reference stores in one borrowck body.
use crate::facts::type_parts::SamePart as _;
use super::Occurrence;
use rustc_middle::mir::{Body, Local, Location, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TyKind};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use rustc_data_structures::fx::FxHashMap;

#[cfg(test)]
mod tests;

/// An indirect write can replace a slot even when an explicit store
/// intervenes between taking its address and using the pointer.
pub(super) fn addressed_slots<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Vec<Place<'tcx>> {
    use rustc_middle::mir::{BorrowKind, Rvalue};
    body.basic_blocks
        .iter()
        .filter(|data| !data.is_cleanup)
        .flat_map(|data| &data.statements)
        .filter_map(|statement| {
            let StatementKind::Assign(write) = &statement.kind else { return None };
            match write.1 {
                Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place) if !place.is_indirect() => {
                    Some(tcx.erase_and_anonymize_regions(place))
                }
                _ => None,
            }
        })
        .collect()
}

/// fubatch1 item 1: where each slot's address is taken (`addressed_slots`),
/// with the blocks a path from there can reach: before its address is
/// taken, nothing but the slot's own name can write it.
pub(super) fn address_reach<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Vec<(Place<'tcx>, Location, BTreeSet<rustc_middle::mir::BasicBlock>)> {
    use rustc_middle::mir::{BorrowKind, Rvalue};
    let mut out = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        for (statement_index, statement) in data.statements.iter().enumerate() {
            let StatementKind::Assign(write) = &statement.kind else { continue };
            let (Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place)) = write.1 else { continue };
            if place.is_indirect() { continue; }
            let mut reach = BTreeSet::new();
            let mut work: Vec<_> = crate::facts::graph::borrow_edges(data.terminator()).collect();
            while let Some(next) = work.pop() {
                if reach.insert(next) { work.extend(crate::facts::graph::borrow_edges(body.basic_blocks[next].terminator())); }
            }
            out.push((tcx.erase_and_anonymize_regions(place), Location { block, statement_index }, reach));
        }
    }
    out
}

#[derive(Default, Clone)]
pub(super) struct Incoming {
    pub sites: BTreeSet<Occurrence>,
    pub uninitialized: bool,
    pub argument: bool,
    pub unknown: bool,
}

/// One incoming edge's part in a slot's definitions (`definition_table`).
enum Edge {
    Site(Option<Location>),
    Unknown,
    Uninitialized,
    Through,
}

/// What reaches each location. (One value for all the locations of straight
/// code that leaves the slot alone.)
type Definitions = Vec<Rc<Incoming>>;

/// The locations with predecessors, each behind those before it unless a
/// loop goes back. What reaches them is then known in a pass or two.
#[derive(Default)]
pub(super) struct Order {
    /// With the places of its predecessors in here.
    all: Vec<(Location, Vec<Option<usize>>)>,
    at: FxHashMap<Location, usize>,
}

pub(super) struct IncomingStores<'a, 'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub body: &'a Body<'tcx>,
    pub preds: BTreeMap<Location, Vec<Location>>,
    pub addressed: Vec<Place<'tcx>>,
    /// `address_reach`.
    pub address_reach: Vec<(Place<'tcx>, Location, BTreeSet<rustc_middle::mir::BasicBlock>)>,
    /// fubatch1 item 1: the stores through a mutable reference that
    /// definitely points to one slot (`slot_writes`): `*p = value`, and a
    /// `mem::swap`'s or `mem::replace`'s slots on the call's return edge.
    pub writes: super::slot_writes::SlotWrites<'tcx>,
    pub moves: &'a rustc_mir_dataflow::move_paths::MoveData<'tcx>,
    /// `definitions` of each (normalized) slot, at every location with
    /// predecessors: a pure function of the fields above, asked for once
    /// per row and column (`DirectHolders::occupancy`).
    /// (Only `get`/`insert`: never iterated, so its order can't reach the
    /// output.)
    pub memo: std::cell::RefCell<FxHashMap<Place<'tcx>, Rc<Definitions>>>,
    pub order: std::cell::OnceCell<Order>,
}

impl<'a, 'tcx> IncomingStores<'a, 'tcx> {
    #[cfg(test)]
    pub fn new(
        tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
        moves: &'a rustc_mir_dataflow::move_paths::MoveData<'tcx>,
    ) -> Self {
        let mut preds: BTreeMap<Location, Vec<Location>> = BTreeMap::new();
        for &block in runs {
            let terminator = body.terminator_loc(block);
            for statement_index in 0..terminator.statement_index {
                let at = Location { block, statement_index };
                preds.entry(at.successor_within_block()).or_default().push(at);
            }
            for next in super::rows::real_successor_blocks(body, block).into_iter().filter(|b| runs.contains(b)) {
                preds.entry(next.start_location()).or_default().push(terminator);
            }
        }
        let writes = super::slot_writes::slot_writes(tcx, body);
        Self { tcx, body, preds, addressed: addressed_slots(tcx, body), address_reach: address_reach(tcx, body), writes, moves, memo: Default::default(), order: Default::default() }
    }

    /// The two slots of the `mem::swap` call at `at`.
    pub(super) fn swap_at(&self, at: Location) -> Option<[Place<'tcx>; 2]> {
        self.writes.swaps().into_iter().find(|(here, _)| *here == at).map(|(_, slots)| slots)
    }

    /// The slot write at `at` that stores (all of) `slot`.
    pub(super) fn write_of(&self, at: Location, slot: Place<'tcx>) -> Option<&super::slot_writes::SlotWrite<'tcx>> {
        self.writes.at(at).iter().find(|w| super::places::place_under(slot, w.slot))
    }

    /// A call's slot write on its normal return edge defines `slot` from
    /// the *pre-call* value in the other slot (a swap, including a subplace
    /// of an aggregate) or from the call's argument (a replace): that
    /// place, or `Some(None)` where the argument is a constant.
    pub(super) fn write_source(&self, at: Location, slot: Place<'tcx>) -> Option<Option<Place<'tcx>>> {
        use super::slot_writes::WriteFrom;
        let write = self.write_of(at, slot)?;
        let rest = &slot.projection[write.slot.projection.len()..];
        match write.from {
            WriteFrom::Slot(other) => Some(Some(other.same_part(rest, self.body, self.tcx))),
            WriteFrom::Argument(i) => {
                let TerminatorKind::Call { args, .. } = &self.body[at.block].terminator().kind else { return Some(None) };
                Some(args.get(i).and_then(|a| a.node.place()).map(|p| p.same_part(rest, self.body, self.tcx)))
            }
            WriteFrom::Rvalue => None,
        }
    }

    /// Normalize fixed array coordinates, including indices whose reaching
    /// definitions all evaluate to the same MIR constant. An index local is
    /// an operand, so its identity alone cannot identify array storage.
    pub(super) fn slot_before(&self, at: Location, place: Place<'tcx>) -> Option<Place<'tcx>> {
        let mut out = Place::from(place.local);
        for step in place.projection.iter() {
            out = match step {
                ProjectionElem::Field(..) | ProjectionElem::Downcast(..) => self.tcx.mk_place_elem(out, step),
                ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } => {
                    let TyKind::Array(_, len) = *super::body::decl_place_ty(self.tcx, self.body, out).kind() else { return None };
                    let len = len.try_to_target_usize(self.tcx)?;
                    let offset = match step {
                        ProjectionElem::Index(index) => self.constant_index(at, index)?,
                        ProjectionElem::ConstantIndex { offset, from_end: true, .. } => len.checked_sub(offset)?,
                        ProjectionElem::ConstantIndex { offset, .. } => offset,
                        _ => unreachable!(),
                    };
                    if offset >= len { return None; }
                    super::direct_holders::element(self.tcx, out, offset, len)
                }
                _ => return None,
            };
        }
        Some(out)
    }

    fn constant_index(&self, at: Location, index: rustc_middle::mir::Local) -> Option<u64> {
        if self.body.local_decls[index].is_user_variable() { return None; }
        let defs = self.definitions(at, index.into());
        if defs.unknown || defs.uninitialized || defs.argument || defs.sites.len() != 1 { return None; }
        let site = defs.sites.iter().next()?;
        let st = self.body[site.at.block].statements.get(site.at.statement_index)?;
        let StatementKind::Assign(pair) = &st.kind else { return None };
        if pair.0.as_local() != Some(index) { return None; }
        let Rvalue::Use(op) = &pair.1 else { return None };
        u64::try_from(op.constant()?.const_.try_to_scalar_int()?.to_bits_unchecked()).ok()
    }

    /// Stop each normal incoming path independently. An uninitialized arm
    /// contributes no loan, but its sibling's definition still reaches the join.
    pub fn definitions(&self, point: Location, slot: Place<'tcx>) -> Rc<Incoming> {
        let mut result = Incoming::default();
        let Some(slot) = self.slot_before(point, slot) else {
            result.unknown = true;
            return Rc::new(result);
        };
        let (tcx, body) = (self.tcx, self.body);
        if slot.iter_projections().any(|(base, _)| base.ty(&body.local_decls, tcx).ty.is_union()) {
            result.unknown = true;
            return Rc::new(result);
        }
        let known = self.memo.borrow().get(&slot).cloned();
        let table = known.unwrap_or_else(|| {
            let table = Rc::new(self.definition_table(slot));
            self.memo.borrow_mut().insert(slot, table.clone());
            table
        });
        self.order().at.get(&point).map(|&i| table[i].clone()).unwrap_or_else(|| Rc::new(self.entry_definitions(slot)))
    }

    /// What reaches a location with no predecessor: the argument, or no value.
    fn entry_definitions(&self, slot: Place<'tcx>) -> Incoming {
        let mut result = Incoming::default();
        if self.body.args_iter().any(|l| l == slot.local) { result.argument = true; } else { result.uninitialized = true; }
        result
    }

    /// The definitions of `slot` reaching every location with predecessors.
    /// Along each incoming edge: the store or call that defines the slot
    /// there, a flag that stops that path, or whatever reaches the edge's
    /// source. That is a union over the edges, so it's the least fixpoint
    /// of that equation over the CFG (which has loops).
    fn definition_table(&self, slot: Place<'tcx>) -> Definitions {
        let order = self.order();
        let base: Vec<(Incoming, Vec<Option<usize>>)> = order.all.iter().map(|(next, before)| {
            let mut own = Incoming::default();
            let mut through = Vec::new();
            for (&at, from) in self.preds[next].iter().zip(before) {
                match self.edge(slot, at, *next) {
                    Edge::Site(successor) => { own.sites.insert(Occurrence { at, exit: None, successor }); }
                    Edge::Unknown => own.unknown = true,
                    Edge::Uninitialized => own.uninitialized = true,
                    Edge::Through => through.push(*from),
                }
            }
            (own, through)
        }).collect();
        let entry = Rc::new(self.entry_definitions(slot));
        let nothing = Rc::new(Incoming::default());
        let passes = |own: &Incoming| own.sites.is_empty() && !own.uninitialized && !own.argument && !own.unknown;
        let mut out: Definitions = base.iter().map(|(own, _)| if passes(own) { nothing.clone() } else { Rc::new(own.clone()) }).collect();
        let same = |a: &Incoming, b: &Incoming| a.sites.len() == b.sites.len() && a.uninitialized == b.uninitialized
            && a.argument == b.argument && a.unknown == b.unknown;
        let mut changed = true;
        while std::mem::take(&mut changed) {
            crate::work::work(crate::work::Work::Definitions, base.len());
            for (n, (own, through)) in base.iter().enumerate() {
                let from = |at: &Option<usize>, out: &Definitions| at.map_or(&entry, |i| &out[i]).clone();
                // (Nothing happens to the slot on the only way here.)
                if let ([at], true) = (through.as_slice(), passes(own)) {
                    let from = from(at, &out);
                    if !Rc::ptr_eq(&from, &out[n]) && !same(&from, &out[n]) { out[n] = from; changed = true; }
                    continue;
                }
                if through.is_empty() { continue; }
                let mut acc = (*out[n]).clone();
                for at in through {
                    let from = from(at, &out);
                    acc.sites.extend(from.sites.iter().copied());
                    acc.uninitialized |= from.uninitialized;
                    acc.argument |= from.argument;
                    acc.unknown |= from.unknown;
                }
                if !same(&acc, &out[n]) { out[n] = Rc::new(acc); changed = true; }
            }
        }
        out
    }

    fn order(&self) -> &Order {
        self.order.get_or_init(|| {
            let mut at: Vec<Location> = vec![];
            let last = self.preds.keys().map(|l| (l.block, l.statement_index)).fold(BTreeMap::new(), |mut all: BTreeMap<_, Vec<usize>>, (b, i)| { all.entry(b).or_default().push(i); all });
            let blocks = self.body.basic_blocks.reverse_postorder();
            for block in blocks { at.extend(last.get(block).into_iter().flatten().map(|&statement_index| Location { block: *block, statement_index })); }
            // (Blocks nothing leads to come last.)
            let there: BTreeSet<_> = blocks.iter().copied().collect();
            at.extend(self.preds.keys().filter(|l| !there.contains(&l.block)).copied());
            let index: FxHashMap<Location, usize> = at.iter().enumerate().map(|(i, l)| (*l, i)).collect();
            let all = at.iter().map(|l| (*l, self.preds[l].iter().map(|p| index.get(p).copied()).collect())).collect();
            Order { all, at: index }
        })
    }

    /// What one incoming edge `at -> next` contributes to `slot`'s definitions.
    fn edge(&self, slot: Place<'tcx>, at: Location, next: Location) -> Edge {
        let Self { tcx, body, address_reach, moves, writes, .. } = self;
        let tcx = *tcx;
        let under = super::places::place_under;
        let defines = |at, dst: Place<'tcx>| dst.local == slot.local
            && self.slot_before(at, dst).is_some_and(|dst| under(slot, dst));
        let overlaps = |place: Place<'tcx>| {
            place.local == slot.local && !place.is_indirect()
                && rustc_borrowck::consumers::places_conflict(tcx, body, place, slot, rustc_borrowck::consumers::PlaceConflictBias::Overlap)
        };
        // (Only where a path from the address being taken reaches this
        // edge: a call before it can't write the slot.)
        let exposed = address_reach.iter().any(|(place, taken, reach)| overlaps(*place)
            && (reach.contains(&at.block) || taken.block == at.block && taken.statement_index < at.statement_index));
                let data = &body[at.block];
                let def = if let Some(st) = data.statements.get(at.statement_index) {
                    match &st.kind {
                        // (fubatch1 item 1: a store through a reference that
                        // definitely points to this slot defines it; one
                        // into another slot doesn't touch it.)
                        StatementKind::Assign(_) if !self.writes.at(at).is_empty() => {
                            if self.write_of(at, slot).is_some() {
                                Some(None)
                            } else if self.writes.at(at).iter().any(|w| overlaps(w.slot)) {
                                return Edge::Unknown;
                            } else {
                                None
                            }
                        }
                        StatementKind::Assign(write) if defines(at, write.0) => Some(None),
                        StatementKind::Assign(write) if overlaps(write.0)
                            && self.slot_before(at, write.0).is_none() => {
                            return Edge::Unknown;
                        }
                        StatementKind::SetDiscriminant { place, .. } if overlaps(**place) => {
                            return Edge::Unknown;
                        }
                        StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == slot.local => {
                            return Edge::Uninitialized;
                        }
                        StatementKind::Assign(write) if !write.0.is_indirect() => None,
                        StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop
                        | StatementKind::FakeRead(..) | StatementKind::AscribeUserType(..) | StatementKind::PlaceMention(..) => None,
                        _ if exposed => {
                            // Taking the address does not write the slot. An
                            // indirect store or opaque effect may do so.
                            return Edge::Unknown;
                        }
                        _ => None,
                    }
                } else {
                    match data.terminator().kind {
                        TerminatorKind::Call { destination, target: Some(target), .. }
                            if target.start_location() == next && defines(at, destination) => Some(Some(next)),
                        TerminatorKind::Call { target: Some(target), .. }
                            if target.start_location() == next && !writes.at(at).is_empty() => {
                            if self.write_of(at, slot).is_some() {
                                Some(Some(next))
                            } else if writes.at(at).iter().any(|w| overlaps(w.slot)) {
                                return Edge::Unknown;
                            } else {
                                None
                            }
                        }
                        TerminatorKind::Call { ref func, ref args, .. } if exposed
                            && matches!(slot.projection.as_slice(), [ProjectionElem::Field(..)])
                            && body.local_decls[slot.local].ty.is_closure()
                            && func.const_fn_def().is_some_and(|(def, _)| tcx.trait_of_assoc(def) == tcx.lang_items().fn_mut_trait())
                            && args.first().and_then(|arg| arg.node.place())
                                .and_then(|arg| super::call_wording::operand_borrow(body, at, arg))
                                .is_some_and(|(_, place)| place.as_local() == Some(slot.local)) =>
                        {
                            // A closure's own call can change the referent
                            // of a captured borrow, but cannot replace the
                            // compiler-generated reference in its environment.
                            None
                        }
                        TerminatorKind::Goto { .. } | TerminatorKind::SwitchInt { .. }
                        | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. }
                        | TerminatorKind::Assert { .. } => None,
                        _ if exposed => {
                            return Edge::Unknown;
                        }
                        TerminatorKind::InlineAsm { .. } => {
                            return Edge::Unknown;
                        }
                        _ => None,
                    }
                };
        if let Some(successor) = def {
            Edge::Site(successor)
        } else if moves.loc_map[at].iter().any(|m| defines(at, moves.move_paths[moves.moves[*m].path].place)) {
            Edge::Uninitialized
        } else {
            Edge::Through
        }
    }

    /// A value reaching this boundary can be an enum variant with no payload.
    pub(super) fn has_fieldless_variant(&self, at: Location, local: Local) -> bool {
        use rustc_middle::mir::{AggregateKind, Operand};
        let TyKind::Adt(def, _) = self.body.local_decls[local].ty.kind() else { return false; };
        if !def.is_enum() || !def.variants().iter().any(|v| v.fields.is_empty()) {
            return false;
        }
        let mut work = vec![(at, local)];
        let mut seen = BTreeSet::new();
        while let Some((at, local)) = work.pop() {
            if !seen.insert((at, local)) { continue; }
            for &site in &self.definitions(at, local.into()).sites {
                let Some(statement) = self.body[site.at.block].statements.get(site.at.statement_index) else { continue; };
                let StatementKind::Assign(write) = &statement.kind else { continue; };
                match &write.1 {
                    Rvalue::Aggregate(kind, operands)
                        if operands.is_empty() && matches!(**kind, AggregateKind::Adt(id, ..) if id == def.did()) =>
                        return true,
                    Rvalue::Use(Operand::Copy(src) | Operand::Move(src)) => {
                        if let Some(src) = src.as_local() {
                            work.push((site.at, src));
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    }
}
