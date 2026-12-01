//! Assign the complete release history of a loan to a drawing producer.
use crate::event_order::DroppedFieldLoan;
use crate::facts::repoints::ReferenceEffects;
use crate::facts::legs::Boundary;
use crate::facts::{BodyFacts, DropRoute, EndPlace, EndProjection, Fact, LoanInfo, Occurrence, SegmentPoint};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{Body, Local, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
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
  OuterReference(OuterLender),
  /// An outer value carries a reference into the fork. The reaching store
  /// identifies its slot, including a field transferred with a whole struct.
  /// In `let h = H { r: &s }; if flag { let n = h; read(n.r); }`,
  /// the skipped edge stops `h.r` and the call return stops `n.r`.
  CarriedReference(OuterLender),
  /// An immutable reference receives a call result before the fork.
  /// The callee returns its input and the normal return carries the issued
  /// loan in this exact slot, as in `let r = first(&s); if flag { read(r) }`.
  ReturnedReference(OuterLender),
  Repoint,
  ProjectedDrop,
}

#[derive(Default)]
pub(crate) struct Owners {
  loans: BTreeMap<usize, Owner>,
  outer_rejections: BTreeMap<usize, OuterRejection>,
  pub(super) projected_drops: BTreeMap<(usize, Occurrence), DroppedFieldLoan>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum OuterRejection {
  MissingSwitchBoundary,
  MissingReleaseLeg,
  ReplacedLenderGeneration,
  LegacyProjectedHolder,
  NoIssuedLenderPlace,
  UnsupportedLenderProjection,
  LenderWithoutColumn,
  NoOuterHolderProof,
  UnusedFieldCopy,
  HolderNotLiveBeforeTest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OuterLender {
  Local,
  /// A parameter's initial loan ends on the holder's leg. Its caller is outside the drawing.
  Caller,
  /// A field borrow or reborrow ends on the column for its borrowed MIR place.
  Projected,
}

pub(super) fn borrowed_place<'tcx>(
  tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, loan: &LoanInfo,
) -> Option<Place<'tcx>> {
  let local = loan.lender_local?;
  if let Some((_, borrow)) = bwf.borrow_set.location_map().get_index(loan.loan) {
    let place = borrow.borrowed_place();
    if place.local == local { return Some(place); }
  }
  let at = loan.issue?;
  let StatementKind::Assign(assign) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
  let Rvalue::Ref(_, _, place) = assign.1 else { return None };
  let place = crate::facts::resolve_temp_deref(tcx, body, place);
  (place.local == local).then_some(place)
}

fn outer_lender<'tcx>(
  tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, loan: &LoanInfo,
) -> Result<OuterLender, OuterRejection> {
  if loan.source == "caller" { return Ok(OuterLender::Caller); }
  let lender = borrowed_place(tcx, body, bwf, loan).ok_or(OuterRejection::NoIssuedLenderPlace)?;
  if !facts.bindings.locals.contains_key(&lender.local) { return Err(OuterRejection::LenderWithoutColumn); }
  if lender.projection.is_empty() && bwf.borrow_set.location_map().get_index(loan.loan).is_some() {
    return Ok(OuterLender::Local);
  }
  if lender.iter_projections().any(|(base, step)| matches!(step, ProjectionElem::Field(..))
    || step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_ref())
  {
    return Ok(OuterLender::Projected);
  }
  Err(OuterRejection::UnsupportedLenderProjection)
}

