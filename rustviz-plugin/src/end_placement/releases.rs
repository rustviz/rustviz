//! Compile normal-fork release facts into drawing marks.
use super::{branch_at, events_at, insert, Boundary, Events, Path, ReleaseClass, Site};
use crate::expr_visitor::ExprVisitor;
use crate::facts::{BodyFacts, DropRoute, EndPlace, Fact, LoanInfo, Occurrence, SegmentPoint, SwitchEdge, TransientPlace};
use crate::svg_generator::data::{ExternalEvent, ResourceAccessPoint, ResourceTy};
use crate::svg_generator::hover_messages::{loan_kind_word, styled_name_html};
use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReleaseRule {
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

fn occurrence_point(occurrence: Occurrence) -> SegmentPoint {
  occurrence.successor.map_or(SegmentPoint::After(occurrence.at),
    |to| SegmentPoint::Edge { from: occurrence.at, to })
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

fn folded_into_call(facts: &BodyFacts, end: Boundary<'_>, releases: &[Boundary<'_>]) -> bool {
  !end.release && facts.inline_holder_ends.iter().any(|(_, fact)| std::ptr::eq(fact, end.fact))
    && !end.fact.end_places.is_empty()
    && releases.iter().any(|release| release.release
      && end.fact.occurrence.successor == Some(release.fact.occurrence.at)
      && end.fact.end_places.iter().all(|slot| release.fact.end_places.contains(slot)))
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

impl<'a> ExprVisitor<'a, '_> {
  /// A destructor can release an old field's loan on either an explicit
  /// drop or the replacement drop. The old slot is gone at both edges.
  pub(crate) fn projected_drop_uses_releases(
    &self, lhs: rustc_span::Span, holder: &ResourceTy, lender: &ResourceTy,
  ) -> bool {
    let Some(facts) = self.body_facts else { return false };
    let ResourceTy::Value(field) = holder else { return false };
    let Some(slot) = super::reference_slot(facts, field).filter(|slot| !slot.projection.is_empty())
      else { return false };
    let Some(effects) = self.effects.get(&lhs.with_parent(None)) else { return false };
    let mut drops = effects.iter().filter_map(|&(_, ev)| {
      let Fact::Drop { at_reassign: true, .. } = ev.fact else { return None };
      if ev.place_local != Some(slot.local) { return None; }
      Some((ev, facts.reassign_drop_loans.get(&ev.location)?))
    });
    let Some((drop, loans)) = drops.next()
      .filter(|(drop, _)| drops.all(|(other, _)| drop.occurrence == other.occurrence))
      else { return false };
    loans.iter().any(|&id| {
      self.release_owners.get(id) == super::Owner::Releases(ReleaseClass::ProjectedDrop)
        && facts.loans.iter().find(|loan| loan.loan == id).and_then(|loan| self.release_lender(facts, loan)).as_ref() == Some(lender)
        && self.reference_effects.ends(id).any(|end| self.release_owners.projected_drops.contains_key(&end.key())
          && end.fact.occurrence == drop.occurrence && end.fact.end_places.iter().any(|place| transient_place(place) == slot))
    })
  }

  pub(crate) fn repoint_uses_releases(
    &self, lhs: rustc_span::Span, assignment: rustc_span::Span, local: Local,
  ) -> bool {
    let Some(store) = self.reference_effects.assignment(lhs, assignment)
      .filter(|store| store.destination.as_local() == Some(local)) else { return false };
    let Some(incoming) = store.incoming.filter(|loans| !loans.is_empty()) else { return false };
    incoming.iter().filter(|id| !store.installed.contains(id)).all(|&id| self.release_owners.releases(id))
  }

  pub(crate) fn plan_normal_releases(&self) -> ReleasePlan<'a> {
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
    for loan in facts.loans.iter().filter(|loan| self.release_owners.releases(loan.loan)) {
      let ends: Vec<_> = self.reference_effects.ends(loan.loan).collect();
      let lender = self.release_lender(facts, loan);
      let mut releases = Vec::new();
      for &end in &ends {
        if folded_into_call(facts, end, &ends) { continue; }
        let to_line = match end.fact.fact {
          Fact::BorrowEnd { to_line, .. } | Fact::HoldEnd { to_line, .. } => to_line,
          _ => unreachable!("reference effects contain only release boundaries"),
        };
        let (mut site, mut entry) = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
        let occurrence = end.fact.occurrence;
        let mapped = edges.get(&occurrence_point(occurrence)).and_then(|samples| {
          let best = samples.iter().max_by_key(|sample| sample.leg.len())?;
          samples.iter().all(|sample| best.leg.starts_with(&sample.leg)).then_some(best)
        }).and_then(|sample| Some((sample, drawn_leg(self.preprocessed_events, &sample.leg)?)));
        if let Some((sample, path)) = mapped.as_ref() {
          entry = matches!(sample.boundary, crate::facts::legs::Boundary::ArmEntry(_));
          site = Site { path: path.clone(), before: None, row: end.row };
        }
        if !entry && mapped.is_none() && occurrence.at == self.mir_body.terminator_loc(occurrence.at.block)
          && matches!(self.mir_body[occurrence.at.block].terminator().kind, TerminatorKind::SwitchInt { .. })
        {
          // The switch has no corresponding drawn successor.
          continue;
        }
        if entry && !self.release_owners.projected_drops.contains_key(&end.key()) {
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
        let holders = if self.release_owners.projected_drops.contains_key(&end.key()) { BTreeMap::new() }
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
          || end.fact.exact_end_places.iter().chain(&end.fact.wording_end_places).any(|p| transient_place(p) == *slot);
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
        self.row_layout.fork_end_cases.insert(id, histories.text);
      }
      let lender_rule = if matches!(to, ResourceTy::Deref(_)) { ReleaseRule::Reborrow } else { rule };
      self.describe_normal_release(id, info, end, &site, &to, named.map(|(_, rap, _)| rap), lender_rule);
      if let Some(title) = self.release_owners.projected_drops.get(&end.key()) {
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
      let noun = if self.release_owners.get(loan.loan) == super::Owner::Releases(ReleaseClass::Repoint)
        && to.extract_rap().is_some_and(|rap| !rap.drops_nothing())
      {
        "resource"
      } else {
        "value"
      };
      let title = holder.map_or_else(
        || super::cases::release_title(None, &place, kind),
        |rap| super::cases::exact_call_title(&styled_name_html(rap.name()), &place, kind, noun),
      );
      if let Some(&(_, mark)) = self.row_layout.reacquire_holders.get(&id) {
        self.row_layout.holder_handoff_titles.entry(mark).and_modify(|existing| {
          if !existing.contains("no longer restricts access") && rule != ReleaseRule::Reborrow {
            *existing = format!("{existing}. {}", super::cases::release_title(None, &place, kind));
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
      let loan = facts.loans.iter().find(|loan| loan.loan == end.loan);
      let remains = match (kind, loan.filter(|_| ends.len() == 1).and_then(|loan| self.fork_lender(loan))) {
        (Some(kind), Some(place)) => format!("The {kind} borrow of {place} remains live."),
        _ if holders.is_empty() => "The borrow remains live at this point.".to_owned(),
        _ => String::new(),
      };
      let continuing = match holders.as_slice() {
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
      eprintln!("RV3_RELEASE_OWNER\t{}\t{loan}\t{owner:?}", facts.func);
    }
    let leg_boundaries: BTreeSet<_> = facts.legs.samples.iter().filter(|sample| !sample.leg.is_empty()
      || matches!(sample.boundary, crate::facts::legs::Boundary::Join(_)))
      .map(|sample| sample.output).collect();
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
      let (holders, lenders) = marks.get(&(loan, fact.occurrence)).copied().unwrap_or_default();
      let boundary = Boundary { loan, fact, row, release };
      let holder_candidates = self.release_holders(facts, boundary);
      let holder_reason = match holders {
        0 if folded_into_call(facts, boundary, &self.reference_effects.ends(loan).collect::<Vec<_>>()) =>
          "the holder mark is combined with its call return",
        0 if self.release_owners.projected_drops.contains_key(&boundary.key()) => "the field was dropped",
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
      let owner = self.release_owners.get(loan);
      eprintln!("RV3_RELEASE\t{}\t{row}\t{loan}\t{owner:?}\t{leg}\t{release}\t{}\t{holders}\t{lenders}\t{}\t{holder_reason}\t{lender_reason}",
        facts.func, serde_json::to_string(&fact.occurrence).expect("occurrence serializes"),
        serde_json::to_string(&fact.end_places).expect("places serialize"));
    }
  }
}
