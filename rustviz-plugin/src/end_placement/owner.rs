//! Assign the complete release history of a loan to a drawing producer.
use crate::event_order::DroppedFieldLoan;
use crate::facts::repoints::ReferenceEffects;
use crate::facts::legs::Boundary;
use crate::facts::{BodyFacts, DropRoute, EndPlace, Ev, Fact, LoanInfo, Occurrence, SegmentPoint};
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
  OuterReference { lender: OuterLender, holder: OuterHolder },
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
  NoDisplayedHolder,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OuterHolder {
  Direct,
  StoredOrTransferred,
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
  if loan.box_payload || lender.iter_projections().any(|(base, step)| matches!(step, ProjectionElem::Field(..))
    || step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_ref())
  {
    return Ok(OuterLender::Projected);
  }
  Err(OuterRejection::UnsupportedLenderProjection)
}

/// If a normal call return ends a loan passed as a stored operand, the
/// receiver is the displayed carrier: `if flag { v.push(s.as_str()); }`.
/// The implicit argument temporary has no column of its own.
pub(super) fn stored_operand_holder<'a>(
  body: &Body<'_>, facts: &'a BodyFacts, loan: usize, end: &Ev,
) -> Option<&'a EndPlace> {
  let at = end.occurrence.at;
  if !end.end_places.is_empty() || at != body.terminator_loc(at.block)
    || !matches!(body[at.block].terminator().kind, TerminatorKind::Call { target: Some(to), .. }
      if end.occurrence.successor == Some(to.start_location()))
  {
    return None;
  }
  let receiver = facts.call_relationships.call(at)?.holders.as_ref()?.receiver.as_ref()?;
  receiver.loans.iter().any(|operand| operand.loan == loan && operand.signature_tied
    && receiver.stored_arguments.contains(&operand.argument)).then_some(&receiver.place)
}

/// A stored reference ends at the displayed field or aggregate that carries
/// it. A transfer can establish that it is an outer borrow even if its final
/// holder is initialized in the arm.
///
/// `let a = Holder { r: &s }; if flag { let b = a; read(b.r); }`
/// The skipped edge ends the borrow through `a.r`; the call return on the
/// taken edge ends it through `b.r`.
fn stored_outer_holder(
  body: &Body<'_>, facts: &BodyFacts, end: &Ev, place: &EndPlace, receiver: Option<&EndPlace>,
) -> bool {
  let root = Local::from_usize(place.local);
  let reaches = |slot: &EndPlace| end.holder_proofs.iter()
    .any(|proof| proof.slot == *slot && proof.definition.is_some()) || end.exact_end_places.contains(slot);
  if place.projection.is_empty() {
    if !facts.bindings.locals.contains_key(&root) { return false; }
    if receiver == Some(place) || reaches(place) { return true; }
    // A whole struct can represent an undisplayed field. Require the
    // reaching reference to be in that root, rather than attributing a
    // loan from a lifetime shared by several aggregate values.
    return body.local_decls[root].ty.ty_adt_def().is_some_and(|adt| adt.is_struct())
      && end.holder_proofs.iter().any(|proof| proof.slot.local == place.local
        && !proof.slot.projection.is_empty() && proof.definition.is_some());
  }
  facts.projected_columns.get(&(root, place.name.clone()))
    .is_some_and(|columns| columns.iter().any(|slot| slot.projection == place.projection))
    && (reaches(place) || receiver == Some(place))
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
    let census = std::env::var_os("RV3_RELEASE_CENSUS").is_some();
    for loan in &facts.loans {
      let id = loan.loan;
      if owners.get(id) != Owner::Legacy { continue; }
      let eligibility = (|| {
        if !has_switch_boundaries(id) { return Err(OuterRejection::MissingSwitchBoundary); }
        let lender = outer_lender(tcx, body, bwf, facts, loan)?;
        let mut displayed_holder = false;
        let outer_holder = effects.ends(id).filter_map(|end| {
          let ev = end.fact;
          let receiver = end.release.then(|| stored_operand_holder(body, facts, id, ev)).flatten();
          let mut arms = crate::facts::location_arms(tcx, body, facts, ev.display_location);
          arms.extend(facts.entered(ev.occurrence.at, ev.occurrence.successor));
          ev.end_places.iter().chain(ev.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| &proof.slot))
            .chain(receiver)
            .filter_map(|place| {
              let holder = Local::from_usize(place.local);
              let direct_ref = place.projection.is_empty() && body.local_decls[holder].ty.is_ref()
                && loan.direct_locals.contains(&holder);
              if !direct_ref && (!end.release || !stored_outer_holder(body, facts, ev, place, receiver)) {
                return None;
              }
              displayed_holder = true;
              let live_before = |local, test| body.args_iter().any(|arg| arg == local)
                || storage.get(&local).is_some_and(|sites| sites.iter().any(|&live| super::dominates(body, live, test)));
              arms.iter().filter(|arm| !tcx.hir_span(arm.branch).from_expansion())
                .flat_map(|arm| facts.tests_of(arm.branch)).filter_map(|test| {
                  if live_before(holder, test) {
                    return Some(if direct_ref { OuterHolder::Direct } else { OuterHolder::StoredOrTransferred });
                  }
                  if !end.release { return None; }
                  let transferred = ev.transfer_paths.iter().any(|path| {
                    let Some((last, prior)) = path.split_last() else { return false };
                    last.place == *place && prior.iter().any(|step| {
                      let root = Local::from_usize(step.place.local);
                      step.assigned_at.map_or_else(|| body.args_iter().any(|arg| arg == root),
                        |(block, statement_index)| super::dominates(body,
                          Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index }, test))
                    })
                  });
                  transferred.then_some(OuterHolder::StoredOrTransferred)
                }).min()
            }).min()
        }).min();
        if let Some(holder) = outer_holder { Ok(ReleaseClass::OuterReference { lender, holder }) }
        else if displayed_holder { Err(OuterRejection::HolderNotLiveBeforeTest) }
        else { Err(OuterRejection::NoDisplayedHolder) }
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
    matches!(self.get(loan), Owner::Releases(ReleaseClass::OuterReference { lender: OuterLender::Caller | OuterLender::Projected, .. }))
  }

  pub(super) fn requires_drawn_leg(&self, loan: usize) -> bool {
    self.widened_outer(loan) || self.has_stored_outer_holder(loan)
  }

  pub(super) fn has_stored_outer_holder(&self, loan: usize) -> bool {
    matches!(self.get(loan),
      Owner::Releases(ReleaseClass::OuterReference { holder: OuterHolder::StoredOrTransferred, .. }))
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
