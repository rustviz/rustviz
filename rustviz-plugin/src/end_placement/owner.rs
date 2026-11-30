//! Assign the complete release history of a loan to a drawing producer.
use crate::event_order::DroppedFieldLoan;
use crate::facts::repoints::ReferenceEffects;
use crate::facts::legs::Boundary;
use crate::facts::{BodyFacts, DropRoute, Fact, Occurrence, SegmentPoint};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{Body, Local, Location, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
  Releases(ReleaseClass),
  Repoint,
  Overwrite,
  Stored,
  Pattern,
  Iterator,
  Exit,
  Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseClass {
  OuterReference,
  Repoint,
  ProjectedDrop,
}

#[derive(Default)]
pub(crate) struct Owners {
  loans: BTreeMap<usize, Owner>,
  pub(super) projected_drops: BTreeMap<(usize, Occurrence), DroppedFieldLoan>,
}

impl Owners {
  pub(crate) fn new<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>,
    facts: Option<&BodyFacts>, effects: &ReferenceEffects<'_, 'tcx>,
  ) -> Self {
    let Some(facts) = facts else { return Self::default() };
    let rows = facts.rows.iter().flat_map(|row| &row.facts);
    let exits: BTreeSet<_> = rows.clone().filter_map(|ev| match ev.fact {
      Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }
        if ev.drop_route == DropRoute::ExitOnly || ev.occurrence.exit.is_some() => Some(loan),
      _ => None,
    }).collect();
    let iterators: BTreeSet<_> = facts.iterators.iter().flat_map(|iter| iter.loans.iter().copied()).collect();
    let stored: BTreeSet<_> = facts.call_relationships.calls.iter().filter_map(|call| call.holders.as_ref())
      .flat_map(|holders| &holders.stores).flat_map(|store| store.loans.iter().copied()).collect();
    let patterns: BTreeSet<_> = facts.binding_loans.values().flat_map(|inits| inits.iter()).filter(|(at, _)| {
      let Some(StatementKind::Assign(assign)) = body[at.block].statements.get(at.statement_index).map(|st| &st.kind)
        else { return false };
      let source = match assign.1 {
        Rvalue::Use(Operand::Copy(place) | Operand::Move(place)) | Rvalue::Ref(_, _, place) => place,
        _ => return false,
      };
      source.projection.iter().any(|projection|
        matches!(projection, ProjectionElem::Downcast(..) | ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. }))
    }).flat_map(|(_, ids)| ids.iter().copied()).collect();
    let overwrites: BTreeSet<_> = facts.reassign_drop_loans.values().flatten().copied().collect();
    let drawn_edges: BTreeSet<_> = facts.legs.samples.iter().filter(|sample| {
      match sample.boundary {
        Boundary::ArmEntry(arm) | Boundary::ArmExit(arm) => !tcx.hir_span(arm.branch).from_expansion(),
        _ => false,
      }
    }).map(|sample| sample.output).collect();
    // A successor-specific end may not stand in for an unconditional
    // one. Keep the existing owner if a switch has no drawn leg for it.
    let has_switch_boundaries = |loan| effects.ends(loan).all(|end| {
      let at = end.fact.occurrence.at;
      if at != body.terminator_loc(at.block) || !matches!(body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. }) {
        return true;
      }
      facts.entered(at, end.fact.occurrence.successor)
        .is_some_and(|arm| !tcx.hir_span(arm.branch).from_expansion())
        || end.fact.occurrence.successor.is_some_and(|to| drawn_edges.contains(&SegmentPoint::Edge { from: at, to }))
    });
    let mut owners = Self::default();
    let mut storage = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
      for (statement_index, stmt) in data.statements.iter().enumerate() {
        if let StatementKind::StorageLive(local) = stmt.kind {
          storage.entry(local).or_insert_with(Vec::new).push(Location { block, statement_index });
        }
      }
    }
    for loan in &facts.loans {
      let id = loan.loan;
      let owner = if exits.contains(&id) {
        Owner::Exit
      } else if iterators.contains(&id) {
        Owner::Iterator
      } else if stored.contains(&id) {
        Owner::Stored
      } else if overwrites.contains(&id) {
        if let Some(drops) = projected_drops(facts, effects, id) {
          owners.projected_drops.extend(drops);
          Owner::Releases(ReleaseClass::ProjectedDrop)
        } else {
          Owner::Overwrite
        }
      } else if loan.source == "borrow" && patterns.contains(&id) {
        Owner::Pattern
      } else {
        Owner::Legacy
      };
      let prior = owners.loans.insert(id, owner);
      debug_assert!(prior.is_none());
    }
    // A replacement can have more than one reaching loan. Keep its
    // old-value event together unless all of those loans can migrate.
    let mut repoints = Vec::new();
    for store in effects.stores.values() {
      let Some(local) = store.destination.as_local() else { continue };
      if !facts.bindings.locals.contains_key(&local) || !body.local_decls[local].ty.is_ref() { continue; }
      let replaced: BTreeSet<_> = store.incoming.into_iter().flatten().copied()
        .filter(|id| !store.installed.contains(id)).collect();
      if !replaced.is_empty() { repoints.push(replaced); }
    }
    let mut legacy_repoints: BTreeSet<_> = repoints.iter().flatten().copied().filter(|&id|
      owners.get(id) != Owner::Legacy || !effects.ends(id).any(|end| end.release) || !has_switch_boundaries(id)
    ).collect();
    loop {
      let before = legacy_repoints.len();
      for group in &repoints {
        if !group.is_disjoint(&legacy_repoints) { legacy_repoints.extend(group); }
      }
      if before == legacy_repoints.len() { break; }
    }
    for id in repoints.into_iter().flatten() {
      if owners.get(id) == Owner::Legacy {
        owners.loans.insert(id, if legacy_repoints.contains(&id) {
          Owner::Repoint
        } else {
          Owner::Releases(ReleaseClass::Repoint)
        });
      }
    }
    for loan in &facts.loans {
      let id = loan.loan;
      if owners.get(id) != Owner::Legacy || !has_switch_boundaries(id) { continue; }
      let Some((_, borrow)) = bwf.borrow_set.location_map().get_index(id) else { continue };
      let Some(lender) = borrow.borrowed_place().as_local() else { continue };
      if !facts.bindings.locals.contains_key(&lender) { continue; }
      if effects.ends(id).any(|end| {
        let ev = end.fact;
        let mut arms = crate::facts::location_arms(tcx, body, facts, ev.display_location);
        arms.extend(facts.entered(ev.occurrence.at, ev.occurrence.successor));
        ev.end_places.iter().chain(ev.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| &proof.slot))
          .filter(|place| place.projection.is_empty()).any(|place| {
            let holder = Local::from_usize(place.local);
            if !loan.direct_locals.contains(&holder) || !body.local_decls[holder].ty.is_ref() { return false; }
            arms.iter().filter(|arm| !tcx.hir_span(arm.branch).from_expansion()).any(|arm| {
              facts.tests_of(arm.branch).into_iter().any(|test| {
                body.args_iter().any(|arg| arg == holder)
                  || storage.get(&holder).is_some_and(|sites| sites.iter().any(|&live| super::dominates(body, live, test)))
              })
            })
          })
      }) {
        owners.loans.insert(id, Owner::Releases(ReleaseClass::OuterReference));
      }
    }
    owners
  }

  pub(crate) fn get(&self, loan: usize) -> Owner {
    self.loans.get(&loan).copied().unwrap_or(Owner::Legacy)
  }

  pub(crate) fn releases(&self, loan: usize) -> bool {
    matches!(self.get(loan), Owner::Releases(_))
  }

  pub(super) fn iter(&self) -> impl Iterator<Item = (usize, Owner)> + '_ {
    self.loans.iter().map(|(&loan, &owner)| (loan, owner))
  }
}

