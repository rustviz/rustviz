//! Emit reference marks from the compiler effects already bound to a return.
use super::{branch_at, dominates, endpoints, events_at, identify_end, insert, remove_except_reserved, remove_from, replace_end, templates_in, Site};
use crate::expr_visitor::ExprVisitor;
use crate::facts::{repoints::{occurrence_precedes, Boundary}, BodyFacts, DropRoute, Fact, Occurrence, TransientPlace};
use crate::svg_generator::data::{BranchType, ExternalEvent, ResourceAccessPoint, ResourceTy};
use crate::svg_generator::hover_messages::{conditional_loan_end, loan_kind_word, styled_name_html};
use rustc_middle::mir::{Location, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

enum ReleaseSite {
  CallReturn(Site),
  ArmEntry(Site),
  UndrawnSuccessor,
}

struct Release<'a> {
  site: Site,
  end: Boundary<'a>,
  definitions: BTreeSet<Occurrence>,
  entry: bool,
}

type HolderEdge = (TransientPlace, Occurrence, Site);

struct HolderMark<'a> {
  holder: ResourceAccessPoint,
  slot: usize,
  releases: Vec<(usize, Boundary<'a>)>,
}

impl<'a, 'tcx> ExprVisitor<'a, 'tcx> {
  /// A receiver reborrow can end several reaching parent loans at its
  /// return, including loans delivered through a staged store or a pattern.
  pub(crate) fn place_call_ancestor_ends(&mut self) {
    let Some(facts) = self.body_facts else { return };
    let body = self.mir_body;
    let switches = self.branch_switches();
    let mut templates = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut templates);
    let mut placed = BTreeSet::new();
    let mut removed = BTreeSet::new();
    for child in facts.loans.iter().filter(|loan| loan.implicit && loan.made_through.len() > 1) {
      let Some(issue) = child.issue else { continue };
      let Some(holder) = child.lender_local else { continue };
      let Some(StatementKind::Assign(borrow)) = body[issue.block].statements.get(issue.statement_index).map(|stmt| &stmt.kind)
        else { continue };
      if !matches!(borrow.1, Rvalue::Ref(_, _, place) if place.local == holder
        && place.projection.as_slice() == [ProjectionElem::Deref]) { continue; }
      let Some(rap) = facts.bindings.locals.get(&holder).and_then(|name| self.raps.place(holder, name))
        .map(|data| data.rap.clone()).filter(ResourceAccessPoint::is_mutref) else { continue };
      let child_ends: Vec<_> = self.reference_effects.ends(child.loan).filter(|end| end.release).collect();
      for child_end in child_ends {
        let occurrence = child_end.fact.occurrence;
        if child_end.fact.drop_route != DropRoute::Normal || occurrence.at != body.terminator_loc(occurrence.at.block)
          || !matches!(&body[occurrence.at.block].terminator().kind, TerminatorKind::Call { args, target: Some(target), .. }
            if occurrence.successor == Some(target.start_location())
              && args.iter().any(|arg| arg.node.place() == Some(borrow.0)))
        {
          continue;
        }
        for &parent in &child.made_through {
          if !matches!(self.release_owners.get(parent), super::Owner::Legacy | super::Owner::Pattern) { continue; }
          let staged = self.reference_effects.stores.values().any(|store| {
            store.destination.as_local() == Some(holder) && store.installed.contains(&parent)
              && store.installed.iter().all(|id| child.made_through.contains(id))
              && occurrence_precedes(body, store.fact.occurrence, issue)
          });
          let pattern_source = (self.release_owners.get(parent) == super::Owner::Pattern
            && !body.local_decls[holder].mutability.is_mut()).then(|| {
            let mut assignments = body.basic_blocks.iter_enumerated().flat_map(|(block, data)|
              data.statements.iter().enumerate().filter_map(move |(statement_index, stmt)| {
                let StatementKind::Assign(binding) = &stmt.kind else { return None };
                (binding.0.as_local() == Some(holder)).then_some((Location { block, statement_index }, &binding.1))
              }));
            let (definition, value) = assignments.next().filter(|_| assignments.next().is_none())?;
            let Rvalue::Use(Operand::Move(source)) = value else { return None };
            (dominates(body, definition, issue)
              && source.projection.iter().any(|projection| matches!(projection, ProjectionElem::Downcast(..))))
              .then_some(source.local)
          }).flatten();
          if !staged && pattern_source.is_none() { continue; }
          let Some(end) = self.reference_effects.ends(parent).find(|end|
            end.release && end.fact.drop_route == DropRoute::Normal && end.fact.occurrence == occurrence) else { continue };
          if pattern_source.is_none() && !end.fact.end_places.is_empty() { continue; }
          let usable = facts.usable_after_release.contains(&end.key());
          if !usable && pattern_source.is_none() { continue; }
          let Some(info) = facts.loans.iter().find(|loan| loan.loan == parent && loan.kind == "mut") else { continue };
          let Some(to @ ResourceTy::Value(_)) = self.release_lender(facts, info) else { continue };
          let Some(lender) = to.extract_rap().filter(|rap| !rap.is_ref()
            && self.release_endpoint_in_scope(facts, end, rap)) else { continue };
          let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { unreachable!() };
          let site = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line).0;
          if pattern_source.is_some() && site.path.is_empty() { continue; }
          let mut existing = false;
          let mut reattributed = false;
          for (row, event, path) in &templates {
            let event_id = event.get_id();
            let (from, lender) = endpoints(event);
            if lender != &to || !self.end_loans[&event_id].contains(&parent) { continue; }
            let aggregate = pattern_source.is_some_and(|source|
              from.extract_rap().and_then(ResourceAccessPoint::scope_local) == Some(source));
            if aggregate && *row == end.row && site.path.starts_with(path)
              && self.end_loans[&event_id] == [parent]
              && self.reference_effects.ends(parent).filter(|other|
                other.release && other.fact.drop_route == DropRoute::Normal && other.row == *row)
                .all(|other| other.fact.occurrence == occurrence)
            {
              removed.insert(event_id);
              reattributed = true;
            } else if site.matches(self.preprocessed_events, path, *row, event_id) {
              existing = true;
            }
          }
          if existing || !usable && !reattributed || !placed.insert(end.key()) { continue; }
          let id = *self.unique_id;
          *self.unique_id += 1;
          let title = conditional_loan_end(rap.name(), &styled_name_html(lender.name()), "mutable");
          let event = ExternalEvent::MutableDie {
            id, slot: id, from: ResourceTy::Anonymous, to, of_ref_var: false,
            static_lender: None, still_borrowed_by: Vec::new(), exhaustion: Vec::new(),
          };
          if usable {
            self.row_layout.fork_arrow_titles.insert(id, title);
          } else {
            self.row_layout.joined_end_titles.insert(id, (title, None));
          }
          self.insert_release(site, event, vec![end], false);
        }
      }
    }
    remove_from(self.preprocessed_events, self.event_line_map, &removed);
  }

  /// Returning a reborrow of a previous reference value cannot restore
  /// access through the replacement reference in that same slot.
  pub(super) fn replaced_reborrow_parent(&self, info: &crate::facts::LoanInfo, occurrence: crate::facts::Occurrence,
    local: rustc_middle::mir::Local,
  ) -> Option<usize> {
    let (Some(issue), [parent]) = (info.issue, info.made_through.as_slice()) else { return None };
    self.reference_effects.stores.values().any(|store| {
      let at = store.fact.occurrence.at;
      store.destination.as_local() == Some(local) && store.incoming == Some(&[*parent])
        && !store.installed.is_empty() && !store.installed.contains(parent)
        && issue != at && dominates(self.mir_body, issue, at)
        && (at == occurrence.at || occurrence_precedes(self.mir_body, store.fact.occurrence, occurrence.at))
    }).then_some(*parent)
  }

  pub(crate) fn describe_replaced_reborrow_ends(&mut self) {
    let Some(facts) = self.body_facts else { return };
    let switches = self.branch_switches();
    let mut templates = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut templates);
    for (row, event, path) in templates {
      let id = event.get_id();
      let (ResourceTy::Value(holder), ResourceTy::Deref(lender)) = endpoints(&event) else { continue };
      let (Some(slot), Some(local)) = (reference_slot(facts, holder), lender.ref_local()) else { continue };
      let [loan] = self.end_loans[&id].as_slice() else { continue };
      let Some(info) = facts.loans.iter().find(|info| info.loan == *loan && info.lender_local == Some(local)) else { continue };
      let Some(kind) = loan_kind_word(info) else { continue };
      let mut boundaries = self.reference_effects.ends(*loan).filter(|end| {
        let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
        end.fact.drop_route == DropRoute::Normal
          && end.fact.holder_proofs.iter().any(|proof| !proof.retains
            && proof.slot.local == slot.local.index() && proof.slot.projection == slot.projection)
          && self.normal_fork_site(facts, &switches, end.row, end.fact, to_line).0
            .matches(self.preprocessed_events, &path, row, id)
      });
      let Some(end) = boundaries.next().filter(|end| boundaries.all(|other| other.key() == end.key())) else { continue };
      let occurrence = end.fact.occurrence;
      if self.replaced_reborrow_parent(info, occurrence, local).is_none() { continue; }
      let title = previous_reference_end(holder, lender, kind);
      let event = ExternalEvent::RefDie {
        id, slot: event.end_slot().unwrap(), from: ResourceTy::Value(holder.clone()),
        to: ResourceTy::Anonymous, num_curr_borrowers: 0,
      };
      self.row_layout.holder_handoff_titles.insert(id, title);
      self.row_layout.record_arm_point(id, end.fact);
      self.row_layout.record_reference_mark(id, slot, occurrence, end.fact.holder_proofs.iter());
      self.drawn_references.ends.insert(id, vec![end]);
      replace_end(self.preprocessed_events, self.event_line_map, &event);
    }
  }

  /// Retire a return template when its bound effects identify each of
  /// its drawn releases. The template supplies the columns and the arrow
  /// reservation. The occurrence supplies the leg, row and transition.
  pub(crate) fn emit_reference_end_marks(&mut self) {
    let Some(facts) = self.body_facts else { return };
    if facts.switches.is_empty() { return; }
    let switches = self.branch_switches();
    let mut templates = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut templates);

    let mut placements = BTreeMap::new();
    let mut by_holder = BTreeMap::<_, Vec<_>>::new();
    for (row, event, origin) in &templates {
      let id = event.get_id();
      let (ResourceTy::Value(holder), ResourceTy::Value(lender)) = endpoints(event) else { continue };
      let Some(slot) = reference_slot(facts, holder) else { continue };
      let Some(owner) = lender.owner_local().filter(|_| !lender.is_member()) else { continue };
      if self.row_layout.has_arm_point(id) || !matches!(event,
        ExternalEvent::StaticDie { static_lender: None, still_borrowed_by, exhaustion, .. }
        | ExternalEvent::MutableDie { static_lender: None, still_borrowed_by, exhaustion, .. }
          if still_borrowed_by.is_empty() && exhaustion.is_empty())
      {
        continue;
      }
      let Some(ends) = self.drawn_references.ends.get(&id) else { continue };
      let mut releases = BTreeMap::new();
      let mut complete = true;
      for &end in ends {
        let definitions: BTreeSet<_> = end.fact.holder_proofs.iter().filter_map(|proof|
          (proof.slot.local == slot.local.index() && proof.slot.projection == slot.projection)
            .then_some(proof.definition?)).collect();
        if self.release_owners.releases(end.loan) || definitions.is_empty() || !end.release || !end.fact.stopped_references.contains(&slot)
          || !facts.loans.iter().any(|loan| loan.loan == end.loan && loan.lender_local == Some(owner))
          || !facts.usable_after_release.contains(&end.key())
        {
          complete = false;
          break;
        }
        let (site, entry) = match self.release_mark_site(facts, &switches, end) {
          Some(ReleaseSite::CallReturn(site)) => (site, false),
          Some(ReleaseSite::ArmEntry(site)) => (site, true),
          Some(ReleaseSite::UndrawnSuccessor) => continue,
          None => { complete = false; break; }
        };
        if site.path.is_empty() || site.path.iter().any(|&(branch, _)| {
          match branch_at(self.preprocessed_events, branch, &mut Vec::new()) {
            Some((_, ExternalEvent::Branch { branches, .. })) => branches.iter().any(|arm|
              arm.decl_vars.contains(holder) || arm.decl_vars.contains(lender)),
            _ => true,
          }
        }) {
          complete = false;
          break;
        }
        if releases.insert(site.clone(), Release { site, end, definitions, entry })
          .is_some_and(|previous| previous.end.key() != end.key())
        {
          complete = false;
          break;
        }
      }
      if !complete || releases.len() < 2 { continue; }
      let mut releases: Vec<_> = releases.into_values().collect();
      // One lender's return must describe the same issuing loan and slot
      // generation on every leg. Different old values are grouped later,
      // by holder at their common end rather than by lender.
      if releases.iter().any(|release| release.end.loan != releases[0].end.loan
        || release.definitions != releases[0].definitions)
      {
        continue;
      }
      releases.sort_by_key(|release| !release.site.matches(self.preprocessed_events, origin, *row, id));
      for release in &releases {
        let key = (slot.clone(), release.end.fact.occurrence, release.site.clone());
        by_holder.entry(key).or_default().push((id, release.end.loan, release.definitions.clone(), release.entry));
      }
      placements.insert(id, (slot, holder, releases));
    }

    let mut rejected = BTreeSet::new();
    for ((slot, occurrence, _), releases) in &by_holder {
      let loans: BTreeSet<_> = releases.iter().map(|(_, loan, _, _)| *loan).collect();
      let reaching: BTreeSet<_> = facts.rows.iter().flat_map(|row| &row.facts).filter_map(|effect| {
        let Fact::BorrowEnd { loan, .. } = effect.fact else { return None };
        (effect.drop_route == DropRoute::Normal && effect.occurrence == *occurrence
          && effect.holder_proofs.iter().any(|proof| proof.slot.local == slot.local.index()
            && proof.slot.projection == slot.projection)).then_some(loan)
      }).collect();
      let types: Vec<_> = facts.loans.iter().filter(|loan| loans.contains(&loan.loan)).collect();
      let has_alternatives = releases.len() > 1 && loans.len() == releases.len()
        && releases.iter().enumerate().all(|(i, (_, _, definitions, _))| releases[i + 1..].iter()
          .all(|(_, _, others, _)| definitions.is_disjoint(others)))
        && types.iter().enumerate().all(|(i, loan)| types[i + 1..].iter().all(|other|
          loan.kind == other.kind && loan.alternative_to(other)));

      // An arm entry can stop the old reference before its successor
      // executes a replacement. Prove that all reaching loans that share
      // this return's slot end there before emitting their common dot.
      let complete_ids = releases.iter().all(|(id, _, _, _)| self.end_loans[id].iter().all(|loan| loans.contains(loan)));
      let other_mark = templates.iter().any(|(_, event, _)| {
        let id = event.get_id();
        if releases.iter().any(|(covered, ..)| *covered == id) { return false; }
        let (from, _) = endpoints(event);
        from.extract_rap().and_then(|holder| reference_slot(facts, holder)).as_ref() == Some(slot)
          && self.drawn_references.ends.get(&id).is_some_and(|ends|
            ends.iter().any(|end| end.fact.occurrence == *occurrence))
      });
      if loans != reaching || !complete_ids || other_mark || releases.len() > 1 && !has_alternatives
        || releases.iter().any(|(_, _, _, entry)| *entry) && !has_alternatives
      {
        rejected.extend(releases.iter().map(|(id, ..)| *id));
      }
    }
    // Every template is retired as a unit. A holder mark cannot cover
    // just part of an alternative group because another edge was unsafe.
    loop {
      let count = rejected.len();
      for releases in by_holder.values() {
        if releases.iter().any(|(id, ..)| rejected.contains(id)) {
          rejected.extend(releases.iter().map(|(id, ..)| *id));
        }
      }
      if rejected.len() == count { break; }
    }

    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut put = Vec::new();
    let mut holder_marks = BTreeMap::<HolderEdge, HolderMark<'a>>::new();
    for (row, event, _) in &templates {
      let id = event.get_id();
      if rejected.contains(&id) { continue; }
      let Some((slot, holder, releases)) = placements.remove(&id) else { continue };
      removed.insert(id);
      for (index, Release { site, end, .. }) in releases.into_iter().enumerate() {
        let mut release = event.clone();
        identify_end(&mut release, index != 0, vec![end.loan], self.unique_id, &mut self.end_loans);
        let release_id = release.get_id();
        self.row_layout.record_arm_point(release_id, end.fact);
        self.drawn_references.ends.insert(release_id, vec![end]);
        let stack = index == 0 && site.row == *row
          && self.event_line_map.get(row).is_some_and(|arrows| arrows.len() > 1
            && arrows.iter().any(|arrow| arrow.get_id() == id));
        if stack { reserved.insert(id); }
        let key = (slot.clone(), end.fact.occurrence, site.clone());
        holder_marks.entry(key).or_insert_with(|| HolderMark {
          holder: holder.clone(), slot: event.end_slot().unwrap(), releases: Vec::new(),
        }).releases.push((release_id, end));
        put.push((site, release, stack));
      }
    }
    for ((slot, occurrence, site), mark) in holder_marks {
      let (release_ids, ends): (Vec<_>, Vec<_>) = mark.releases.into_iter().unzip();
      let ids: Vec<_> = ends.iter().map(|end| end.loan).collect::<BTreeSet<_>>().into_iter().collect();
      let id = *self.unique_id;
      *self.unique_id += 1;
      let hash = *mark.holder.hash();
      let event = ExternalEvent::RefDie {
        slot: mark.slot, from: ResourceTy::Value(mark.holder), to: ResourceTy::Anonymous, num_curr_borrowers: 0, id,
      };
      self.row_layout.reacquire_holders.extend(release_ids.into_iter().map(|release| (release, (hash, id))));
      self.end_loans.insert(id, ids);
      self.row_layout.record_arm_point(id, ends[0].fact);
      self.row_layout.record_reference_mark(id, slot, occurrence, ends.iter().flat_map(|end| &end.fact.holder_proofs));
      self.drawn_references.ends.insert(id, ends);
      put.push((site, event, false));
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  fn release_mark_site(&self, facts: &BodyFacts, switches: &BTreeMap<usize, Vec<Location>>,
    end: Boundary<'_>) -> Option<ReleaseSite> {
    let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
    let occurrence = end.fact.occurrence;
    if end.fact.drop_route != DropRoute::Normal || occurrence.exit.is_some() { return None; }
    let body = self.mir_body;
    let at = occurrence.at;
    let mut site = Site { path: Vec::new(), before: None, row: end.row };
    let entry = self.locate(self.preprocessed_events, switches, end.fact.display_location, end.fact, to_line, &mut site);
    if site.path.iter().any(|&(id, _)| matches!(branch_at(self.preprocessed_events, id, &mut Vec::new()),
      Some((_, ExternalEvent::Branch { branch_type: BranchType::Loop(..), .. }))))
      || at != body.terminator_loc(at.block)
    {
      return None;
    }
    match body[at.block].terminator().kind {
      TerminatorKind::Call { target: Some(to), .. } if occurrence.successor == Some(to.start_location()) =>
        Some(ReleaseSite::CallReturn(site)),
      TerminatorKind::SwitchInt { .. } if entry => {
        site.row = end.row;
        site.before = events_at(self.preprocessed_events, &site.path)?.first().map(|(_, ev)| ev.get_id());
        Some(ReleaseSite::ArmEntry(site))
      }
      TerminatorKind::SwitchInt { .. } if !switches.values().any(|locations| locations.contains(&at))
        && facts.entered(at, occurrence.successor).is_some() => Some(ReleaseSite::UndrawnSuccessor),
      _ => None,
    }
  }
}

pub(crate) fn reference_slot(facts: &BodyFacts, rap: &ResourceAccessPoint) -> Option<TransientPlace> {
  if !rap.is_member() {
    return Some(TransientPlace { local: rap.ref_local()?, projection: Vec::new() });
  }
  let slots = facts.projected_columns.get(&(rap.scope_local()?, rap.name().clone()))?;
  slots.first().filter(|_| slots.len() == 1).cloned()
}

pub(super) fn previous_reference_end(holder: &ResourceAccessPoint, lender: &ResourceAccessPoint, kind: &str) -> String {
  let source = styled_name_html(holder.name());
  let through = styled_name_html(lender.name());
  format!("{source}'s {kind} borrow through the previous reference in {through} ends here. Ending the borrow doesn't move the borrowed value.")
}
