//! Assign the complete release history of a loan to a drawing producer.
use crate::event_order::DroppedFieldLoan;
use crate::facts::repoints::ReferenceEffects;
use crate::facts::legs::Boundary;
use crate::facts::{BodyFacts, DropRoute, Fact, LoanInfo, Occurrence, SegmentPoint};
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
  NoHolderColumn,
  HolderNotLiveBeforeTest,
}

/// The holder side of an outer-reference release: a drawn column holds the
/// loan at an end exactly when its place holds the loan just before the
/// edge (the facts' `held_by_place`, which names the borrowck end places).
/// The place is such an end place, a slot whose reaching value carries the
/// loan to this end, or the receiver a call stored the reference into
/// (`stored_receiver`). The column can be a reference local however it got
/// the reference (`let r = &x;`, `let x = v.first();`, a copy), a field
/// column (`h.r`), or a value carrying the borrow (a closure capturing `&b`,
/// `Vec<&str>`, `Option<&T>`, an array of references).
///
/// ```ignore
/// let h = Holder { r: &s };
/// if c { read(h.r); } else { s.push('!'); }
/// ```
/// Borrowck ends `s`'s loan on the else edge (no later use of `h.r`) and
/// after `read` on the then leg. The holder is the column `h.r`.
///
/// Returns the holder's root local, whose storage must be live before the
/// test for the release to be drawn on the conditional's legs.
pub(super) fn outer_holder(facts: &BodyFacts, place: &crate::facts::EndPlace) -> Option<Local> {
  let holder = Local::from_usize(place.local);
  if !place.projection.is_empty() {
    let slot = crate::facts::TransientPlace { local: holder, projection: place.projection.clone() };
    return facts.projected_columns.get(&(holder, place.name.clone()))
      .is_some_and(|places| places.contains(&slot)).then_some(holder);
  }
  facts.bindings.locals.get(&holder)?;
  Some(holder)
}

/// The occurrence leaves a let-chain (`if let Some(x) = o && c { .. }`) on
/// a failure edge or lies on its failure side, or it is an edge of a
/// guarded match, where a failed guard resumes pattern selection.
fn let_chain_failure(tcx: TyCtxt<'_>, facts: &BodyFacts, occurrence: Occurrence, arms: &[crate::facts::SourceArm]) -> bool {
  fn chain(e: &rustc_hir::Expr<'_>) -> bool {
    match e.kind {
      rustc_hir::ExprKind::DropTemps(inner) => chain(inner),
      rustc_hir::ExprKind::Let(..) => true,
      rustc_hir::ExprKind::Binary(op, l, r) if op.node == rustc_hir::BinOpKind::And => chain(l) || chain(r),
      _ => false,
    }
  }
  let let_chain = |branch| matches!(tcx.hir_node(branch),
    rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::If(cond, ..), .. })
      if matches!(cond.kind, rustc_hir::ExprKind::DropTemps(inner) if matches!(inner.kind, rustc_hir::ExprKind::Binary(..)) && chain(inner))
        || matches!(cond.kind, rustc_hir::ExprKind::Binary(..)) && chain(cond));
  // Inside the failure side, reached after the chain may have run part way,
  // or in an arm after a guard that may have run and failed.
  let after_guard = |arm: &crate::facts::SourceArm| matches!(tcx.hir_node(arm.branch),
    rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), .. })
      if arms.iter().position(|a| a.guard.is_some()).is_some_and(|first| arm.index > first));
  if arms.iter().any(|arm| arm.index != 0 && let_chain(arm.branch) || after_guard(arm)) { return true; }
  let Some(to) = occurrence.successor else { return false };
  facts.switches.iter().any(|switch| switch.edge.switch == occurrence.at && switch.edge.successor == to.block
    && switch.branch.is_some_and(|branch| match tcx.hir_node(branch) {
      rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::If(..), .. }) => switch.arm != Some(0) && let_chain(branch),
      // A failed guard resumes pattern selection; the route from the guard
      // into a later arm is not drawn yet.
      rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), .. }) =>
        arms.iter().any(|arm| arm.guard.is_some()),
      _ => false,
    }))
}

