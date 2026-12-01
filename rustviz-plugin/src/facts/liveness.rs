//! Reference-slot liveness. A reference slot is live at a boundary when it
//! holds a reference (it is initialized) and either rustc's own liveness
//! (`MaybeLiveLocals`) says the slot is read later, or a loan of the slot
//! or of a place under it is still in scope. The loan's kind doesn't
//! matter, and neither does whether the reference itself carries a local
//! loan: a `&'static str` read later is live, and so is a slot something
//! else still borrows. `holds` keeps describing what the reference
//! restricts, not whether it is in use.
use super::schema::{ReferenceType, State};
use rustc_middle::mir::{Body, Local, Location, Place};
use rustc_middle::ty::TyCtxt;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows};
use rustc_mir_dataflow::impls::MaybeLiveLocals;
use rustc_mir_dataflow::{Analysis, ResultsCursor};

/// Whether a reference slot is in use. Agreement between snapshots
/// (`agree_cells`, interval merging) compares what a cell restricts and
/// holds, as before liveness was recorded, so this flag doesn't take part
/// in cell equality.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Live(pub bool);

impl PartialEq for Live {
    fn eq(&self, _: &Self) -> bool { true }
}

impl Eq for Live {}

pub(crate) struct Liveness<'mir, 'tcx> {
    live: ResultsCursor<'mir, 'tcx, MaybeLiveLocals>,
    loans: ResultsCursor<'mir, 'tcx, Borrows<'mir, 'tcx>>,
    /// Base local of each loan's borrowed place, by loan index.
    lenders: Vec<Local>,
}

impl<'mir, 'tcx> Liveness<'mir, 'tcx> {
    pub(crate) fn new(tcx: TyCtxt<'tcx>, body: &'mir Body<'tcx>, bwf: &'mir BodyWithBorrowckFacts<'tcx>) -> Self {
        let borrows = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set);
        Self {
            live: MaybeLiveLocals.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            loans: borrows.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            lenders: bwf.borrow_set.location_map().values().map(|borrow| borrow.borrowed_place().local).collect(),
        }
    }

    /// A loan of the local or of a place under it (`&slot`, `&*slot`,
    /// `&(*slot).f`) is in scope at the boundary.
    pub(crate) fn lent_under(&mut self, local: Local, exits: &[Location], after: bool, edge_to: Option<Location>) -> bool {
        let lenders = &self.lenders;
        let mut lent = |cursor: &mut ResultsCursor<'mir, 'tcx, Borrows<'mir, 'tcx>>| cursor.get().iter()
            .any(|loan| lenders.get(loan.index()) == Some(&local));
        if let Some(to) = edge_to {
            self.loans.seek_before_primary_effect(to);
            return lent(&mut self.loans);
        }
        exits.iter().any(|&at| {
            if after { self.loans.seek_after_primary_effect(at) } else { self.loans.seek_before_primary_effect(at) }
            lent(&mut self.loans)
        })
    }

    /// The local's current value is read later on some path from the
    /// boundary: after the row's exits (`after`), or before its entries.
    /// A selected outgoing edge is read at its target.
    pub(crate) fn read_later(&mut self, local: Local, exits: &[Location], after: bool, edge_to: Option<Location>) -> bool {
        if let Some(to) = edge_to {
            // Backward analysis: "after the primary effect" is the state
            // on entry to the statement in program order.
            self.live.seek_after_primary_effect(to);
            return self.live.get().contains(local);
        }
        exits.iter().any(|&at| {
            if after { self.live.seek_before_primary_effect(at) } else { self.live.seek_after_primary_effect(at) }
            self.live.get().contains(local)
        })
    }

    /// Record the live reference columns of a boundary state. Field slots
    /// share their local's liveness with sibling fields, so they keep the
    /// loans their own origins carry as the sign of use.
    pub(crate) fn mark(&mut self, st: &mut State, slots: &[(Place<'tcx>, &String, ReferenceType)],
        exits: &[Location], after: bool, edge_to: Option<Location>,
    ) {
        for (slot, name, _) in slots {
            if st.locals.get(*name) != Some(&Some(slot.local)) { continue; }
            if !matches!(st.state.get(*name), Some(&"own" | &"partly")) { continue; }
            let live = if slot.projection.is_empty() {
                st.holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || self.read_later(slot.local, exits, after, edge_to)
                    || self.lent_under(slot.local, exits, after, edge_to)
                    // Rustc records no loan for a reborrow through a shared
                    // reference (`&(*o).0`, `&v[0]` with `v: &Vec`). The
                    // untracked-placeholder pass finds such a reborrow of a
                    // parameter still in scope.
                    || st.caller_reborrow.contains(&slot.local)
                    // A mutable lend of the slot or its current referent
                    // whose loan the in-scope analysis attributes elsewhere.
                    || st.lent_references.contains(*name)
            } else {
                st.holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || st.field_holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || st.caller_reborrow.contains(&slot.local) || st.lent_references.contains(*name)
            };
            if live { st.live_references.insert((*name).clone()); }
        }
        for (place, cell) in st.synthetic.iter_mut() {
            if cell.reference_type.is_none() || !cell.init.has_value() { continue; }
            cell.live.0 = !cell.holds.is_empty() || (!cell.lent.is_empty()
                || place.projection.is_empty() && (self.read_later(place.local, exits, after, edge_to)
                    || self.lent_under(place.local, exits, after, edge_to)));
        }
    }
}
