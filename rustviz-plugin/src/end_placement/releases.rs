//! Compile normal-fork release facts into drawing marks.
use super::{branch_at, endpoints, events_at, insert, reference_slot, templates_in, Boundary, Events, Path, ReleaseClass, Site};
use super::owner::{OuterLender, OuterRejection};
use crate::expr_visitor::ExprVisitor;
use crate::facts::{BodyFacts, DropRoute, EndPlace, Fact, LoanInfo, Occurrence, SegmentPoint, SwitchEdge, PlaceId};
use crate::svg_generator::data::{ExternalEvent, ResourceAccessPoint, ResourceTy};
use crate::svg_generator::hover_messages::{conditional_loan_end, loan_kind_word, styled_name_html};
use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReleaseRule {
  /// The switch's selected successor owns its entry release.
  /// `if b { read(r); } else { x.clear(); }`
  /// A folded `if true { r = &y; }` has one executable successor.
  /// Its entry sample is on the enclosing drawn leg.
  ArmEntry,
  /// An effect within an arm keeps the row of the MIR occurrence.
  /// `if b { read(r); r = &y; read(r); }`
  /// A call immediately followed by cleanup of its holder stays on the
  /// call row, where the release precedes the holder's scope stop.
  InArm,
  /// An arm-issued loan is placed only on its compiler-proven ending edges.
  /// `if b { let r = &mut x; write(r); }`
  ArmLoan,
  /// A transferred loan ends through its proven reaching holder.
  /// `if b { let q = r; drop(q); }` with `r: &mut String`.
  /// In `let q = r.as_str(); r = &y; read(q);` the final argument is
  /// traced to `q` even though the original loan was issued into `r`.
  Handoff,
  /// Reaching definitions share one mark on the holder's slot and edge.
  /// `let r = if b { &x } else { &y }; if c { read(r); }`
  /// A common call return can end both restrictions. Each arrow from
  /// `r` explains which borrow ends if that definition supplied the value.
  Alternatives,
  /// A borrow of a referent releases the affected reference column.
  /// `let q = &mut *m; if b { write(q); } use_ref(m);`
  Reborrow,
  /// A holder stops while other holders keep the same loan active.
  /// `let r = &x; let copy = r; read(r); read(copy);`
  /// For `r = r`, copying via a MIR temporary and writing the same
  /// value back does not stop the holder.
  HoldEnd,
}

pub(crate) struct ReleasePlan<'a> {
  pub(crate) fieldless: BTreeSet<(usize, SwitchEdge)>,
  releases: Vec<Release<'a>>,
}

struct Release<'a> {
  end: Boundary<'a>,
  site: Site,
  rule: ReleaseRule,
  holders: BTreeMap<PlaceId, (HolderEvidence, ResourceAccessPoint)>,
  lender: Option<ResourceTy>,
}

fn occurrence_point(occurrence: Occurrence) -> SegmentPoint {
  occurrence.successor.map_or(SegmentPoint::After(occurrence.at),
    |to| SegmentPoint::Edge { from: occurrence.at, to })
}

fn normal_call_return(body: &rustc_middle::mir::Body<'_>, occurrence: Occurrence) -> bool {
  occurrence.at == body.terminator_loc(occurrence.at.block)
    && matches!(body[occurrence.at.block].terminator().kind, TerminatorKind::Call { target: Some(to), .. }
      if occurrence.successor == Some(to.start_location()))
}

fn drawn_leg(events: &Events, arms: &[crate::facts::SourceArm]) -> Option<Path> {
  let Some((arm, rest)) = arms.split_first() else { return Some(Vec::new()) };
  for (_, event) in events {
    let ExternalEvent::Branch { id, branches, .. } = event else { continue };
    if !branches.iter().any(|branch| branch.source.is_some_and(|source| source.branch == arm.branch)) { continue; }
    let (index, branch) = branches.iter().enumerate().find(|(_, branch)| branch.source == Some(*arm))
      .or_else(|| branches.get(arm.index).filter(|branch| branch.source.is_none()).map(|branch| (arm.index, branch)))?;
    let mut path = vec![(*id, index)];
    path.extend(drawn_leg(&branch.e_data, rest)?);
    return Some(path);
  }
  None
}