/// The return has one known input source; the borrowck result slot alone
/// would also include restrictions from an opaque signature.
fn returned_input(
  body: &Body<'_>, effects: &ReferenceEffects<'_, '_>, loan: usize, call: &crate::facts::call_relationships::CallRelationship,
) -> Option<Location> {
  use crate::facts::call_relationships::ReturnSource;
  let result = call.holders.as_ref()?.result.as_ref()?;
  let place = &result.destination;
  let decl = &body.local_decls[Local::from_usize(place.local)];
  if !place.projection.is_empty() || !decl.ty.is_ref() || decl.mutability.is_mut()
    || !result.argument_loans.contains(&loan) || call.return_lender.is_none() { return None; }
  let sources = call.return_sources.as_ref()?;
  if sources.len() != 1 || !matches!(sources.first(), Some(ReturnSource::Input { .. })) { return None; }
  let carried = result.slots.iter().any(|slot| slot.place.same_slot(place) && slot.loans.len() == 1 && slot.loans.contains(&loan));
  // An operand that outlives its scrutinee needs its own holder proof.
  (carried && effects.ends(loan).filter(|end| end.release).all(|end|
    matches!(end.fact.end_places.as_slice(), [ending] if ending.same_slot(place)))).then_some(result.arrival)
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
    let mut field_definitions = BTreeMap::<_, Vec<Location>>::new();
    for store in facts.loans.iter().flat_map(|loan| &loan.holder_stores).filter(|store| store.complete) {
      let place = &store.place;
      if !place.projection.is_empty() && place.projection.iter().all(|step| matches!(step, EndProjection::Field(_))) {
        field_definitions.entry((place.local, place.projection.as_slice())).or_default().push(store.occurrence.at);
      }
    }
    let census = std::env::var_os("RV3_RELEASE_CENSUS").is_some();
    for loan in &facts.loans {
      let id = loan.loan;
      if owners.get(id) != Owner::Legacy { continue; }
      let eligibility = (|| {
        if !has_switch_boundaries(id) { return Err(OuterRejection::MissingSwitchBoundary); }
        let lender = outer_lender(tcx, body, bwf, facts, loan)?;
        let mut direct_holder = false;
        let mut carried = false;
        let returned_inputs: Vec<_> = facts.call_relationships.calls.iter()
          .filter_map(|call| returned_input(body, effects, id, call)).collect();
        let mut returned = false;
        for end in effects.ends(id) {
          let ev = end.fact;
          let mut arms = crate::facts::location_arms(tcx, body, facts, ev.display_location);
          arms.extend(facts.entered(ev.occurrence.at, ev.occurrence.successor));
          let direct: Vec<_> = ev.end_places.iter()
            .chain(ev.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| &proof.slot))
            .filter(|place| place.projection.is_empty()).map(|place| Local::from_usize(place.local))
            .filter(|local| loan.direct_locals.contains(local) && body.local_decls[*local].ty.is_ref()).collect();
          direct_holder |= !direct.is_empty();
          for test in arms.iter().filter(|arm| !tcx.hir_span(arm.branch).from_expansion()).flat_map(|arm| facts.tests_of(arm.branch)) {
            let outer = |local| body.args_iter().any(|arg| arg == local)
              || storage.get(&local).is_some_and(|sites| sites.iter().any(|&live| super::dominates(body, live, test)));
            if direct.iter().any(|&local| outer(local)) { return Ok(ReleaseClass::OuterReference(lender)); }
            if !end.release { continue; }
            // Storage can exist before a fork even when the arm initializes
            // its value. Require the reaching field definition before the test.
            let field = |place: &EndPlace, definition: Location| {
              !place.projection.is_empty()
                && place.projection.iter().all(|p| matches!(p, EndProjection::Field(_)))
                && facts.bindings.locals.contains_key(&Local::from_usize(place.local))
                && super::dominates(body, definition, test)
            };
            returned |= returned_inputs.iter().any(|&arrival| super::dominates(body, arrival, test));
            // The value carried into the test may be replaced inside the
            // arm. Its next generation belongs to the same outer field
            // only if the end reads the actual replacement.
            carried |= ev.holder_proofs.iter().any(|p| p.definition.is_some_and(|d| {
              if field(&p.slot, d.at) { return true; }
              let installed = loan.holder_stores.iter().any(|s| s.complete && s.place.same_slot(&p.slot) && s.occurrence == d);
              installed && field_definitions.get(&(p.slot.local, p.slot.projection.as_slice()))
                .is_some_and(|sites| sites.iter().any(|&prior| field(&p.slot, prior)))
            }))
              || ev.transfer_paths.iter().flatten().any(|step| step.assigned_at.is_some_and(|(block, statement_index)|
                field(&step.place, Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index })))
              || super::releases::stored_receiver(body, facts, end).is_some_and(|place| outer(Local::from_usize(place.local)));
          }
        }
        if carried { Ok(ReleaseClass::CarriedReference(lender)) }
        else if returned { Ok(ReleaseClass::ReturnedReference(lender)) }
        else if direct_holder { Err(OuterRejection::HolderNotLiveBeforeTest) }
        else { Err(OuterRejection::NoOuterHolderProof) }
      })();
      match eligibility {
        Ok(class) => { owners.loans.insert(id, Owner::Releases(class)); }
        Err(reason) if census => { owners.outer_rejections.insert(id, reason); }
        Err(_) => {}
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

  pub(super) fn widened_outer(&self, loan: usize) -> bool {
    matches!(self.get(loan), Owner::Releases(ReleaseClass::OuterReference(OuterLender::Caller | OuterLender::Projected) | ReleaseClass::CarriedReference(_) | ReleaseClass::ReturnedReference(_)))
  }

  pub(crate) fn outer_rejection(&self, loan: usize) -> String {
    self.outer_rejections.get(&loan).map_or_else(|| "NoOuterReferenceDecision".to_owned(), |reason| format!("{reason:?}"))
  }

  pub(super) fn defer_outer(&mut self, loan: usize, reason: OuterRejection) {
    self.loans.insert(loan, Owner::Legacy);
    if std::env::var_os("RV3_RELEASE_CENSUS").is_some() {
      self.outer_rejections.insert(loan, reason);
    }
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