/// A call that stores a reference into its mutable receiver
/// (`v.push(x.as_str())`) hands the loan to the receiver. When the loan
/// ends on that call's normal return, the receiver is the holder that
/// stops carrying it, even though no reference-typed place names it.
pub(super) fn stored_receiver<'f>(body: &Body<'_>, facts: &'f BodyFacts, loan: usize, occurrence: Occurrence)
  -> Option<&'f crate::facts::EndPlace>
{
  let at = occurrence.at;
  if at != body.terminator_loc(at.block) { return None; }
  let TerminatorKind::Call { target: Some(to), .. } = body[at.block].terminator().kind else { return None };
  if occurrence.successor != Some(to.start_location()) { return None; }
  let receiver = facts.call_relationships.call(at)?.holders.as_ref()?.receiver.as_ref()?;
  receiver.loans.iter().any(|operand| operand.loan == loan && operand.signature_tied
    && receiver.stored_arguments.contains(&operand.argument)).then_some(&receiver.place)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OuterLender {
  Local,
  /// A parameter's initial loan ends on the holder's leg. Its caller is outside the drawing.
  Caller,
  /// A field borrow, a reborrow, or a borrow of a Box's contents (`&*b`)
  /// ends on the column for its borrowed MIR place (`b` for `*b`).
  Projected,
  /// A temporary that its `let` extends (`let r = &String::from("x");`)
  /// lends from its own `(temporary)` column.
  Temporary,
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
  if !facts.bindings.locals.contains_key(&lender.local) {
    // A temporary extended by its `let` is drawn as a `(temporary)` column.
    return facts.temporary(lender.local).and_then(|temp| temp.extension.as_ref()?.borrow)
      .map(|_| OuterLender::Temporary).ok_or(OuterRejection::LenderWithoutColumn);
  }
  if lender.projection.is_empty() && bwf.borrow_set.location_map().get_index(loan.loan).is_some() {
    return Ok(OuterLender::Local);
  }
  if lender.iter_projections().any(|(base, step)| matches!(step, ProjectionElem::Field(..))
    || step == ProjectionElem::Deref && (base.ty(body, tcx).ty.is_ref() || base.ty(body, tcx).ty.is_box()))
  {
    return Ok(OuterLender::Projected);
  }
  Err(OuterRejection::UnsupportedLenderProjection)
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
        let mut direct_holder = false;
        let outer_holder = effects.ends(id).any(|end| {
          let ev = end.fact;
          let mut arms = crate::facts::location_arms(tcx, body, facts, ev.display_location);
          arms.extend(facts.entered(ev.occurrence.at, ev.occurrence.successor));
          ev.end_places.iter().chain(ev.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| &proof.slot))
            .chain(stored_receiver(body, facts, id, ev.occurrence))
            // A parameter whose reborrow keeps its caller loan restricted
            // (`slot = next` reborrows `*next`) is still its holder.
            .chain(ev.caller_slot.iter())
            .any(|place| {
              let Some(holder) = outer_holder(facts, place) else { return false };
              direct_holder = true;
              // A desugared match (`?`, `for`, `.await`) has no drawn legs.
              arms.iter().filter(|arm| {
                let span = tcx.hir_span(arm.branch);
                !span.from_expansion() && span.desugaring_kind().is_none() && !matches!(tcx.hir_node(arm.branch),
                  rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, _, source), .. })
                    if *source != rustc_hir::MatchSource::Normal)
              }).any(|arm| {
                // A parameter is live before every test, including an
                // irrefutable `if let _ = ..` that has none.
                body.args_iter().any(|arg| arg == holder) || facts.tests_of(arm.branch).into_iter().any(|test|
                  storage.get(&holder).is_some_and(|sites| sites.iter().any(|&live| super::dominates(body, live, test))))
              })
            })
        });
        // A reference filled by a call (`let x = v.first();`) whose release
        // falls on a let-chain's failure edge needs a leg on the failure
        // side that the layout does not draw yet.
        let from_call = |end: &crate::facts::repoints::Boundary<'_>| end.fact.end_places.iter().any(|place|
          place.projection.is_empty() && body.local_decls[Local::from_usize(place.local)].ty.is_ref()
            && !loan.direct_locals.contains(&Local::from_usize(place.local)));
        if outer_holder && effects.ends(id).any(|end| end.release && from_call(&end) && {
          let mut arms = crate::facts::location_arms(tcx, body, facts, end.fact.display_location);
          arms.extend(facts.entered(end.fact.occurrence.at, end.fact.occurrence.successor));
          let_chain_failure(tcx, facts, end.fact.occurrence, &arms)
        })
        {
          return Err(OuterRejection::MissingReleaseLeg);
        }
        if outer_holder { Ok(lender) }
        else if direct_holder { Err(OuterRejection::HolderNotLiveBeforeTest) }
        else { Err(OuterRejection::NoHolderColumn) }
      })();
      match eligibility {
        Ok(lender) => { owners.loans.insert(id, Owner::Releases(ReleaseClass::OuterReference(lender))); }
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
    matches!(self.get(loan), Owner::Releases(ReleaseClass::OuterReference(OuterLender::Caller | OuterLender::Projected)))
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
