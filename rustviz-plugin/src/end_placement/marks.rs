//! Emit reference marks from the compiler effects already bound to a return.
use super::{branch_at, endpoints, events_at, identify_end, insert, remove_except_reserved, templates_in, Site};
use crate::expr_visitor::ExprVisitor;
use crate::facts::{repoints::Boundary, BodyFacts, DropRoute, Fact, Occurrence, TransientPlace};
use crate::svg_generator::data::{BranchType, ExternalEvent, ResourceAccessPoint, ResourceTy};
use rustc_middle::mir::{Location, TerminatorKind};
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
