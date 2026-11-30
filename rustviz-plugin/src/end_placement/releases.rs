//! Compile normal-fork release facts into drawing marks.
use super::{branch_at, events_at, insert, Boundary, Site};
use crate::expr_visitor::ExprVisitor;
use crate::facts::{BodyFacts, DropRoute, EndPlace, Fact, LoanInfo, Occurrence, SwitchEdge, TransientPlace};
use crate::svg_generator::data::{ExternalEvent, ResourceAccessPoint, ResourceTy};
use crate::svg_generator::hover_messages::{loan_kind_word, styled_name_html};
use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReleaseRule {
  /// A release on an arm needs both affected columns on that leg.
  /// `if b { read(r); } else { use_owner(x); }`
  Leg,
  /// The switch's selected successor owns its entry release.
  /// `if b { read(r); } else { x.clear(); }`
  ArmEntry,
  /// An effect within an arm keeps the row of the MIR occurrence.
  /// `if b { read(r); r = &y; read(r); }`
  InArm,
  /// An arm-issued loan is placed only on its compiler-proven ending edges.
  /// `if b { let r = &mut x; write(r); }`
  ArmLoan,
  /// A transferred loan ends through its proven reaching holder.
  /// `if b { let q = r; drop(q); }` with `r: &mut String`.
  Handoff,
  /// Reaching definitions share one mark on the holder's slot and edge.
  /// `let r = if b { &x } else { &y }; if c { read(r); }`
  Alternatives,
  /// A borrow of a referent releases the affected reference column.
  /// `let q = &mut *m; if b { write(q); } use_ref(m);`
  Reborrow,
  /// A holder stops while other holders keep the same loan active.
  /// `let r = &x; let copy = r; read(r); read(copy);`
  HoldEnd,
}

pub(crate) struct ReleasePlan<'a> {
  pub(crate) loans: BTreeSet<usize>,
  pub(crate) fieldless: BTreeSet<(usize, SwitchEdge)>,
  releases: Vec<Release<'a>>,
}

struct Release<'a> {
  end: Boundary<'a>,
  site: Site,
  rule: ReleaseRule,
  holders: BTreeMap<TransientPlace, (HolderEvidence, ResourceAccessPoint)>,
  lender: Option<ResourceTy>,
}

type HolderKey = (TransientPlace, Occurrence);
type HolderMarks = BTreeMap<HolderKey, (usize, ResourceAccessPoint, ReleaseRule)>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum HolderEvidence {
  Caller,
  Reaching,
  Ending,
  Wording,
  Installed,
}

impl Release<'_> {
  fn adds_leg_effect(&self) -> Option<ReleaseRule> {
    (!self.site.path.is_empty() && !self.holders.is_empty()).then_some(ReleaseRule::Leg)
  }
}