fn projected_drops(
  facts: &BodyFacts, effects: &ReferenceEffects<'_, '_>, loan: usize,
) -> Option<BTreeMap<(usize, Occurrence), DroppedFieldLoan>> {
  let mut drops = facts.rows.iter().flat_map(|row| &row.facts).filter_map(|ev| {
    let Fact::Drop { ref path, at_reassign: true, how, .. } = ev.fact else { return None };
    facts.reassign_drop_loans.get(&ev.location)?.contains(&loan)
      .then_some((ev, path, how == "drops_if_init"))
  });
  let (drop, parent, conditional) = drops.next().filter(|(first, ..)|
    drops.all(|(other, ..)| first.occurrence == other.occurrence))?;
  let mut fields = effects.ends(loan).filter(|end| end.release && end.fact.location == drop.location)
    .flat_map(|end| &end.fact.end_places).filter(|place|
      !place.projection.is_empty() && drop.place_local == Some(Local::from_usize(place.local))
        && facts.projected_columns.get(&(Local::from_usize(place.local), place.name.clone()))
          .is_some_and(|places| places.iter().any(|slot| slot.projection == place.projection)));
  let field = fields.next().filter(|first| fields.all(|field| field == *first))?;
  let mut result = BTreeMap::new();
  for end in effects.ends(loan).filter(|end| end.release) {
    let replacement = if end.fact.location == drop.location && end.fact.end_places.contains(field) {
      Some(conditional)
    } else if facts.explicit_drop_ends.get(&(end.fact.location, loan)).is_some_and(|fields| fields.contains(field)) {
      None
    } else {
      return None;
    };
    result.insert(end.key(), DroppedFieldLoan { field: field.name.clone(), holder: parent.clone(), replacement });
  }
  result.values().any(|drop| drop.replacement.is_none()).then_some(result)
}