/// The fact layer absorbs a holder end into a give-back on its row
/// (`inline_holder_ends`): `println!("{}", h.r)` copies `h.r` into the
/// formatting argument and the loan ends on the call's return. The give-back
/// draws it. Among several give-backs on the row, the one the holder's value
/// reaches is chosen; a single one on the row needs no further proof.
fn folded_into_call(body: &rustc_middle::mir::Body<'_>, facts: &BodyFacts, end: Boundary<'_>, releases: &[Boundary<'_>]) -> bool {
  if end.release || !facts.inline_holder_ends.iter().any(|(_, fact)| std::ptr::eq(fact, end.fact))
    || end.fact.end_places.is_empty()
  {
    return false;
  }
  let mut returns = releases.iter().filter(|release| release.release
    && end.row == release.row && normal_call_return(body, release.fact.occurrence)
    && end.fact.end_places.iter().all(|slot| release.fact.end_places.contains(slot)));
  let unique = returns.clone().count() == 1;
  returns.any(|release| unique || end.fact.end_places.iter().all(|slot|
    end.fact.occurrence.successor == Some(release.fact.occurrence.at)
      || release.fact.holder_proofs.iter().any(|proof|
        proof.slot == *slot && proof.input == end.fact.occurrence.at
          && !proof.retains && end.fact.holder_proofs.contains(proof))))
}

type HolderKey = (PlaceId, Occurrence);
type HolderMarks = BTreeMap<HolderKey, (usize, ResourceAccessPoint, ReleaseRule)>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum HolderEvidence {
  Caller,
  /// The receiver a call stored the reference into (`v.push(r)`).
  StoredReceiver,
  Reaching,
  Ending,
  Wording,
  Operand,
  Installed,
  ReborrowParent,
}

impl<'a> ExprVisitor<'a, '_> {
  /// A destructor can release an old field's loan on either an explicit
  /// drop or the replacement drop. The old slot is gone at both edges.
  pub(crate) fn projected_drop_uses_releases(
    &self, drop: rustc_middle::mir::Location, holder: &ResourceTy, lender: &ResourceTy,
  ) -> bool {
    let Some(facts) = self.body_facts else { return false };
    let ResourceTy::Value(field) = holder else { return false };
    let Some(loans) = facts.reassign_drop_loans.get(&drop) else { return false };
    let mut matching = loans.iter().copied().filter(|&id| {
      facts.loans.iter().find(|loan| loan.loan == id).and_then(|loan| self.release_lender(facts, loan)).as_ref() == Some(lender)
        && self.reference_effects.ends(id).any(|end| end.release && end.fact.occurrence.at == drop
          && end.fact.end_places.iter().any(|place| !place.projection.is_empty()
            && self.release_holder(facts, &transient_place(place), place) == Some(field)))
    })
    .peekable();
    matching.peek().is_some() && matching.all(|id|
      self.release_owners.get(id) == super::Owner::Releases(ReleaseClass::ProjectedDrop))
  }

  /// A walk-time return can carry a child borrow but point to its
  /// ancestor's lender. The child can stop without giving that lender
  /// back again. A shared reborrow can outlive a write to the original
  /// mutable reference slot, so it cannot return access to that slot's
  /// new referent either.
  pub(crate) fn ancestor_release_title(
    &self, loans: &[usize], holder: &ResourceAccessPoint, lender: &ResourceTy,
  ) -> Option<String> {
    let facts = self.body_facts?;
    let [id] = loans else { return None };
    let child = facts.loans.iter().find(|loan| loan.loan == *id && loan.kind == crate::facts::schema::FactBorrowKind::Shared)?;
    let local = child.lender_local?;
    let through = self.raps.place(local, facts.bindings.locals.get(&local)?)?;
    let [parent] = child.made_through.as_slice() else { return None };
    let child_ends_at_repoint = self.reference_effects.ends(*id).filter(|end| end.release).any(|end| {
      self.reference_effects.stores.values().any(|store| store.fact.occurrence.at == end.fact.occurrence.at
        && store.destination.as_local() == Some(local)
        && store.incoming.is_some_and(|ids| ids.contains(parent)) && !store.installed.contains(parent))
    });
    let parent_returns = child_ends_at_repoint
        && self.release_owners.get(*parent) == super::Owner::Releases(ReleaseClass::Repoint)
        && facts.loans.iter().find(|loan| loan.loan == *parent && loan.kind == crate::facts::schema::FactBorrowKind::Mut)
          .and_then(|loan| self.release_lender(facts, loan)).as_ref() == Some(lender)
        && self.reference_effects.ends(*parent).any(|parent_end| parent_end.release
          && self.reference_effects.ends(*id).any(|child_end| child_end.release
            && child_end.fact.occurrence == parent_end.fact.occurrence));
    parent_returns.then(|| crate::svg_generator::hover_messages::event_dot_reborrow_kept_mut_loan(
      holder.name(), through.rap.name(), &lender.name()))
  }

  pub(crate) fn repoint_uses_releases(
    &self, lhs: rustc_span::Span, assignment: rustc_span::Span, local: Local,
  ) -> bool {
    let Some(store) = self.reference_effects.assignment(lhs, assignment)
      .filter(|store| store.destination.as_local() == Some(local)) else { return false };
    let Some(incoming) = store.incoming.filter(|loans| !loans.is_empty()) else { return false };
    incoming.iter().filter(|id| !store.installed.contains(id)).all(|&id| self.release_owners.releases(id))
  }

  pub(crate) fn plan_normal_releases(&mut self) -> ReleasePlan<'a> {
    let mut plan = ReleasePlan {
      fieldless: BTreeSet::new(), releases: Vec::new(),
    };
    let Some(facts) = self.body_facts else { return plan };
    let switches = self.branch_switches();
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    for sample in facts.legs.samples.iter().filter(|sample|
      matches!(sample.boundary, crate::facts::legs::Boundary::ArmEntry(_) | crate::facts::legs::Boundary::ArmExit(_)))
    {
      edges.entry(sample.output).or_default().push(sample);
    }
    let mut deferred = Vec::new();
    for loan in facts.loans.iter().filter(|loan| self.release_owners.releases(loan.loan)) {
      let widened = self.release_owners.widened_outer(loan.loan);
      let ends: Vec<_> = self.reference_effects.ends(loan.loan).collect();
      // The caller's loan has a holder stop in this body but no lender column.
      let lender = self.release_lender(facts, loan).filter(|to| !matches!(to, ResourceTy::Caller));
      if widened && matches!(&lender, Some(ResourceTy::Deref(rap)) if rap.ref_local().is_some_and(|local|
        ends.iter().any(|end| end.release && self.replaced_reborrow_parent(loan, end.fact.occurrence, local).is_some())))
      {
        deferred.push((loan.loan, OuterRejection::ReplacedLenderGeneration));
        continue;
      }
      // A mutable caller slot and a reborrow held in a projected slot can
      // end together. Keep them under legacy placement until that holder
      // can share the occurrence-bound return that restores access.
      if widened && loan.source == crate::facts::schema::LoanSource::Caller && loan.kind == crate::facts::schema::FactBorrowKind::Mut && facts.loans.iter().any(|child|
        child.lender_local == loan.lender_local && child.made_through.contains(&loan.loan)
          && !self.release_owners.releases(child.loan)
          && self.reference_effects.ends(child.loan).any(|end|
            end.fact.end_places.iter().any(|place| !place.projection.is_empty()))
          && self.reference_effects.ends(child.loan).any(|child| child.release && ends.iter().any(|parent|
            parent.release && parent.fact.occurrence == child.fact.occurrence)))
      {
        deferred.push((loan.loan, OuterRejection::LegacyProjectedHolder));
        continue;
      }
      let mut releases = Vec::new();
      for &end in &ends {
        if folded_into_call(self.mir_body, facts, end, &ends) || self.folded_into_reborrow(facts, end) { continue; }
        // A reborrow `&mut *r` stored elsewhere is killed when `r` itself
        // goes out of scope; the loan `r` held continues through the holder
        // (`v2 = vec![r]` keeps `a` borrowed). Nothing is given back here.
        let at = end.fact.occurrence.at;
        if matches!(&lender, Some(ResourceTy::Deref(rap)) if rap.ref_local().is_some_and(|local|
          matches!(self.mir_body[at.block].statements.get(at.statement_index).map(|st| &st.kind),
            Some(StatementKind::StorageDead(dead)) if *dead == local)))
          && !loan.made_through.is_empty()
        {
          self.omitted_release_marks.insert(end.key(), "the reborrow ends with its lender reference; its parent loan continues");
          continue;
        }
        let to_line = match end.fact.fact {
          Fact::BorrowEnd { to_line, .. } | Fact::HoldEnd { to_line, .. } => to_line,
          _ => unreachable!("reference effects contain only release boundaries"),
        };
        let (mut site, mut entry) = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
        let occurrence = end.fact.occurrence;
        let mapped = edges.get(&occurrence_point(occurrence)).and_then(|samples| {
          let best = samples.iter().max_by_key(|sample| sample.leg.len())?;
          samples.iter().all(|sample| best.leg.starts_with(&sample.leg)).then_some(best)
        }).and_then(|sample| {
          if let Some(path) = drawn_leg(self.preprocessed_events, &sample.leg) {
            return Some((sample, path, false));
          }
          let (_, enclosing) = sample.leg.split_last()?;
          let to = occurrence.successor?;
          if !matches!(sample.boundary, crate::facts::legs::Boundary::ArmEntry(_))
            || facts.legs.only_target(occurrence.at) != Some(to)
          {
            return None;
          }
          Some((sample, drawn_leg(self.preprocessed_events, enclosing)?, true))
        });
        let folded = mapped.as_ref().is_some_and(|(_, _, folded)| *folded);
        if let Some((sample, path, folded)) = mapped.as_ref() {
          entry = matches!(sample.boundary, crate::facts::legs::Boundary::ArmEntry(_));
          site = Site { path: path.clone(), before: None, row: if *folded { sample.row } else { end.row } };
        }
        if occurrence.at == self.mir_body.terminator_loc(occurrence.at.block)
          && matches!(self.mir_body[occurrence.at.block].terminator().kind, TerminatorKind::SwitchInt { .. })
        {
          let Some(to) = occurrence.successor else { continue };
          if !entry && mapped.is_none() && facts.legs.only_target(occurrence.at) != Some(to) {
            // A switch with another executable successor needs a drawn leg.
            if widened && (end.release && lender.is_some() || !self.release_holders(facts, end).is_empty())
              && facts.legs.executes_edge(occurrence.at, to)
            {
              deferred.push((loan.loan, OuterRejection::MissingReleaseLeg));
              releases.clear();
              break;
            }
            continue;
          }
        }
        if site.path.is_empty() && occurrence.at == self.mir_body.terminator_loc(occurrence.at.block)
          && matches!(self.mir_body[occurrence.at.block].terminator().kind, TerminatorKind::FalseEdge { .. })
          && self.mir_body.basic_blocks.predecessors()[occurrence.at.block].iter().any(|&before| {
            facts.entered(self.mir_body.terminator_loc(before), Some(occurrence.at.block.start_location())).is_some()
          })
        {
          // The real edge inherits its incoming arm's choice. Without a
          // displayed leg, an end here would look unconditional.
          if widened && (end.release && lender.is_some() || !self.release_holders(facts, end).is_empty()) {
            deferred.push((loan.loan, OuterRejection::MissingReleaseLeg));
            releases.clear();
            break;
          }
          continue;
        }
        if entry && !folded && !self.release_owners.projected_drops.contains_key(&end.key()) {
          if let Some(&(branch, arm)) = site.path.last() {
            if let Some((_, ExternalEvent::Branch { branch_type, .. })) =
              branch_at(self.preprocessed_events, branch, &mut Vec::new())
            {
              site.row = branch_type.get_start_end(arm).0;
            }
          }
          if widened && !end.release { site.row = end.row; }
          site.before = events_at(self.preprocessed_events, &site.path)
            .and_then(|events| events.first().map(|(_, event)| event.get_id()));
        }
        let holders = if self.release_owners.projected_drops.contains_key(&end.key()) { BTreeMap::new() }
          else { self.release_holders(facts, end).into_iter()
            .filter(|(_, (_, rap))| self.column_on_release_leg(&site, rap)).collect() };
        // A caller loan held by another column at its end (`let m = s;
        // let o = Some(m); if let Some(x) = o { .. }`) is drawn by the walk
        // as lent from the parameter (`s` to `x`); it gives the borrow back
        // to the parameter's column. Held by the parameter itself, it has
        // no lender column in this body.
        // Only a copy of the parameter's own reference gives back to it: a
        // reborrow child ending here gives its own loan back.
        // The parameter's own region holds its caller loan everywhere, so
        // the other holder is the column the loan reached.
        let is_param = |slot: &PlaceId| loan.source == crate::facts::schema::LoanSource::Caller && slot.projection.is_empty()
          && loan.lender_local == Some(slot.local);
        let other_holder = holders.iter().any(|(slot, (evidence, _))| *evidence != HolderEvidence::Caller && !is_param(slot));
        // A shared parameter (`&T`) is `Copy` and stays initialized; a
        // `&mut` one only reaches another holder by a move or a reborrow.
        let back = (loan.source == crate::facts::schema::LoanSource::Caller && loan.kind == crate::facts::schema::FactBorrowKind::Shared).then(|| loan.lender_local
            .and_then(|param| Some(&self.raps.place(param, facts.bindings.locals.get(&param)?)?.rap))
            .filter(|rap| rap.is_ref()).map(|rap| ResourceTy::Deref(rap.clone()))).flatten();
        // A reborrow made through the parameter itself that ends here gives
        // the parameter back on its own.
        let copied = back.is_some() && !facts.loans.iter().any(|child|
          child.made_through.contains(&loan.loan)
            && self.release_lender(facts, child) == back
            && self.reference_effects.ends(child.loan)
              .any(|other| other.release && other.fact.occurrence == end.fact.occurrence));
        let mut holders = holders;
        let lender = if end.release && other_holder && copied {
          // The give-back on the parameter's column stands for it.
          if back.is_some() { holders.retain(|slot, _| !is_param(slot)); }
          back
        } else { lender.clone() };
        let lender = lender.filter(|to| to.extract_rap().is_none_or(|rap|
          self.column_on_release_leg(&site, rap) && self.release_endpoint_in_scope(facts, end, rap)));
        releases.push(Release {
          site, end, holders, lender,
          rule: if entry { ReleaseRule::ArmEntry } else if !loan.issuance_path.is_empty() {
            ReleaseRule::ArmLoan
          } else { ReleaseRule::InArm },
        });
      }
      for release in &releases {
        if release.rule != ReleaseRule::ArmEntry || release.end.fact.fieldless_operand.is_none() { continue; }
        let occurrence = release.end.fact.occurrence;
        if let Some(to) = occurrence.successor {
          plan.fieldless.insert((loan.loan, SwitchEdge { switch: occurrence.at, successor: to.block }));
        }
      }
      plan.releases.extend(releases);
    }
    for (loan, reason) in deferred { self.release_owners.defer_outer(loan, reason); }
    plan
  }

  fn column_on_release_leg(&self, site: &Site, rap: &ResourceAccessPoint) -> bool {
    // A column introduced by the selected arm exists on that leg. A
    // column introduced by a sibling cannot be created by a release.
    let mut events = &*self.preprocessed_events;
    for &(id, arm) in &site.path {
      let Some((_, ExternalEvent::Branch { branches, .. })) = events.iter().find(|(_, event)| event.get_id() == id) else {
        return false;
      };
      if !branches[arm].decl_vars.contains(rap) && branches.iter().any(|b| b.decl_vars.contains(rap)) {
        return false;
      }
      events = &branches[arm].e_data;
    }
    true
  }

  pub(super) fn release_endpoint_in_scope(&self, facts: &BodyFacts, end: Boundary<'_>, rap: &ResourceAccessPoint) -> bool {
    let Some(local) = rap.scope_local() else { return true };
    let point = crate::facts::SegmentPoint::Before(end.fact.occurrence.at);
    facts.segment_points.get(&point).or_else(|| facts.row_plan_points.get(&point))
      .is_none_or(|state| state.locals.get(rap.name()) == Some(&Some(local)))
  }

  fn slice_binding_title(&self, end: Boundary<'_>, slot: &PlaceId, holder: &ResourceAccessPoint,
    lender: &ResourceTy,
  ) -> Option<String> {
    if !end.release || !slot.projection.is_empty() { return None; }
    let [place] = end.fact.end_places.as_slice() else { return None };
    if transient_place(place) != *slot { return None; }
    let local = lender.extract_rap()?.owner_local()?;
    let borrow = self.bwf.borrow_set.location_map().get_index(end.loan)?.1;
    if borrow.borrowed_place().as_local() != Some(local) { return None; }
    let at = end.fact.occurrence.at;
    let StatementKind::Assign(assign) = &self.mir_body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let Rvalue::Ref(_, projected, source) = assign.1 else { return None };
    if assign.0.as_local() != Some(slot.local) || !source.projection.iter().any(|p|
      matches!(p, ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. }))
    {
      return None;
    }
    let projected = if matches!(projected, rustc_middle::mir::BorrowKind::Mut { .. }) { "mutable" } else { "shared" };
    let kind = match borrow.kind() {
      rustc_middle::mir::BorrowKind::Mut { .. } => "mutable",
      rustc_middle::mir::BorrowKind::Shared => "shared",
      _ => return None,
    };
    let holder = styled_name_html(holder.name());
    let lender = styled_name_html(lender.extract_rap()?.name());
    Some(format!("{holder} holds a {projected} reference into the matched value. The {kind} borrow of {lender} ends here. This borrow no longer restricts access to {lender}."))
  }

  fn release_holders(&self, facts: &BodyFacts, end: Boundary<'_>)
    -> BTreeMap<PlaceId, (HolderEvidence, ResourceAccessPoint)>
  {
    let edge = end.fact;
    let at = edge.occurrence.at;
    let installed = self.mir_body[at.block].statements.get(at.statement_index)
      .and_then(|stmt| match &stmt.kind {
        StatementKind::Assign(assign) => Some(assign.0),
        _ => None,
      });
    // The operand can carry a derived reborrow of this loan. When both end
    // on the same edge, the parent reference also has its own ending place.
    let parent = facts.loans.iter().find(|loan| loan.loan == end.loan)
      .filter(|_| end.release && self.release_owners.widened_outer(end.loan));
    let parent_slots: BTreeSet<_> = if let Some(parent) = parent {
      facts.loans.iter().filter(|child| child.made_through.contains(&end.loan)
        && self.reference_effects.ends(child.loan).any(|other| other.release && other.fact.occurrence == edge.occurrence))
        .filter_map(|child| {
          let place = super::owner::borrowed_place(self.tcx, self.mir_body, self.bwf, child)?;
          let (base, _) = place.iter_projections().find(|(base, step)|
            *step == ProjectionElem::Deref && base.ty(self.mir_body, self.tcx).ty.is_ref())?;
          // A deeper reborrow can also depend on the caller's loan. Its
          // source is a child slot, while this mark ends the parent's slot.
          if !base.projection.is_empty() || if parent.source == crate::facts::schema::LoanSource::Caller {
            parent.lender_local != Some(base.local)
          } else {
            !parent.direct_locals.contains(&base.local)
          } { return None; }
          let place = base.to_place(self.tcx);
          Some(PlaceId::new(self.tcx, place))
        }).collect()
    } else { BTreeSet::new() };
    edge.caller_slot.iter().map(|p| (p, HolderEvidence::Caller))
      .chain(end.release.then(|| super::owner::stored_receiver(self.mir_body, facts, end.loan, edge.occurrence)).flatten()
        .map(|p| (p, HolderEvidence::StoredReceiver)))
      .chain(edge.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| (&proof.slot, HolderEvidence::Reaching)))
      .chain(edge.end_places.iter().map(|place| {
        let receives = end.release && installed.is_some_and(|dest| place.matches(self.tcx, dest));
        (place, if receives { HolderEvidence::Installed }
          else if edge.wording_end_places.contains(place) { HolderEvidence::Wording }
          else { HolderEvidence::Ending })
      }))
      .chain(edge.operand_end_places.iter().map(|place| (place, HolderEvidence::Operand)))
      .filter(|(place, _)| edge.fieldless_operand.as_ref() != Some(*place))
      .filter_map(|(place, evidence)| {
        let slot = transient_place(place);
        if self.writes_back_holder(end, &slot) { return None; }
        let rap = self.release_holder(facts, &slot, place)?;
        // A value carrying the loan without being a reference: a closure
        // capturing by reference, a `Vec<&str>`, a struct with a reference.
        let carries = rap.is_ref() || rap.holds_borrow() || slot.projection.is_empty()
          && self.mir_body.local_decls[slot.local].ty.walk()
            .any(|arg| matches!(arg.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)));
        if rap.is_fn() || rap.is_temporary() || !carries { return None; }
        // An unused shared field copy has one own end with its note.
        if rap.is_member() && self.unused_shared_field_copy(rap, end.loan).is_some() { return None; }
        let evidence = if rap.is_ref() && parent_slots.contains(&slot) { HolderEvidence::ReborrowParent } else { evidence };
        Some((slot, (evidence, rap.clone())))
      }).collect()
  }

  fn folded_into_reborrow(&self, facts: &BodyFacts, end: Boundary<'_>) -> bool {
    // The reborrow mark already shows that access through the parent
    // changes here. The parent still carries the original loan through
    // the child, which ends on its own compiler boundary. That holds only
    // when a drawn column takes the reborrow: one passed straight to a call
    // (`r3.clone()`) shows no transfer, so the parent's own stop stays.
    !end.release && (self.release_owners.widened_outer(end.loan)
      || matches!(self.release_owners.get(end.loan), super::Owner::Releases(ReleaseClass::NamedHolder(_))))
      && !self.shared_aggregate_reborrows.contains_key(&end.fact.occurrence.at) && facts.loans.iter().any(|child| {
      if child.issue != Some(end.fact.occurrence.at) || !child.made_through.contains(&end.loan)
        || child.to_call.is_some() { return false; }
      let Some(borrowed) = super::owner::borrowed_place(self.tcx, self.mir_body, self.bwf, child) else { return false; };
      end.fact.end_places.iter().any(|place| borrowed.iter_projections().any(|(base, step)|
        step == ProjectionElem::Deref && base.ty(self.mir_body, self.tcx).ty.is_ref() && place.matches(self.tcx, base.to_place(self.tcx))))
    })
  }

  fn writes_back_holder(&self, end: Boundary<'_>, slot: &PlaceId) -> bool {
    if end.release { return false; }
    let at = end.fact.occurrence.at;
    let Some(StatementKind::Assign(stage)) = self.mir_body[at.block].statements.get(at.statement_index)
      .map(|stmt| &stmt.kind) else { return false };
    let Rvalue::Use(Operand::Copy(src) | Operand::Move(src)) = stage.1 else { return false };
    if PlaceId::new(self.tcx, src) != *slot { return false; }
    let Some(next) = end.fact.occurrence.successor else { return false };
    self.mir_body[next.block].statements.get(next.statement_index).is_some_and(|stmt| {
      matches!(&stmt.kind, StatementKind::Assign(write)
        if matches!(write.1, Rvalue::Use(Operand::Move(temp) | Operand::Copy(temp)) if temp == stage.0)
          && PlaceId::new(self.tcx, write.0) == *slot)
    })
  }

  /// At a joined call the argument temporary carries one of several MIR
  /// reborrows. The parent need not have a live named holder at the call.
  /// The source of the reborrow still supplies a conditional arrow.
  fn joined_argument_holder(&self, facts: &BodyFacts, end: Boundary<'_>) -> Option<ResourceAccessPoint> {
    let occurrence = end.fact.occurrence;
    if !normal_call_return(self.mir_body, occurrence) { return None; }
    let mut holders = facts.joined_argument_loans.iter()
      .filter(|((at, _), _)| *at == occurrence.at)
      .flat_map(|(_, sources)| sources)
      .filter_map(|&id| {
        let child = facts.loans.iter().find(|loan| loan.loan == id && loan.made_through == [end.loan])?;
        if !self.reference_effects.ends(id).any(|edge| edge.release && edge.fact.occurrence == occurrence) {
          return None;
        }
        let local = child.lender_local?;
        let name = facts.bindings.locals.get(&local)?;
        let holder = &self.raps.place(local, name)?.rap;
        holder.is_ref().then_some(holder)
      });
    let holder = holders.next()?;
    holders.all(|other| other == holder).then(|| holder.clone())
  }

  fn release_holder(&self, facts: &BodyFacts, slot: &PlaceId, place: &EndPlace) -> Option<&ResourceAccessPoint> {
    if !slot.projection.is_empty() {
      if facts.projected_columns.contains_key(slot) {
        return Some(&self.raps.place(slot.local, &place.name)?.rap);
      }
      return None;
    }
    let column = facts.bindings.locals.get(&slot.local)?;
    Some(&self.raps.place(slot.local, column)?.rap)
  }

  pub(super) fn release_lender(&self, facts: &BodyFacts, loan: &LoanInfo) -> Option<ResourceTy> {
    if loan.source == crate::facts::schema::LoanSource::Caller {
      return Some(ResourceTy::Caller);
    }
    let local = loan.lender_local?;
    let borrowed = super::owner::borrowed_place(self.tcx, self.mir_body, self.bwf, loan);
    if let Some(slot) = borrowed.map(|place| PlaceId::new(self.tcx, place)) {
      let mut projected = facts.projected_columns.iter().filter(|(place, _)| place.local == local)
        .filter_map(|(place, column)| {
          let suffix = slot.projection.strip_prefix(place.projection.as_slice())?;
          let rap = &self.raps.place(local, column)?.rap;
          let to = match suffix {
            [] => ResourceTy::Value(rap.clone()),
            [crate::facts::EndProjection::Deref, ..] if rap.is_ref() => ResourceTy::Deref(rap.clone()),
            _ => return None,
          };
          Some((place.projection.len(), to))
        }).collect::<Vec<_>>();
      projected.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
      if let Some((_, to)) = projected.first().filter(|(len, _)| projected.get(1).is_none_or(|(next, _)| next != len)) {
        return Some(to.clone());
      }
    }
    let Some(name) = facts.bindings.locals.get(&local) else {
      // An extended temporary's column records its MIR place. The deepest
      // column containing the borrowed place lends (`(temporary).age`).
      facts.temporary(local)?.extension.as_ref()?.borrow?;
      let slot = PlaceId::new(self.tcx, borrowed?);
      #[expect(clippy::disallowed_methods, reason = "the deepest matching column is unique or rejected, independent of order")]
      let mut columns: Vec<_> = self.raps.columns.values().filter_map(|data| {
        let place = self.row_layout.synthetic_places.get(data.rap.hash())?;
        (place.local == slot.local && slot.projection.starts_with(&place.projection))
          .then_some((place.projection.len(), &data.rap))
      }).collect();
      columns.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
      let (len, rap) = columns.first()?;
      return columns.get(1).is_none_or(|(next, _)| next != len).then(|| ResourceTy::Value((*rap).clone()));
    };
    let rap = &self.raps.place(local, name)?.rap;
    if rap.is_ref() {
      let place = borrowed?;
      if place.projection.first() == Some(&ProjectionElem::Deref) {
        return Some(ResourceTy::Deref(rap.clone()));
      }
      if !place.projection.is_empty() { return None; }
    }
    Some(ResourceTy::Value(rap.clone()))
  }

  /// An older end template can be missing its loan even when the MIR identifies
  /// the holder and lender. Match their places or a receiver's recorded operand.
  /// Distinct loans between the same places still need an issuing definition.
  pub(crate) fn untagged_end_loan(
    &self, event: &ExternalEvent, holder: &ResourceAccessPoint, to: &ResourceTy,
  ) -> Option<usize> {
    if let Some(ends) = self.drawn_references.ends.get(&event.get_id()) {
      let first = ends.first()?.loan;
      return ends.iter().all(|end| end.loan == first).then_some(first);
    }
    let facts = self.body_facts?;
    let slot = if holder.is_member() { reference_slot(facts, holder)? }
      else { PlaceId { local: holder.scope_local()?, projection: Vec::new() } };
    let matches_slot = |place: &EndPlace| place.local == slot.local.index() && place.projection == slot.projection;
    let release = !matches!(event, ExternalEvent::RefDie { .. });
    let issued = to.extract_rap().and_then(|lender| self.ext_temp_borrow_span(lender)).and_then(|span| self.loan_at_span(span));
    let lender_matches = |loan: &LoanInfo| {
      issued.is_some_and(|issued| issued.loan == loan.loan) || self.release_lender(facts, loan).as_ref() == Some(to)
    };
    let mut matches = facts.loans.iter().filter(|loan| {
      lender_matches(loan) && self.reference_effects.ends(loan.loan).any(|end|
        end.release == release && end.fact.end_places.iter().any(matches_slot))
    }).map(|loan| loan.loan).collect::<BTreeSet<_>>();
    if release && holder.holds_borrow() {
      for call in &facts.call_relationships.calls {
        let Some(receiver) = call.holders.as_ref().and_then(|holders| holders.receiver.as_ref())
          .filter(|receiver| matches_slot(&receiver.place)) else { continue };
        for operand in &receiver.loans {
          if !operand.signature_tied || !receiver.stored_arguments.contains(&operand.argument) { continue; }
          let Some(loan) = facts.loans.iter().find(|loan| loan.loan == operand.loan) else { continue };
          let caller_operand = loan.source == crate::facts::schema::LoanSource::Caller && matches!(to, ResourceTy::Value(rap)
            if rap.ref_local().is_some() && rap.ref_local() == loan.lender_local);
          if (lender_matches(loan) || caller_operand) && self.reference_effects.ends(operand.loan).any(|end|
            end.release && normal_call_return(self.mir_body, end.fact.occurrence) && end.fact.occurrence.at == call.location)
          {
            matches.insert(operand.loan);
          }
        }
      }
    }
    let mut matches = matches.into_iter();
    matches.next().filter(|_| matches.next().is_none())
  }

  pub(crate) fn emit_normal_releases(&mut self, mut plan: ReleasePlan<'a>) {
    let Some(facts) = self.body_facts else { return };
    // One occurrence can have several candidate slots, including the
    // original caller slot of a transferred reference. Prefer the compiler
    // evidence for the value ending on this edge. If it names several
    // equally strong slots, the lender endpoint can still be drawn.
    let mut candidates = BTreeMap::<_, (HolderEvidence, BTreeSet<&PlaceId>)>::new();
    for release in &plan.releases {
      for (slot, &(evidence, _)) in &release.holders {
        let (best, slots) = candidates.entry(release.end.key()).or_insert_with(|| (evidence, BTreeSet::new()));
        if evidence > *best {
          *best = evidence;
          slots.clear();
        }
        if evidence == *best { slots.insert(slot); }
      }
    }
    // Equally strong slots of different locals are coexisting holders that
    // all stop here (`let (copy, last) = (r, r);` on a `?` return): each
    // gets its mark. Slots of one local (a struct and its field) stay
    // ambiguous and name no holder.
    let selected: BTreeMap<_, BTreeSet<PlaceId>> = candidates.into_iter().filter_map(|(key, (_, slots))| {
      let locals: BTreeSet<_> = slots.iter().map(|slot| slot.local).collect();
      (locals.len() == slots.len()).then(|| (key, slots.into_iter().cloned().collect()))
    }).collect();
    for release in &mut plan.releases {
      release.holders.retain(|slot, _| selected.get(&release.end.key()).is_some_and(|slots| slots.contains(slot)));
    }
    // The holder's only reaching definition, when it dominates the end, is
    // the value the holder has there: `h.r = &t; read(h.r);` ends `h.r`'s
    // borrow of `t`. Another loan ending on the same edge only because the
    // holder's region still contains it (a struct's single lifetime keeps
    // the old referent of the repointed field borrowed) is not attributed
    // to the holder; the borrow of `s` ends with no holder named. A parent
    // of the proven loan (`&*m`) is still carried by the reborrow and keeps
    // its holder. At a join several definitions reach the end and every
    // alternative keeps the holder.
    let body = self.mir_body;
    let dominant = |release: &Release<'_>, slot: &PlaceId| release.end.fact.holder_proofs.iter().any(|proof|
      !proof.retains && transient_place(&proof.slot) == *slot
        && proof.definition.is_some_and(|def| super::dominates(body, def.at, release.end.fact.occurrence.at)));
    let mut proven_loans = BTreeMap::<HolderKey, BTreeSet<usize>>::new();
    let mut definitions = BTreeMap::<HolderKey, BTreeSet<_>>::new();
    let mut unproven = BTreeSet::<HolderKey>::new();
    for release in &plan.releases {
      for slot in release.holders.keys() {
        let key = (slot.clone(), release.end.fact.occurrence);
        let proofs: Vec<_> = release.end.fact.holder_proofs.iter()
          .filter(|proof| !proof.retains && transient_place(&proof.slot) == *slot).map(|proof| proof.definition).collect();
        if proofs.is_empty() { unproven.insert(key.clone()); }
        definitions.entry(key.clone()).or_default().extend(proofs);
        if dominant(release, slot) { proven_loans.entry(key).or_default().insert(release.end.loan); }
      }
    }
    // A reference local's other loan with no reaching proof may still have
    // arrived through a call's result (`r = v.first()` in a let-chain), so
    // only a field, whose struct's single lifetime is the known source of
    // the extra loan, drops an unproven alternative.
    proven_loans.retain(|key, _| definitions.get(key).is_some_and(|defs| defs.len() == 1)
      && (!key.0.projection.is_empty() || !unproven.contains(key)));
    for release in &mut plan.releases {
      let occurrence = release.end.fact.occurrence;
      let loan = release.end.loan;
      let before = release.holders.len();
      release.holders.retain(|slot, _| {
        let Some(loans) = proven_loans.get(&(slot.clone(), occurrence)) else { return true };
        loans.contains(&loan)
          || loans.iter().any(|&child| facts.loans.iter().any(|info| info.loan == child && info.made_through.contains(&loan)))
      });
      if release.holders.is_empty() && before > 0 {
        self.omitted_release_marks.insert(release.end.key(), "the holder's reaching definition carries another loan");
      }
    }
    let mut reaching = BTreeMap::<HolderKey, BTreeSet<usize>>::new();
    for release in &plan.releases {
      if release.rule != ReleaseRule::ArmEntry { continue; }
      for slot in release.holders.keys() {
        reaching.entry((slot.clone(), release.end.fact.occurrence)).or_default().insert(release.end.loan);
      }
    }
    let mut holders = BTreeMap::<HolderKey, (Site, ResourceAccessPoint, BTreeMap<usize, Boundary<'a>>)>::new();
    let mut lenders = BTreeMap::new();
    for mut release in plan.releases {
      let occurrence = release.end.fact.occurrence;
      // An entry ending several reaching definitions is displayed with
      // the decision that releases all of them, on the selected leg.
      if release.rule == ReleaseRule::ArmEntry && release.holders.keys().any(|slot|
        reaching.get(&(slot.clone(), occurrence)).is_some_and(|loans| loans.len() > 1))
      {
        release.site.row = release.end.row;
      }
      for (slot, (_, rap)) in &release.holders {
        let (_, _, ends) = holders.entry((slot.clone(), occurrence))
          .or_insert_with(|| (release.site.clone(), rap.clone(), BTreeMap::new()));
        ends.insert(release.end.loan, release.end);
      }
      if release.end.release && release.lender.is_some() {
        lenders.entry(release.end.key()).or_insert(release);
      }
    }

    // The other producers can already have a return from the same slot.
    // Keep their lender events and attach them to the common holder mark.
    let switches = self.branch_switches();
    let mut templates = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut templates);
    let mut shared = BTreeMap::<HolderKey, Vec<(usize, Vec<Boundary<'a>>)>>::new();
    for (row, event, path) in &templates {
      let id = event.get_id();
      if self.row_layout.reacquire_holders.contains_key(&id)
        || !matches!(&event, ExternalEvent::StaticDie { still_borrowed_by, exhaustion, .. }
          | ExternalEvent::MutableDie { still_borrowed_by, exhaustion, .. }
          if still_borrowed_by.is_empty() && exhaustion.is_empty())
      {
        continue;
      }
      let (ResourceTy::Value(holder), to) = endpoints(event) else { continue };
      let Some(slot) = reference_slot(facts, holder) else { continue };
      let Some(destination) = to.extract_rap() else { continue };
      let mut proved = Vec::new();
      for &loan in &self.end_loans[&id] {
        let Some(info) = facts.loans.iter().find(|info| info.loan == loan) else { break };
        if self.release_owners.releases(loan) || self.release_lender(facts, info).as_ref() != Some(to) {
          break;
        }
        let mut boundaries = self.reference_effects.ends(loan).filter(|end| {
          let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
          let occurrence = end.fact.occurrence;
          end.fact.drop_route == DropRoute::Normal && normal_call_return(self.mir_body, occurrence)
            && self.row_layout.arm_end_occurrences.get(&id).is_none_or(|bound| *bound == occurrence)
            && (end.fact.holder_proofs.iter().any(|proof|
              !proof.retains && proof.definition.is_some() && transient_place(&proof.slot) == slot)
              || holder.is_ref() && end.fact.end_places.iter().any(|place| transient_place(place) == slot))
            && self.normal_fork_site(facts, &switches, end.row, end.fact, to_line).0
              .matches(self.preprocessed_events, path, *row, id)
        });
        let Some(end) = boundaries.next().filter(|end| boundaries.all(|other| other.key() == end.key())) else { break };
        proved.push(end);
      }
      let Some(first) = proved.first() else { continue };
      let key = (slot, first.fact.occurrence);
      if proved.len() != self.end_loans[&id].len()
        || proved.iter().any(|end| end.fact.occurrence != key.1)
      {
        continue;
      }
      let Some((site, rap, ends)) = holders.get_mut(&key) else { continue };
      if site.path != *path || site.row != *row || holder != rap || holder == destination { continue; }
      ends.extend(proved.iter().map(|end| (end.loan, *end)));
      shared.entry(key).or_default().push((id, proved));
    }

    // A call result can install a reaching loan even when the earlier
    // producer had no release template for the joined read.
    for ((slot, occurrence), (site, rap, ends)) in &mut holders {
      if !normal_call_return(self.mir_body, *occurrence) { continue; }
      for store in self.reference_effects.stores.values() {
        if PlaceId::new(self.tcx, store.destination) != *slot
          || !store.prior.is_some_and(|prior| ends.values().any(|end| end.fact.holder_proofs.iter().any(|proof|
            transient_place(&proof.slot) == *slot && proof.definition == Some(prior))))
        {
          continue;
        }
        for &loan in store.installed {
          if ends.contains_key(&loan) || self.release_owners.get(loan) != super::Owner::Legacy { continue; }
          let Some(end) = self.reference_effects.ends(loan).find(|end| {
            let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
            end.fact.drop_route == DropRoute::Normal && end.fact.occurrence == *occurrence
              && end.fact.end_places.iter().any(|place| transient_place(place) == *slot)
              && self.normal_fork_site(facts, &switches, end.row, end.fact, to_line).0.path == site.path
          }) else { continue };
          let Some(info) = facts.loans.iter().find(|info| info.loan == loan && info.kind == crate::facts::schema::FactBorrowKind::Shared) else { continue };
          let lender = self.release_lender(facts, info).filter(|to| to.extract_rap().is_some_and(|to|
            to != rap && !to.is_ref() && self.column_on_release_leg(site, to)
              && self.release_endpoint_in_scope(facts, end, to)));
          let Some(lender) = lender else { continue };
          if templates.iter().any(|(row, event, path)| self.end_loans[&event.get_id()].contains(&loan)
            && endpoints(event).1 == &lender && site.matches(self.preprocessed_events, path, *row, event.get_id()))
          {
            continue;
          }
          lenders.entry(end.key()).or_insert_with(|| Release {
            end, site: site.clone(), rule: ReleaseRule::InArm, lender: Some(lender),
            holders: BTreeMap::from([(slot.clone(), (HolderEvidence::Ending, rap.clone()))]),
          });
          ends.insert(loan, end);
        }
      }
    }

    let mut marks = HolderMarks::new();
    let mut row_marks = BTreeMap::<(PlaceId, Path, usize), (usize, ResourceAccessPoint, bool, rustc_middle::mir::Location)>::new();
    // Other producers' dots that took a holder's mark: whether one carries a release.
    let mut adopted = BTreeMap::<usize, bool>::new();
    for ((slot, occurrence), (site, rap, ends)) in holders {
      if ends.values().all(|end| !end.release) && self.moves_enclosing_value(&slot, occurrence)
        && moves_column(self.preprocessed_events, site.row, &rap)
      {
        for end in ends.values() { self.omitted_release_marks.insert(end.key(), "the move shows where the holder stops"); }
        continue;
      }
      let rule = if ends.len() > 1 { ReleaseRule::Alternatives }
        else if ends.values().all(|end| !end.release) { ReleaseRule::HoldEnd }
        else { ReleaseRule::Handoff };
      let ends: Vec<_> = ends.into_values().collect();
      // A second end for a holder that already has a mark on the same leg
      // and row folds into it: the column stops once, and a later dot on
      // that row would sit below where its line ends. A store into the
      // holder on that row (a repoint) separates the old value's end from
      // the new one's.
      let stored_on_row = self.reference_effects.stores.values().any(|store| store.row == site.row
        && PlaceId::new(self.tcx, store.destination) == slot);
      // One producer per holder row: when another producer already ends
      // this holder's borrow with a dot on the same leg and row, that dot is
      // the holder's end there; a second dot below it would sit past where
      // the column stops. A repoint on the row keeps its own ends.
      if let Some((_, other, _)) = templates.iter().filter(|_| !stored_on_row).find(|(row, event, path)| *row == site.row && *path == site.path
        && matches!(endpoints(event).0, ResourceTy::Value(from) if *from == rap)
        && matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. } | ExternalEvent::RefDie { .. })
        && !self.row_layout.reacquire_holders.contains_key(&event.get_id())
        && !shared.values().flatten().any(|(id, _)| *id == event.get_id()))
      {
        // That dot carries what this mark would have said (the hold end or
        // the release) and the conditional releases bound to the holder.
        // As for two planner ends on one row, a release subsumes a hold end
        // ("stops using … remains live").
        let other = other.get_id();
        let title = self.holder_title(facts, &slot, &rap, &ends);
        let releases_here = ends.iter().any(|end| end.release);
        let titles = &mut self.row_layout.holder_handoff_titles;
        match (titles.get_mut(&other), adopted.get(&other).copied()) {
          (Some(existing), Some(false)) if releases_here => {
            *existing = title;
            adopted.insert(other, true);
          }
          (Some(existing), _) if releases_here && !existing.contains(&title) => {
            if !existing.ends_with('.') { existing.push('.'); }
            existing.push(' ');
            existing.push_str(&title);
          }
          (Some(_), _) => {}
          (None, _) => {
            titles.insert(other, title);
            adopted.insert(other, releases_here);
          }
        }
        for (release, boundaries) in shared.remove(&(slot.clone(), occurrence)).into_iter().flatten() {
          self.row_layout.reacquire_holders.insert(release, (*rap.hash(), other));
          self.row_layout.record_arm_point(release, boundaries[0].fact);
          self.drawn_references.ends.insert(release, boundaries);
        }
        for end in &ends { self.omitted_release_marks.insert(end.key(), "the holder's end on this row is another producer's mark"); }
        marks.insert((slot, occurrence), (other, rap.clone(), rule));
        continue;
      }
      let releases_here = ends.iter().any(|end| end.release);
      if let Some((first, first_rap, first_releases)) = row_marks.get_mut(&(slot.clone(), site.path.clone(), site.row))
        .filter(|_| !releases_here || !stored_on_row)
        // Only a later end on the same run: the first mark's instruction
        // dominates this one (not an alternative route through the row).
        .filter(|(.., at)| super::dominates(self.mir_body, *at, occurrence.at))
        .map(|(id, rap, releases, _)| (*id, rap.clone(), releases))
      {
        // The release says what the column's end means; a hold end on the
        // same row ("stops using … remains live") is subsumed by it.
        let title = self.holder_title(facts, &slot, &rap, &ends);
        if releases_here && !*first_releases {
          self.row_layout.holder_handoff_titles.insert(first, title);
          *first_releases = true;
        } else if releases_here {
          if let Some(existing) = self.row_layout.holder_handoff_titles.get_mut(&first) {
            if !existing.contains(&title) {
              if !existing.ends_with('.') { existing.push('.'); }
              existing.push(' ');
              existing.push_str(&title);
            }
          }
        }
        for end in &ends { self.omitted_release_marks.insert(end.key(), "folded into the holder's mark on the same row"); }
        marks.insert((slot, occurrence), (first, first_rap.clone(), rule));
        continue;
      }
      let id = *self.unique_id;
      *self.unique_id += 1;
      row_marks.insert((slot.clone(), site.path.clone(), site.row), (id, rap.clone(), ends.iter().any(|end| end.release), occurrence.at));
      for end in ends.iter().filter(|end| !end.release) {
        if let Some((transfer, title)) = self.shared_aggregate_reborrows.get(&end.fact.occurrence.at) {
          self.row_layout.aggregate_titles.insert(*transfer, title.clone());
        }
      }
      let caller = match ends.as_slice() {
        [end] if end.release => facts.loans.iter().find(|loan| loan.loan == end.loan && loan.source == crate::facts::schema::LoanSource::Caller),
        _ => None,
      };
      let mut title = self.holder_title(facts, &slot, &rap, &ends);
      if let Some(receiver) = caller.filter(|loan| loan.lender_local == rap.ref_local())
        .filter(|_| normal_call_return(self.mir_body, occurrence))
        .and_then(|loan| facts.call_relationships.call(occurrence.at)?.holders.as_ref()?.receiver.as_ref()
          .filter(|receiver| receiver.loans.iter().any(|operand| operand.loan == loan.loan && operand.signature_tied
            && receiver.stored_arguments.contains(&operand.argument))))
      {
        let context = crate::svg_generator::hover_messages::event_dot_reacquire_through_ref(
          rap.name(), Some(crate::svg_generator::hover_messages::Borrower::Code(&receiver.place.name)), false, rap.is_mutref(), rap.points_to_copy());
        title = format!("{context}. {title}");
      }
      self.row_layout.holder_handoff_titles.insert(id, title);
      let from = ResourceTy::Value(rap.clone());
      let event = if let Some(caller) = caller {
        let to = ResourceTy::Caller;
        if self.drawn_borrow_kind(&rap).unwrap_or(caller.kind == crate::facts::schema::FactBorrowKind::Mut) {
          ExternalEvent::MutableDie { id, slot: id, from, to, static_lender: None,
            still_borrowed_by: Vec::new(), of_ref_var: false, exhaustion: Vec::new() }
        } else {
          ExternalEvent::StaticDie { id, slot: id, from, to, static_lender: None,
            still_borrowed_by: Vec::new(), of_ref_var: false, exhaustion: Vec::new() }
        }
      } else {
        ExternalEvent::RefDie { id, slot: id, from, to: ResourceTy::Anonymous,
          num_curr_borrowers: usize::from(ends.iter().any(|end| !end.release)) }
      };
      self.row_layout.record_reference_mark(id, slot.clone(), occurrence,
        ends.iter().flat_map(|end| &end.fact.holder_proofs));
      for (release, boundaries) in shared.remove(&(slot.clone(), occurrence)).into_iter().flatten() {
        self.row_layout.reacquire_holders.insert(release, (*rap.hash(), id));
        self.row_layout.record_arm_point(release, boundaries[0].fact);
        self.drawn_references.ends.insert(release, boundaries);
      }
      marks.insert((slot, occurrence), (id, rap, rule));
      self.insert_release(site, event, ends, false);
    }

    for release in lenders.into_values() {
      let Release { end, site, rule, holders, lender } = release;
      let to = lender.unwrap();
      let Some(info) = facts.loans.iter().find(|loan| loan.loan == end.loan) else { continue };
      let id = *self.unique_id;
      *self.unique_id += 1;
      let histories = site.path.last().and_then(|&(branch, arm)| {
        let (_, ExternalEvent::Branch { branches, .. }) = branch_at(self.preprocessed_events, branch, &mut Vec::new())? else {
          return None;
        };
        self.fork_end_cases(branches[arm].source?, info.loan)
      }).filter(|_| rule == ReleaseRule::ArmEntry);
      let call_return = normal_call_return(self.mir_body, end.fact.occurrence);
      let mut sources = holders.keys().filter_map(|slot| {
        let mark = marks.get(&(slot.clone(), end.fact.occurrence))?;
        let to_same_column = to.extract_rap().is_some_and(|to| to == &mark.1);
        // A consuming call can end the loan through a hidden operand.
        // A reaching definition at its issuance still identifies the
        // reference moved into that operand.
        let directly_issued = end.fact.end_places.is_empty() && info.issue.is_some_and(|issue| end.fact.holder_proofs.iter().any(|proof|
          !proof.retains && proof.definition.is_some_and(|def| def.at == issue)
            && transient_place(&proof.slot) == *slot));
        let names_holder = directly_issued || self.slice_binding_title(end, slot, &mark.1, &to).is_some()
          || end.fact.exact_end_places.iter().chain(&end.fact.wording_end_places).any(|p| transient_place(p) == *slot);
        let exact = mark.2 != ReleaseRule::Alternatives && names_holder;
        // Borrowck's only ending place carries the loan here, though the
        // value may reach it through a call: a conditional arrow.
        let only_place = mark.2 != ReleaseRule::Alternatives
          && matches!(end.fact.end_places.as_slice(), [place] if transient_place(place) == *slot);
        (!to_same_column && (exact || call_return || only_place)).then_some((mark, exact))
      });
      let named = sources.next().filter(|_| sources.next().is_none() && histories.is_none());
      let joined = self.joined_argument_holder(facts, end).filter(|rap| self.column_on_release_leg(&site, rap));
      let holder = named.map(|((_, rap, _), exact)| (rap, exact)).or(joined.as_ref().map(|rap| (rap, false)));
      let from = holder.map_or(ResourceTy::Anonymous, |(rap, _)| ResourceTy::Value(rap.clone()));
      // One release per holder, lender and leg: another producer's arrow
      // from this holder to this lender on the same leg and row already
      // draws it, so this release is bound to that arrow, not drawn twice.
      if matches!(from, ResourceTy::Value(_)) {
        if let Some((_, other, _)) = templates.iter().find(|(row, event, path)| site.matches(self.preprocessed_events, path, *row, event.get_id())
          && matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
          && endpoints(event) == (&from, &to)
          // The same compiler edge: two loans returned at different points
          // of one row (a repoint between reads) keep an arrow each.
          && self.end_loans.get(&event.get_id()).is_some_and(|loans| loans.iter().any(|&loan|
            self.reference_effects.ends(loan).any(|other| other.release && other.fact.occurrence == end.fact.occurrence))))
        {
          let other = other.get_id();
          self.drawn_references.ends.entry(other).or_default().push(end);
          self.omitted_release_marks.insert(end.key(), "another producer's arrow from this holder to this lender is on this row");
          continue;
        }
      }
      if let Some((&(mark_id, ref rap, _), exact)) = named {
        self.row_layout.reacquire_holders.insert(id, (*rap.hash(), mark_id));
        let title = exact.then(|| holders.keys().find_map(|slot| self.slice_binding_title(end, slot, rap, &to))).flatten();
        if let Some(title) = title {
          self.row_layout.holder_handoff_titles.insert(mark_id, title.clone());
          self.row_layout.joined_end_titles.insert(id, (title, None));
        }
      }
      if let Some(histories) = histories {
        self.row_layout.fork_end_cases.insert(id, histories.text);
      }
      let lender_rule = if matches!(to, ResourceTy::Deref(_)) { ReleaseRule::Reborrow } else { rule };
      if let (Some((lender, into, mutable, chain, part, after)), ResourceTy::Value(to)) = (self.chain_released.get(&info.loan), &to) {
        let failing = part.is_some_and(|(lo, hi)| (lo..=hi).contains(&end.row)) || end.row > *after;
        if failing && to.hash() == lender {
          self.row_layout.chain_release_ends.insert(id, (into.clone(), *mutable, chain.clone()));
        }
      }
      self.describe_normal_release(id, info, end, &site, &to, holder, lender_rule);
      if let Some(title) = self.release_owners.projected_drops.get(&end.key()) {
        self.row_layout.dropped_field_loans.insert(id, title.clone());
      }
      let noun = if to.extract_rap().is_some_and(|rap| rap.drops_nothing()) { "value" } else { "resource" };
      let of_ref_var = matches!(&to, ResourceTy::Value(rap) if rap.is_ref());
      // A reference holder gives back the issued loan's kind (a shared
      // reborrow of a mutable loan returns it mutably through the chain);
      // a value holder (`Some(r)`) returns the kind its column was drawn
      // borrowing.
      let mutable = holder.filter(|(rap, _)| !rap.is_ref()).and_then(|(rap, _)| self.drawn_borrow_kind(rap))
        .unwrap_or(info.kind.is_exclusive());
      let event = if mutable {
        ExternalEvent::MutableDie { id, slot: id, from, to, static_lender: None,
          still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new() }
      } else {
        // Another shared loan of the same lender that is still in scope
        // keeps it borrowed: its lender dot says who (`s5 is no longer
        // borrowed by r5, but is still immutably borrowed by x5`), not
        // that the lender is free.
        let still_borrowed_by = if holder.is_some() { self.co_holders(info, end) } else { Vec::new() };
        ExternalEvent::StaticDie { id, slot: id, from, to, static_lender: None,
          still_borrowed_by, of_ref_var, exhaustion: Vec::new() }
      };
      let at = end.fact.occurrence.at;
      let assignment = self.mir_body[at.block].statements.get(at.statement_index);
      let through_holder = |local| holders.keys().any(|slot| slot.local == local && slot.projection.is_empty());
      let after_write = assignment.is_some_and(|st| {
        matches!(&st.kind, StatementKind::Assign(assign) if through_holder(assign.0.local)
          && assign.0.projection.first() == Some(&ProjectionElem::Deref))
      });
      // An unused projected copy ends at the copy itself. Its release
      // crosses intervening columns on that event row.
      let on_copy = assignment.is_some_and(|st| match &st.kind {
        StatementKind::Assign(assign) => projected_copy(assign, &holders, self.tcx),
        StatementKind::FakeRead(read) => at.statement_index.checked_sub(1).is_some_and(|index| {
          let previous = &self.mir_body[at.block].statements[index];
          matches!(&previous.kind, StatementKind::Assign(assign) if assign.0 == read.1
            && projected_copy(assign, &holders, self.tcx))
        }),
        _ => false,
      });
      let before_cleanup = call_return && holders.keys().any(|slot| slot.projection.is_empty()
        && facts.legs.followed_by_reference_cleanup(slot.local, occurrence_point(end.fact.occurrence)));
      if before_cleanup && !site.path.is_empty() {
        self.row_layout.cleanup_linked_returns.insert(id);
      }
      let before_repoint = call_return && self.reference_effects.stores.values().any(|store|
          store.row == site.row
            && store.incoming.is_some_and(|ids| ids.contains(&end.loan))
            && !store.installed.contains(&end.loan)
            && holders.contains_key(&PlaceId::new(self.tcx, store.destination))
            && crate::facts::repoints::receives_call_result(self.mir_body, store.fact.occurrence.at, end.fact.occurrence));
      if before_repoint {
        if let Some((&(mark, _, _), true)) = named {
          if let Some(title) = self.row_layout.holder_handoff_titles.get_mut(&mark) {
            if !title.ends_with('.') { title.push('.'); }
            title.push_str(&format!(" Ending the borrow doesn't move the {noun}."));
          }
        }
      }
      // On a leg, alternative releases at a call leave their common
      // holder mark on the call row. The trunk can stack the arrows.
      let shared_call_mark = call_return && !site.path.is_empty() && named.is_some_and(|((_, _, rule), _)|
        *rule == ReleaseRule::Alternatives);
      let stack = rule != ReleaseRule::ArmEntry && !after_write && !on_copy && !before_cleanup
        && !before_repoint && !shared_call_mark;
      // An unstacked release at a call's return is bound to that call's row,
      // not one of the line's stacked arrows. The SVG feed keeps such an
      // arrow only when it is marked so; otherwise a line with other arrows
      // dropped it silently (#1369: `s8 -> c8` at the last `println!`
      // before the reference cleanup). The drop is only harmless when
      // another end on the row already gives the same lender back; arm
      // releases are laid out with their arm.
      let lender_given_back_here = self.preprocessed_events.iter().any(|(row, other)| *row == site.row
        && matches!(other, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
        && other.get_id() != id && endpoints(other).1 == endpoints(&event).1);
      if !stack && ((call_return && site.path.is_empty() && !lender_given_back_here)
        || call_return && named.is_some_and(|((_, _, rule), _)| *rule == ReleaseRule::Alternatives))
      {
        self.row_layout.unstacked_call_returns.insert(id);
      }
      self.insert_release(site, event, vec![end], stack);
    }
  }

  fn describe_normal_release(
    &mut self, id: usize, loan: &LoanInfo, end: Boundary<'a>, site: &Site, to: &ResourceTy,
    holder: Option<(&ResourceAccessPoint, bool)>, rule: ReleaseRule,
  ) {
    let Some(kind) = loan_kind_word(loan) else { return };
    let caller_back = matches!(to, ResourceTy::Deref(rap) if loan.source == crate::facts::schema::LoanSource::Caller && rap.ref_local() == loan.lender_local)
      .then(|| format!("what {} points to", styled_name_html(to.extract_rap().map_or("", |rap| rap.name()))));
    let place = if caller_back.is_some() { caller_back } else if rule == ReleaseRule::Reborrow {
      self.fork_lender(loan).or_else(|| {
        let rap = to.extract_rap()?;
        let place = super::owner::borrowed_place(self.tcx, self.mir_body, self.bwf, loan)?;
        if place.projection.iter().all(|p| matches!(p, ProjectionElem::Deref | ProjectionElem::Field(..)))
          && place.projection.iter().any(|p| matches!(p, ProjectionElem::Field(..)))
        {
          return Some(styled_name_html(&loan.lender));
        }
        (rap.ref_local() == Some(place.local) && place.projection.as_slice() == [ProjectionElem::Deref])
          .then(|| format!("what {} points to", styled_name_html(rap.name())))
      })
    } else {
      self.fork_lender(loan)
    };
    if let Some(place) = place {
      // "resource" only for a lender whose type needs drop (a `String`),
      // "value" otherwise; a lender behind a reference (`*s`) is a value.
      let noun = match to {
        ResourceTy::Value(rap) if !rap.drops_nothing() => "resource",
        ResourceTy::Value(_) => "value",
        _ if matches!(self.release_owners.get(loan.loan),
            super::Owner::Releases(ReleaseClass::Repoint | ReleaseClass::OuterReference(OuterLender::Projected)
            | ReleaseClass::NamedHolder(OuterLender::Projected)))
          && to.extract_rap().is_some_and(|rap| !rap.drops_nothing()) => "resource",
        _ => "value",
      };
      let conditional = |rap: &ResourceAccessPoint| {
        if rap.is_ref() && !rap.is_mutref() && kind == "mutable" {
          let name = styled_name_html(rap.name());
          format!("If {name}'s shared reference keeps the earlier mutable borrow of {place} live, that borrow ends here. It no longer restricts access to {place}")
        } else {
          conditional_loan_end(rap.name(), &place, kind)
        }
      };
      let title = holder.map_or_else(
        || super::cases::release_title(None, &place, kind),
        |(rap, exact)| if exact {
          super::cases::exact_call_title(&styled_name_html(rap.name()), &place, kind, noun)
        } else {
          format!("{}. Ending the borrow doesn't move the {noun}", conditional(rap))
        },
      );
      if let Some(&(_, mark)) = self.row_layout.reacquire_holders.get(&id) {
        self.row_layout.holder_handoff_titles.entry(mark).and_modify(|existing| {
          if rule != ReleaseRule::Reborrow {
            let clause = holder.filter(|(_, exact)| !exact).map_or_else(
              || super::cases::release_title(None, &place, kind),
              |(rap, _)| conditional(rap));
            if !existing.contains(&clause) && (holder.is_some_and(|(_, exact)| !exact)
              || !existing.contains("no longer restricts access")) {
              if !existing.ends_with('.') { existing.push('.'); }
              existing.push(' ');
              existing.push_str(&clause);
            }
          }
        });
      }
      self.row_layout.fork_arrow_titles.insert(id, title);
    }
    if let (Some(&(branch, arm)), Some(place), Some(lender)) =
      (site.path.last(), &end.fact.fieldless_operand, to.extract_rap())
    {
      let local = Local::from_usize(place.local);
      if let Some(data) = self.raps.place(local, &place.name) {
        if self.body_facts.is_some_and(|facts| facts.usable_after_release.contains(&end.key())) {
          self.row_layout.fieldless_lenders.insert((branch, arm, *lender.hash()), *data.rap.hash());
        }
      }
    }
  }

  fn holder_title(&self, facts: &BodyFacts, slot: &PlaceId, rap: &ResourceAccessPoint, ends: &[Boundary<'_>]) -> String {
    let name = styled_name_html(rap.name());
    let end = ends[0];
    let kind_of = |id| facts.loans.iter().find(|l| l.loan == id).and_then(loan_kind_word);
    let kind = kind_of(end.loan).filter(|kind| ends.iter().all(|end| kind_of(end.loan) == Some(*kind)));
    if ends.len() > 1 && ends.iter().any(|end| end.release) {
      return match kind {
        Some("shared") if rap.is_ref() && ends.iter().all(|end| end.release) => format!("{name}'s immutable borrow ends"),
        Some(kind) if rap.is_ref() && ends.iter().all(|end| end.release) => format!("{name}'s {kind} borrow ends"),
        _ => format!("{name} stops using its reference here."),
      };
    }
    // A caller loan of a reference parameter whose lifetime the signature
    // ties to the result (`fn f<'a>(x: &'a T, ..) -> &'a T`, or an elided
    // `&self`) never ends in this body: the caller keeps it borrowed while
    // it uses the result, on every path. The parameter only stops being
    // used here.
    let tied = || facts.loans.iter().any(|loan| loan.loan == end.loan && loan.source == crate::facts::schema::LoanSource::Caller)
      && self.slot_tied_to_result(slot);
    if end.release && rap.is_ref() && ends.len() == 1 && tied() {
      let value = if rap.is_mutref() { "its mutable reference" } else { "its shared reference" };
      return format!("{name} stops using {value}. The borrow remains live at this point.");
    }
    if end.release {
      match kind {
        Some("shared") if rap.is_ref() => format!("{name}'s immutable borrow ends"),
        Some("mutable") if rap.is_ref() && !rap.is_mutref() =>
          format!("{name} stops using its shared reference. The original mutable borrow ends here."),
        Some(kind) if rap.is_ref() => format!("{name}'s {kind} borrow ends"),
        _ => format!("The borrow carried by {name} ends here."),
      }
    } else {
      let continuing = end.fact.continuing_places.as_slice();
      let at = end.fact.occurrence.at;
      let moved_to = self.mir_body[at.block].statements.get(at.statement_index).and_then(|st| {
        let StatementKind::Assign(assign) = &st.kind else { return None };
        let Rvalue::Use(Operand::Move(src)) = assign.1 else { return None };
        (rap.is_mutref() && PlaceId::new(self.tcx, src) == *slot).then(|| {
          continuing.iter().find(|place| place.matches(self.tcx, assign.0))
        }).flatten()
      });
      if let Some(dest) = moved_to.filter(|_| ends.len() == 1) {
        return format!("The mutable reference moves into {} and the loan continues there", styled_name_html(&dest.name));
      }
      // For alternative reaching loans, name only holders that continue
      // on every alternative. Use the displayed place's compiler identity.
      let holders: Vec<_> = continuing.iter()
        .filter(|place| ends.iter().all(|end| end.fact.continuing_places.contains(place)))
        .filter_map(|place| self.release_holder(facts, &transient_place(place), place))
        .map(|holder| styled_name_html(holder.name()))
        .collect();
      let loan = facts.loans.iter().find(|loan| loan.loan == end.loan);
      let remains = match (kind, loan.filter(|_| ends.len() == 1).and_then(|loan| self.fork_lender(loan))) {
        (Some(kind), Some(place)) => format!("The {kind} borrow of {place} remains live."),
        _ if holders.is_empty() => "The borrow remains live at this point.".to_owned(),
        _ => String::new(),
      };
      // D2: only the single lifetime of a variable that since got
      // another reference keeps the loan; it ends at that variable's last use.
      let region = loan.filter(|_| ends.len() == 1)
        .and_then(|loan| Some((loan, loan.region_holder.as_ref().filter(|holder| Some(holder.local) != rap.ref_local())?)));
      let continuing = match holders.as_slice() {
        [] if region.is_some() => {
          let (loan, holder) = region.unwrap();
          let lender = self.fork_lender(loan).unwrap_or_else(|| styled_name_html(&loan.lender));
          format!("{lender} stays borrowed until {}'s last use.", styled_name_html(loan.place_wording(holder).unwrap_or("the reference binding")))
        }
        [] => remains,
        [holder] => format!("{remains} {holder} still keeps the borrow live.").trim_start().to_owned(),
        [rest @ .., last] => format!("{remains} {} and {last} still keep the borrow live.", rest.join(", ")).trim_start().to_owned(),
      };
      let value = if rap.is_mutref() { "its mutable reference" }
        else if rap.is_ref() && kind == Some("mutable") { "its shared reference made from a mutable borrow" }
        else if rap.is_ref() { "its shared reference" }
        else { "the value carrying this borrow" };
      format!("{name} stops using {value}. {continuing}")
    }
  }

  /// Whether `slot` is a reference parameter of this fn whose outer
  /// lifetime appears in the return type (directly, as `&'a T`, or through
  /// an elided `&self`).
  fn slot_tied_to_result(&self, slot: &PlaceId) -> bool {
    use rustc_middle::ty;
    let owner = self.mir_body.source.def_id();
    if !slot.projection.is_empty() || !matches!(self.tcx.def_kind(owner), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn) {
      return false;
    }
    let sig = self.tcx.liberate_late_bound_regions(owner, self.tcx.fn_sig(owner).instantiate_identity().skip_norm_wip());
    let Some(input) = slot.local.as_usize().checked_sub(1).and_then(|index| sig.inputs().get(index)) else { return false };
    let ty::Ref(region, ..) = input.kind() else { return false };
    sig.output().walk().any(|arg| arg.as_region() == Some(*region))
  }

  /// The holders of the other shared loans of `info`'s lender that are in
  /// scope across `end`: issued on every path before it, and ending on a
  /// path after it (before any re-issue). Reborrows of this loan and loans
  /// it was made through carry the same restriction and are not others.
  fn co_holders(&self, info: &LoanInfo, end: Boundary<'_>) -> Vec<String> {
    let body = self.mir_body;
    let (Some(facts), Some(lender), crate::facts::schema::FactBorrowKind::Shared) = (self.body_facts, info.lender_local, info.kind) else { return Vec::new() };
    let at = end.fact.occurrence.at;
    let mut names = Vec::new();
    for other in facts.loans.iter().filter(|other| other.loan != info.loan && other.kind == crate::facts::schema::FactBorrowKind::Shared
      && other.lender_local == Some(lender) && other.lender == info.lender
      && !other.made_through.contains(&info.loan) && !info.made_through.contains(&other.loan))
    {
      let Some(issue) = other.issue.filter(|&issue| super::dominates(body, issue, at) && issue != at) else { continue };
      let ends: Vec<_> = self.reference_effects.ends(other.loan).filter(|other_end| other_end.release).collect();
      if ends.iter().any(|other_end| other_end.fact.occurrence == end.fact.occurrence
        || super::dominates(body, other_end.fact.occurrence.at, at)) { continue; }
      let from = end.fact.occurrence.successor.unwrap_or(at);
      if !ends.iter().any(|other_end| reaches_without(body, from, other_end.fact.occurrence.at, issue)) {
        continue;
      }
      let Some(name) = other.direct_holder.as_ref().or(other.holders.first()) else { continue };
      if let Some(label) = other.place_wording(name) {
        if !names.iter().any(|n| n == label) { names.push(label.to_owned()); }
      }
    }
    names
  }

  /// The kind of borrow the drawing gave this holder column (its borrow
  /// arrows into it), when all of them agree: `true` for mutable. A
  /// give-back from the holder has that kind, so a column ends a borrow of
  /// the kind it started.
  fn drawn_borrow_kind(&self, rap: &ResourceAccessPoint) -> Option<bool> {
    fn walk(events: &[(usize, ExternalEvent)], rap: &ResourceAccessPoint, kinds: &mut (bool, bool)) {
      for (_, event) in events {
        match event {
          ExternalEvent::StaticBorrow { to: ResourceTy::Value(to), .. } if to == rap => kinds.0 = true,
          ExternalEvent::MutableBorrow { to: ResourceTy::Value(to), .. } if to == rap => kinds.1 = true,
          ExternalEvent::Branch { branches, .. } => for branch in branches { walk(&branch.e_data, rap, kinds) },
          _ => {}
        }
      }
    }
    let mut kinds = (false, false);
    walk(self.preprocessed_events, rap, &mut kinds);
    match kinds { (true, false) => Some(false), (false, true) => Some(true), _ => None }
  }

  /// A hold end where the statement moves the value enclosing the holder
  /// (`o.inner = other;` stops `other.r`) is drawn by the move itself: the
  /// field's reference moves with its parent and the loan continues there.
  /// So is a hold end where an aggregate takes the holder itself
  /// (`let k = [a, b];` moves `a` into `k`).
  fn moves_enclosing_value(&self, slot: &PlaceId, occurrence: crate::facts::Occurrence) -> bool {
    let at = occurrence.at;
    let Some(StatementKind::Assign(assign)) = self.mir_body[at.block].statements.get(at.statement_index).map(|st| &st.kind)
      else { return false };
    // A move of the holder itself into a named place keeps its own mark,
    // which says where the loan continues; one into a MIR temporary that
    // builds a value (`[a, b]`, a call argument) is shown by the move.
    let unnamed = self.body_facts.is_some_and(|facts| !facts.bindings.locals.contains_key(&assign.0.local));
    let (operands, whole): (Vec<_>, _) = match &assign.1 {
      Rvalue::Use(operand) => (vec![operand], unnamed),
      Rvalue::Aggregate(_, operands) => (operands.iter().collect(), true),
      _ => return false,
    };
    operands.into_iter().any(|operand| {
      let Operand::Move(src) = operand else { return false };
      let src = PlaceId::new(self.tcx, *src);
      src.local == slot.local && slot.projection.starts_with(&src.projection)
        && (src.projection.len() < slot.projection.len() || whole)
    })
  }

  pub(super) fn insert_release(&mut self, site: Site, event: ExternalEvent, ends: Vec<Boundary<'a>>, stack: bool) {
    if self.event_touches_skipped(&event) { return; }
    let id = event.get_id();
    self.row_layout.record_arm_point(id, ends[0].fact);
    let loans: Vec<_> = ends.iter().map(|end| end.loan).collect();
    // A field's hold that ends on the edge skipping a one-armed `if` has
    // its own explanation there (`skipped_holds`): the enclosing value can
    // keep the loan live until its last use.
    let skipped = ends.iter().all(|end| !end.release) && matches!(&event,
      ExternalEvent::RefDie { from: ResourceTy::Value(rap), .. } if rap.is_member()
        && crate::expr_visitor::place_skipped_hold(self.preprocessed_events, rap, &loans, &event));
    if skipped {
      // The skipped-hold explanation is this dot's text.
      self.row_layout.holder_handoff_titles.remove(&id);
    }
    self.end_loans.insert(id, loans);
    self.drawn_references.ends.insert(id, ends);
    if !skipped {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }
}

/// The drawing already moves this column on the row (`other.r` moved
/// with `other`), which shows where its hold stops.
fn moves_column(events: &[(usize, ExternalEvent)], row: usize, rap: &ResourceAccessPoint) -> bool {
  events.iter().any(|(line, event)| match event {
    ExternalEvent::Move { from, to, .. } => *line == row
      && [from, to].into_iter().any(|end| matches!(end, ResourceTy::Value(column) if column == rap)),
    ExternalEvent::Branch { branches, .. } => branches.iter().any(|branch| moves_column(&branch.e_data, row, rap)),
    _ => false,
  })
}

fn transient_place(place: &EndPlace) -> PlaceId {
  PlaceId { local: Local::from_usize(place.local), projection: place.projection.clone() }
}

fn projected_copy<'tcx>(
  assign: &(rustc_middle::mir::Place<'tcx>, Rvalue<'tcx>),
  holders: &BTreeMap<PlaceId, (HolderEvidence, ResourceAccessPoint)>,
  tcx: rustc_middle::ty::TyCtxt<'tcx>,
) -> bool {
  matches!(assign.1, Rvalue::Use(Operand::Copy(src)) if !src.projection.is_empty())
    && holders.contains_key(&PlaceId::new(tcx, assign.0))
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;

impl ExprVisitor<'_, '_> {
  /// Audit placed release endpoints against compiler occurrences, including
  /// boundaries still handled by the other drawing passes.
  pub(crate) fn audit_release_coverage(&self) {
    if std::env::var_os("RV3_RELEASE_CENSUS").is_none() { return; }
    let Some(facts) = self.body_facts else { return };
    for (loan, owner) in self.release_owners.iter() {
      match self.release_owners.rejection(loan) {
        Some(reason) => eprintln!("RV3_RELEASE_OWNER\t{}\t{loan}\t{owner:?}\t{reason:?}", facts.func),
        None => eprintln!("RV3_RELEASE_OWNER\t{}\t{loan}\t{owner:?}", facts.func),
      }
    }
    let leg_boundaries: BTreeSet<_> = facts.legs.samples.iter().filter(|sample| !sample.leg.is_empty()
      || matches!(sample.boundary, crate::facts::legs::Boundary::Join(_)))
      .map(|sample| sample.output).collect();
    let mut events = Vec::new();
    super::templates_in(self.preprocessed_events, &mut Vec::new(), None, &mut events);
    // Holder marks are counted per holder column: coexisting holders that
    // all stop on one edge each have one mark; a second mark for the same
    // holder is a duplicate.
    let mut marks = BTreeMap::<(usize, Occurrence), (BTreeMap<u64, usize>, usize)>::new();
    for (_, event, _) in events {
      let id = event.get_id();
      let Some(ends) = self.drawn_references.ends.get(&id) else { continue };
      let (from, to) = super::endpoints(&event);
      let arrow = matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. });
      for end in ends {
        if self.row_layout.arm_end_occurrences.get(&id) != Some(&end.fact.occurrence) {
          continue;
        }
        let (holder, lender) = marks.entry(end.key()).or_default();
        if from.extract_rap().is_some() && !matches!(from, ResourceTy::Index(..))
          && !self.row_layout.reacquire_holders.contains_key(&id)
          && !self.row_layout.lender_only_field_releases.contains(&id)
        {
          *holder.entry(*from.extract_rap().expect("checked above").hash()).or_default() += 1;
        }
        if arrow && to.extract_rap().is_some() {
          *lender += 1;
        }
      }
    }
    let mut audited = BTreeSet::new();
    for (row, fact) in facts.rows.iter().flat_map(|row| row.facts.iter().map(move |ev| (row.line, ev)))
      .chain(facts.inline_holder_ends.iter().map(|(row, ev)| (*row, ev)))
    {
      let (loan, release) = match fact.fact {
        Fact::BorrowEnd { loan, .. } => (loan, true),
        Fact::HoldEnd { loan, .. } => (loan, false),
        _ => continue,
      };
      if fact.drop_route != DropRoute::Normal || fact.occurrence.exit.is_some() { continue; }
      if !audited.insert((loan, fact.occurrence, release)) { continue; }
      let occurrence = fact.occurrence;
      let point = occurrence_point(occurrence);
      let leg = leg_boundaries.contains(&point) || facts.entered(occurrence.at, occurrence.successor).is_some()
        || !crate::facts::location_arms(self.tcx, self.mir_body, facts, fact.display_location).is_empty();
      let (holders, lenders) = marks.get(&(loan, fact.occurrence))
        .map(|(holders, lenders)| (holders.values().copied().max().unwrap_or(0), *lenders)).unwrap_or_default();
      let boundary = Boundary { loan, fact, row, release };
      let holder_candidates = self.release_holders(facts, boundary);
      let checked_only = occurrence.at == self.mir_body.terminator_loc(occurrence.at.block)
        && matches!(self.mir_body[occurrence.at.block].terminator().kind, TerminatorKind::SwitchInt { .. })
        && occurrence.successor.is_some_and(|to| !facts.legs.executes_edge(occurrence.at, to));
      let omitted = self.omitted_release_marks.get(&(loan, fact.occurrence)).copied();
      let holder_reason = match holders {
        0 if omitted.is_some() => omitted.unwrap_or_default(),
        0 if folded_into_call(self.mir_body, facts, boundary, &self.reference_effects.ends(loan).collect::<Vec<_>>()) =>
          "the holder mark is combined with its call return",
        0 if self.folded_into_reborrow(facts, boundary) => "the reborrow mark shows the change to the parent",
        0 if self.release_owners.projected_drops.contains_key(&boundary.key()) => "the field was dropped",
        0 if fact.end_places.iter().any(|place| self.writes_back_holder(boundary, &transient_place(place))) =>
          "the same reference is written back",
        0 if holder_candidates.is_empty() => "no displayed ending MIR place",
        0 if checked_only => "switch successor is checked only",
        0 if holder_candidates.len() > 1 => "several candidate ending MIR places",
        0 => "a displayed holder lacks an occurrence-bound mark",
        1 => "",
        _ => "several bound holder marks",
      };
      let lender_reason = match (release, lenders) {
        (false, 0) | (true, 1) => "",
        (true, 0) if checked_only => "switch successor is checked only",
        (true, 0) if matches!(omitted, Some("the reborrow ends with its lender reference; its parent loan continues"
          | "another producer's arrow from this holder to this lender is on this row")) => omitted.unwrap_or_default(),
        (false, _) => "a HoldEnd must leave the lender unmarked",
        (true, 0) => {
          let lender = facts.loans.iter().find(|info| info.loan == loan)
            .and_then(|info| self.release_lender(facts, info));
          match lender {
            Some(ResourceTy::Caller) => "the caller has no column in this body",
            Some(_) => "a displayed lender lacks an occurrence-bound mark",
            None => "no displayed lender for the issued MIR place",
          }
        }
        (true, _) => "several bound lender marks",
      };
      let owner = self.release_owners.get(loan);
      eprintln!("RV3_RELEASE\t{}\t{row}\t{loan}\t{owner:?}\t{leg}\t{release}\t{}\t{holders}\t{lenders}\t{}\t{holder_reason}\t{lender_reason}",
        facts.func, serde_json::to_string(&fact.occurrence).expect("occurrence serializes"),
        serde_json::to_string(&fact.end_places).expect("places serialize"));
    }
  }
}

/// Whether `to` can run after `from` without passing `avoid` (a loan's
/// issue: reaching it again starts a new loan).
fn reaches_without(body: &rustc_middle::mir::Body<'_>, from: rustc_middle::mir::Location,
  to: rustc_middle::mir::Location, avoid: rustc_middle::mir::Location) -> bool {
  let blocks_avoid = |block, start: usize, end: Option<usize>|
    avoid.block == block && avoid.statement_index >= start && end.is_none_or(|end| avoid.statement_index < end);
  if from.block == to.block && from.statement_index <= to.statement_index {
    return !blocks_avoid(from.block, from.statement_index, Some(to.statement_index));
  }
  if blocks_avoid(from.block, from.statement_index, None) { return false; }
  let mut seen = BTreeSet::new();
  let mut work: Vec<_> = body[from.block].terminator().successors().collect();
  while let Some(block) = work.pop() {
    if !seen.insert(block) { continue; }
    if block == to.block { return !blocks_avoid(block, 0, Some(to.statement_index)); }
    if blocks_avoid(block, 0, None) { continue; }
    work.extend(body[block].terminator().successors());
  }
  false
}