impl<'a> ExprVisitor<'a, '_> {
  /// A destructor can release an old field's loan on either an explicit
  /// drop or the replacement drop. The old slot is gone at both edges.
  pub(crate) fn plan_projected_drop_releases(
    &mut self, lhs: rustc_span::Span, holder: &ResourceTy, lender: &ResourceTy,
  ) -> bool {
    let Some(facts) = self.body_facts else { return false };
    let ResourceTy::Value(field) = holder else { return false };
    let Some(slot) = reference_slot(facts, field).filter(|slot| !slot.projection.is_empty())
      else { return false };
    let Some(effects) = self.effects.get(&lhs.with_parent(None)) else { return false };
    let mut drops = effects.iter().filter_map(|&(_, ev)| {
      let Fact::Drop { ref path, at_reassign: true, how, .. } = ev.fact else { return None };
      if ev.place_local != Some(slot.local) { return None; }
      Some((ev, path, how == "drops_if_init", facts.reassign_drop_loans.get(&ev.location)?))
    });
    let Some((drop, parent, flag, loans)) = drops.next()
      .filter(|(drop, ..)| drops.all(|(other, ..)| drop.occurrence == other.occurrence))
      else { return false };
    let is_field = |place: &EndPlace| transient_place(place) == slot;
    let mut matches = facts.loans.iter().filter(|loan| loans.contains(&loan.loan)
      && self.release_lender(facts, loan).as_ref() == Some(lender)
      && self.reference_effects.ends(loan.loan).any(|end| end.release
        && end.fact.location == drop.location && end.fact.end_places.iter().any(is_field)));
    let Some(loan) = matches.next().filter(|_| matches.next().is_none()) else { return false };
    let mut releases = BTreeMap::new();
    for end in self.reference_effects.ends(loan.loan).filter(|end| end.release) {
      let fact = end.fact;
      if fact.drop_route != DropRoute::Normal || fact.occurrence.exit.is_some() { return false; }
      let replacement = if fact.location == drop.location && fact.end_places.iter().any(is_field) {
        Some(flag)
      } else if facts.explicit_drop_ends.get(&(fact.location, loan.loan)).is_some_and(|fields|
        fields.iter().any(is_field))
      {
        None
      } else {
        return false;
      };
      releases.insert(end.key(), crate::event_order::DroppedFieldLoan {
        field: field.name().clone(), holder: parent.clone(), replacement,
      });
    }
    if !releases.values().any(|end| end.replacement.is_none()) { return false; }
    self.repoint_releases.insert(loan.loan);
    self.projected_drop_releases.extend(releases);
    true
  }

  pub(crate) fn plan_repoint_releases(&mut self, lhs: rustc_span::Span, assignment: rustc_span::Span,
    local: Local,
  ) -> bool {
    let Some(facts) = self.body_facts else { return false };
    let Some(store) = self.reference_effects.assignment(lhs, assignment)
      .filter(|store| store.destination.as_local() == Some(local)) else { return false };
    let Some(incoming) = store.incoming.filter(|loans| !loans.is_empty()) else { return false };
    let replaced: Vec<_> = incoming.iter().copied().filter(|loan| !store.installed.contains(loan)).collect();
    // These ends have no exit or iterator producer. A store reached with
    // an unknown reference value cannot identify its old loan.
    if !replaced.iter().all(|&id| self.reference_effects.ends(id).all(|end|
      end.fact.drop_route == DropRoute::Normal && end.fact.occurrence.exit.is_none()
    ) && !facts.iterators.iter().any(|iter| iter.loans.contains(&id))
      && !self.stored_borrows.iter().any(|stored| stored.loans.contains(&id))
      && !self.drawn_references.ends.values().flatten().any(|end| end.loan == id))
    {
      return false;
    }
    self.repoint_releases.extend(replaced);
    true
  }

  pub(crate) fn plan_normal_releases(&self) -> ReleasePlan<'a> {
    let mut plan = ReleasePlan {
      loans: BTreeSet::new(), fieldless: BTreeSet::new(), releases: Vec::new(),
    };
    let Some(facts) = self.body_facts else { return plan };
    let switches = self.branch_switches();
    let represented: BTreeSet<_> = self.drawn_references.ends.values()
      .flatten().map(|end| end.loan).collect();
    let stored: BTreeSet<_> = self.stored_borrows.iter().flat_map(|b| b.loans.iter().copied()).collect();

    for loan in &facts.loans {
      let repointed = self.repoint_releases.contains(&loan.loan);
      if !repointed && (switches.is_empty() || represented.contains(&loan.loan) || stored.contains(&loan.loan)
        || facts.iterators.iter().any(|iter| iter.loans.contains(&loan.loan))
      ) {
        // Calls, overwrites and iterators that already have an occurrence
        // binding use their own emitters.
        continue;
      }
      let ends: Vec<_> = self.reference_effects.ends(loan.loan).collect();
      if ends.iter().any(|end| end.fact.drop_route != DropRoute::Normal || end.fact.occurrence.exit.is_some()) {
        // The existing exit path also needs the legacy source of its
        // marks. Preserve it until it consumes occurrence records.
        continue;
      }
      let lender = self.release_lender(facts, loan);
      let mut releases = Vec::new();
      for end in ends {
        let to_line = match end.fact.fact {
          Fact::BorrowEnd { to_line, .. } | Fact::HoldEnd { to_line, .. } => to_line,
          _ => unreachable!("reference effects contain only release boundaries"),
        };
        let (mut site, entry) = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
        let occurrence = end.fact.occurrence;
        if !entry && occurrence.at == self.mir_body.terminator_loc(occurrence.at.block)
          && matches!(self.mir_body[occurrence.at.block].terminator().kind, TerminatorKind::SwitchInt { .. })
        {
          // The switch has no corresponding drawn successor.
          continue;
        }
        if entry {
          if let Some(&(branch, arm)) = site.path.last() {
            if let Some((_, ExternalEvent::Branch { branch_type, .. })) =
              branch_at(self.preprocessed_events, branch, &mut Vec::new())
            {
              site.row = branch_type.get_start_end(arm).0;
            }
          }
          site.before = events_at(self.preprocessed_events, &site.path)
            .and_then(|events| events.first().map(|(_, event)| event.get_id()));
        }
        let holders = if self.projected_drop_releases.contains_key(&end.key()) { BTreeMap::new() }
          else { self.release_holders(facts, end).into_iter()
            .filter(|(_, (_, rap))| self.column_on_release_leg(&site, rap)).collect() };
        let lender = lender.clone().filter(|to| to.extract_rap().is_none_or(|rap|
          self.column_on_release_leg(&site, rap) && self.release_endpoint_in_scope(facts, end, rap)));
        releases.push(Release {
          site, end, holders, lender,
          rule: if entry { ReleaseRule::ArmEntry } else if !loan.issuance_path.is_empty() {
            ReleaseRule::ArmLoan
          } else { ReleaseRule::InArm },
        });
      }
      if !repointed && !releases.iter().any(|r| r.adds_leg_effect() == Some(ReleaseRule::Leg)) {
        // Straight-line ends and unpictured argument temporaries already
        // have their own presentation. B6 placed outer-holder ends.
        continue;
      }
      plan.loans.insert(loan.loan);
      for release in &releases {
        if release.rule != ReleaseRule::ArmEntry || release.end.fact.fieldless_operand.is_none() { continue; }
        let occurrence = release.end.fact.occurrence;
        if let Some(to) = occurrence.successor {
          plan.fieldless.insert((loan.loan, SwitchEdge { switch: occurrence.at, successor: to.block }));
        }
      }
      plan.releases.extend(releases);
    }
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

  fn release_endpoint_in_scope(&self, facts: &BodyFacts, end: Boundary<'_>, rap: &ResourceAccessPoint) -> bool {
    let Some(local) = rap.scope_local() else { return true };
    let point = crate::facts::SegmentPoint::Before(end.fact.occurrence.at);
    facts.segment_points.get(&point).or_else(|| facts.row_plan_points.get(&point))
      .is_none_or(|state| state.locals.get(rap.name()) == Some(&Some(local)))
  }

  fn slice_binding_title(&self, end: Boundary<'_>, slot: &TransientPlace, holder: &ResourceAccessPoint,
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
    -> BTreeMap<TransientPlace, (HolderEvidence, ResourceAccessPoint)>
  {
    let edge = end.fact;
    let at = edge.occurrence.at;
    let installed = self.mir_body[at.block].statements.get(at.statement_index)
      .and_then(|stmt| match &stmt.kind {
        StatementKind::Assign(assign) => Some(assign.0),
        _ => None,
      });
    edge.caller_slot.iter().map(|p| (p, HolderEvidence::Caller))
      .chain(edge.holder_proofs.iter().filter(|proof| !proof.retains).map(|proof| (&proof.slot, HolderEvidence::Reaching)))
      .chain(edge.end_places.iter().map(|place| {
        let receives = end.release && installed.is_some_and(|dest| place.matches(self.tcx, dest));
        (place, if receives { HolderEvidence::Installed }
          else if edge.wording_end_places.contains(place) { HolderEvidence::Wording }
          else { HolderEvidence::Ending })
      }))
      .filter(|(place, _)| edge.fieldless_operand.as_ref() != Some(*place))
      .filter_map(|(place, evidence)| {
        let slot = transient_place(place);
        let rap = self.release_holder(facts, &slot, place)?;
        if rap.is_fn() || rap.is_temporary() || !rap.is_ref() && !rap.holds_borrow() { return None; }
        Some((slot, (evidence, rap.clone())))
      }).collect()
  }

  fn release_holder(&self, facts: &BodyFacts, slot: &TransientPlace, place: &EndPlace) -> Option<&ResourceAccessPoint> {
    if !slot.projection.is_empty() {
      let places = facts.projected_columns.get(&(slot.local, place.name.clone()))?;
      if places.contains(slot) {
        return Some(&self.raps.place(slot.local, &place.name)?.rap);
      }
      return None;
    }
    let column = facts.bindings.locals.get(&slot.local)?;
    Some(&self.raps.place(slot.local, column)?.rap)
  }

  fn release_lender(&self, facts: &BodyFacts, loan: &LoanInfo) -> Option<ResourceTy> {
    if loan.source == "caller" {
      return Some(ResourceTy::Caller);
    }
    let local = loan.lender_local?;
    let borrowed = self.bwf.borrow_set.location_map().get_index(loan.loan)
      .map(|(_, borrow)| borrow.borrowed_place())
      .filter(|place| place.local == local)
      .or_else(|| {
        let issue = loan.issue?;
        let st = self.mir_body[issue.block].statements.get(issue.statement_index)?;
        let rustc_middle::mir::StatementKind::Assign(assign) = &st.kind else { return None };
        let rustc_middle::mir::Rvalue::Ref(_, _, place) = assign.1 else { return None };
        let place = crate::facts::resolve_temp_deref(self.tcx, self.mir_body, place);
        (place.local == local).then_some(place)
      });
    if let Some(slot) = borrowed.map(|place| TransientPlace::new(self.tcx, place)) {
      let mut projected = facts.projected_columns.iter().filter(|((root, _), _)| *root == local)
        .flat_map(|((_, column), places)| places.iter().filter_map(|place| {
          let suffix = slot.projection.strip_prefix(place.projection.as_slice())?;
          let rap = &self.raps.place(local, column)?.rap;
          let to = match suffix {
            [] => ResourceTy::Value(rap.clone()),
            [crate::facts::EndProjection::Deref, ..] if rap.is_ref() => ResourceTy::Deref(rap.clone()),
            _ => return None,
          };
          Some((place.projection.len(), to))
        })).collect::<Vec<_>>();
      projected.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
      if let Some((_, to)) = projected.first().filter(|(len, _)| projected.get(1).is_none_or(|(next, _)| next != len)) {
        return Some(to.clone());
      }
    }
    let name = facts.bindings.locals.get(&local)?;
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

  pub(crate) fn emit_normal_releases(&mut self, mut plan: ReleasePlan<'a>) {
    let Some(facts) = self.body_facts else { return };
    // One occurrence can have several candidate slots, including the
    // original caller slot of a transferred reference. Prefer the compiler
    // evidence for the value ending on this edge. If it names several
    // equally strong slots, the lender endpoint can still be drawn.
    let mut candidates = BTreeMap::<_, (HolderEvidence, BTreeSet<&TransientPlace>)>::new();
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
    let selected: BTreeMap<_, _> = candidates.into_iter().filter_map(|(key, (_, slots))| {
      let mut slots = slots.into_iter();
      let slot = slots.next()?;
      slots.next().is_none().then(|| (key, slot.clone()))
    }).collect();
    for release in &mut plan.releases {
      release.holders.retain(|slot, _| selected.get(&release.end.key()) == Some(slot));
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

    let mut marks = HolderMarks::new();
    for ((slot, occurrence), (site, rap, ends)) in holders {
      let rule = if ends.len() > 1 { ReleaseRule::Alternatives }
        else if ends.values().all(|end| !end.release) { ReleaseRule::HoldEnd }
        else { ReleaseRule::Handoff };
      let ends: Vec<_> = ends.into_values().collect();
      let id = *self.unique_id;
      *self.unique_id += 1;
      let title = self.holder_title(facts, &slot, &rap, &ends);
      self.row_layout.holder_handoff_titles.insert(id, title);
      let event = ExternalEvent::RefDie {
        id, slot: id, from: ResourceTy::Value(rap.clone()), to: ResourceTy::Anonymous,
        num_curr_borrowers: usize::from(ends.iter().any(|end| !end.release)),
      };
      self.row_layout.record_reference_mark(id, slot.clone(), occurrence,
        ends.iter().flat_map(|end| &end.fact.holder_proofs));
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
      let mut exact = holders.keys().filter_map(|slot| {
        let mark = marks.get(&(slot.clone(), end.fact.occurrence))?;
        let to_same_column = to.extract_rap().is_some_and(|to| to == &mark.1);
        // A consuming call can end the loan through a hidden operand.
        // A reaching definition at its issuance still identifies the
        // reference moved into that operand.
        let directly_issued = info.issue.is_some_and(|issue| end.fact.holder_proofs.iter().any(|proof|
          !proof.retains && proof.definition.is_some_and(|def| def.at == issue)
            && transient_place(&proof.slot) == *slot));
        let names_holder = directly_issued || self.slice_binding_title(end, slot, &mark.1, &to).is_some()
          || end.fact.wording_end_places.iter().any(|p| transient_place(p) == *slot);
        (mark.2 != ReleaseRule::Alternatives && !to_same_column && names_holder).then_some(mark)
      });
      let named = exact.next().filter(|_| exact.next().is_none() && histories.is_none());
      let from = named.map_or(ResourceTy::Anonymous, |(_, rap, _)| ResourceTy::Value(rap.clone()));
      if let Some(&(mark_id, ref rap, _)) = named {
        self.row_layout.reacquire_holders.insert(id, (*rap.hash(), mark_id));
        let title = holders.keys().find_map(|slot| self.slice_binding_title(end, slot, rap, &to));
        if let Some(title) = title {
          self.row_layout.holder_handoff_titles.insert(mark_id, title.clone());
          self.row_layout.joined_end_titles.insert(id, (title, None));
        }
      }
      if let Some(histories) = histories {
        self.row_layout.fork_end_cases.insert(id, histories);
      }
      let lender_rule = if matches!(to, ResourceTy::Deref(_)) { ReleaseRule::Reborrow } else { rule };
      self.describe_normal_release(id, info, end, &site, &to, named.map(|(_, rap, _)| rap), lender_rule);
      if let Some(title) = self.projected_drop_releases.get(&end.key()) {
        self.row_layout.dropped_field_loans.insert(id, title.clone());
      }
      let of_ref_var = matches!(&to, ResourceTy::Value(rap) if rap.is_ref());
      let event = if matches!(info.kind, "mut" | "unique") {
        ExternalEvent::MutableDie { id, slot: id, from, to, static_lender: None,
          still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new() }
      } else {
        ExternalEvent::StaticDie { id, slot: id, from, to, static_lender: None,
          still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new() }
      };
      let at = end.fact.occurrence.at;
      let assignment = self.mir_body[at.block].statements.get(at.statement_index);
      let through_holder = |local| holders.keys().any(|slot| slot.local == local && slot.projection.is_empty());
      let after_write = assignment.is_some_and(|st| {
        matches!(&st.kind, StatementKind::Assign(assign) if through_holder(assign.0.local)
          && assign.0.projection.first() == Some(&ProjectionElem::Deref))
      });
      self.insert_release(site, event, vec![end], rule != ReleaseRule::ArmEntry && !after_write);
    }
  }

  fn describe_normal_release(
    &mut self, id: usize, loan: &LoanInfo, end: Boundary<'a>, site: &Site, to: &ResourceTy,
    holder: Option<&ResourceAccessPoint>, rule: ReleaseRule,
  ) {
    let Some(kind) = loan_kind_word(loan) else { return };
    let place = if rule == ReleaseRule::Reborrow {
      to.extract_rap().map(|rap| format!("what {} points to", styled_name_html(rap.name())))
    } else {
      self.fork_lender(loan)
    };
    if let Some(place) = place {
      let noun = if self.repoint_releases.contains(&loan.loan)
        && to.extract_rap().is_some_and(|rap| !rap.drops_nothing())
      {
        "resource"
      } else {
        "value"
      };
      let title = holder.map_or_else(
        || super::cases::release_title(None, &place, kind),
        |rap| super::cases::call_title(&styled_name_html(rap.name()), &place, kind, noun),
      );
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

  fn holder_title(&self, facts: &BodyFacts, slot: &TransientPlace, rap: &ResourceAccessPoint, ends: &[Boundary<'_>]) -> String {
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
        (rap.is_mutref() && TransientPlace::new(self.tcx, src) == *slot).then(|| {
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
      let continuing = match holders.as_slice() {
        [] => "The borrow remains live at this point.".to_owned(),
        [holder] => format!("{holder} still keeps the borrow live."),
        [rest @ .., last] => format!("{} and {last} still keep the borrow live.", rest.join(", ")),
      };
      let value = if rap.is_mutref() { "its mutable reference" }
        else if rap.is_ref() && kind == Some("mutable") { "its shared reference made from a mutable borrow" }
        else if rap.is_ref() { "its shared reference" }
        else { "the value carrying this borrow" };
      format!("{name} stops using {value}. {continuing}")
    }
  }

  fn insert_release(&mut self, site: Site, event: ExternalEvent, ends: Vec<Boundary<'a>>, stack: bool) {
    if self.event_touches_skipped(&event) { return; }
    let id = event.get_id();
    self.row_layout.record_arm_point(id, ends[0].fact);
    self.end_loans.insert(id, ends.iter().map(|end| end.loan).collect());
    self.drawn_references.ends.insert(id, ends);
    insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
  }
}

fn transient_place(place: &EndPlace) -> TransientPlace {
  TransientPlace { local: Local::from_usize(place.local), projection: place.projection.clone() }
}

pub(crate) fn reference_slot(facts: &BodyFacts, rap: &ResourceAccessPoint) -> Option<TransientPlace> {
  if !rap.is_member() {
    return Some(TransientPlace { local: rap.ref_local()?, projection: Vec::new() });
  }
  let slots = facts.projected_columns.get(&(rap.scope_local()?, rap.name().clone()))?;
  slots.first().filter(|_| slots.len() == 1).cloned()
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
    let mut events = Vec::new();
    super::templates_in(self.preprocessed_events, &mut Vec::new(), None, &mut events);
    let mut marks = BTreeMap::<(usize, Occurrence), (usize, usize)>::new();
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
          *holder += 1;
        }
        if arrow && to.extract_rap().is_some() {
          *lender += 1;
        }
      }
    }
    for (row, fact) in facts.rows.iter().flat_map(|row| row.facts.iter().map(move |ev| (row.line, ev)))
      .chain(facts.inline_holder_ends.iter().map(|(row, ev)| (*row, ev)))
    {
      let (loan, release) = match fact.fact {
        Fact::BorrowEnd { loan, .. } => (loan, true),
        Fact::HoldEnd { loan, .. } => (loan, false),
        _ => continue,
      };
      if fact.drop_route != DropRoute::Normal || fact.occurrence.exit.is_some() { continue; }
      let (holders, lenders) = marks.get(&(loan, fact.occurrence)).copied().unwrap_or_default();
      let boundary = Boundary { loan, fact, row, release };
      let holder_candidates = self.release_holders(facts, boundary);
      let holder_reason = match holders {
        0 if self.projected_drop_releases.contains_key(&boundary.key()) => "the field was dropped",
        0 if holder_candidates.is_empty() => "no displayed ending MIR place",
        0 if holder_candidates.len() > 1 => "several candidate ending MIR places",
        0 => "a displayed holder lacks an occurrence-bound mark",
        1 => "",
        _ => "several bound holder marks",
      };
      let lender_reason = match (release, lenders) {
        (false, 0) | (true, 1) => "",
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
      eprintln!("RV3_RELEASE\t{}\t{row}\t{loan}\t{release}\t{}\t{holders}\t{lenders}\t{}\t{holder_reason}\t{lender_reason}",
        facts.func, serde_json::to_string(&fact.occurrence).expect("occurrence serializes"),
        serde_json::to_string(&fact.end_places).expect("places serialize"));
    }
  }
}
