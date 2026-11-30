//! Project a normal borrow boundary onto the leg containing its MIR edge.
use super::{branch_at, dominates, endpoints, events_at, identify_end, insert, remove_except_reserved, remove_from, replace_end, templates_in, Path, Site};
use crate::expr_visitor::{DeadLoanPlacement, ExprVisitor};
use crate::facts::repoints::Boundary;
use crate::facts::{DropRoute, EndPlace, Ev, Fact, Occurrence, StoredOperand};
use crate::svg_generator::data::{BranchExit, BranchType, ExternalEvent, ResourceAccessPoint, ResourceTy};
use crate::svg_generator::hover_messages::styled_name_html;
use rustc_middle::mir::{Local, Location, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet};

fn call_return(body: &rustc_middle::mir::Body<'_>, e: &Ev) -> bool {
  e.location == body.terminator_loc(e.location.block)
    && matches!(body[e.location.block].terminator().kind, TerminatorKind::Call { target: Some(t), .. }
      if e.occurrence.successor == Some(t.start_location()))
}

/// The immediately preceding assignment moves the source into a
/// temporary that the call consumes.
fn moved_call_operand<'tcx>(
  tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
  call: Location, source: &EndPlace,
) -> bool {
  let Some(statement) = body[call.block].statements.get(..call.statement_index).and_then(|s| s.last()) else {
    return false;
  };
  let StatementKind::Assign(pair) = &statement.kind else { return false };
  let Rvalue::Use(Operand::Move(from)) = pair.1 else { return false };
  source.matches(tcx, from) && matches!(&body[call.block].terminator().kind,
    TerminatorKind::Call { args, .. } if args.iter().any(|arg| matches!(arg.node, Operand::Move(place) if place == pair.0)))
}

fn normal_reaches(body: &rustc_middle::mir::Body<'_>, from: Location, to: Location) -> bool {
  if from.block == to.block && from.statement_index <= to.statement_index {
    return true;
  }
  let mut pending = crate::facts::real_successor_blocks(body, from.block);
  let mut seen = BTreeSet::new();
  while let Some(block) = pending.pop() {
    if block == to.block { return true; }
    if seen.insert(block) {
      pending.extend(crate::facts::real_successor_blocks(body, block));
    }
  }
  false
}

/// A hidden `?` edge converts the residual into the function's return
/// value and then only destroys locals on its way out.
fn residual_return<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, edge: &Ev) -> bool {
  let Some(next) = edge.occurrence.successor else { return false };
  let TerminatorKind::Call { ref func, destination, target: Some(mut block), .. } =
    body[next.block].terminator().kind else { return false };
  if destination.as_local() != Some(rustc_middle::mir::RETURN_PLACE)
    || !crate::facts::is_residual_conversion(tcx, func) { return false; }
  let mut visited = BTreeSet::new();
  while visited.insert(block) {
    let data = &body[block];
    if !data.statements.iter().all(|statement| matches!(statement.kind,
      StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop)) {
      return false;
    }
    match data.terminator().kind {
      TerminatorKind::Return => return true,
      TerminatorKind::Goto { target } | TerminatorKind::FalseEdge { real_target: target, .. }
      | TerminatorKind::Drop { target, .. } => block = target,
      _ => return false,
    }
  }
  false
}

fn release_after_transfer(body: &rustc_middle::mir::Body<'_>, transfer: Location, release: Occurrence) -> bool {
  // Borrowck can keep an unused binding live through the FakeRead
  // implementing the let. There is no executable use after the copy.
  release.at.block == transfer.block && release.successor == Some(release.at.successor_within_block())
    && body[transfer.block].statements.get(transfer.statement_index + 1..release.at.statement_index + 1)
      .is_some_and(|tail| tail.iter().all(|s| matches!(s.kind,
        StatementKind::FakeRead(_) | StatementKind::StorageDead(_) | StatementKind::StorageLive(_)
        | StatementKind::PlaceMention(_) | StatementKind::Nop)))
}

/// Recover the last move into the slot that releases this loan. A
/// reaching transfer path alone can also describe a copy.
fn moved_release<'e, 'tcx>(
  tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, end: &'e Ev,
) -> Option<(&'e EndPlace, &'e EndPlace)> {
  let [holder] = end.end_places.as_slice() else { return None };
  let [path] = end.transfer_paths.as_slice() else { return None };
  let [.., source, dest] = path.as_slice() else { return None };
  if &dest.place != holder { return None; }
  let (block, statement) = dest.assigned_at?;
  let st = body[rustc_middle::mir::BasicBlock::from_usize(block)].statements.get(statement)?;
  let StatementKind::Assign(pair) = &st.kind else { return None };
  let Rvalue::Use(Operand::Move(place)) = pair.1 else { return None };
  let moved = EndPlace::new(tcx, place, String::new());
  let assigned = EndPlace::new(tcx, pair.0, String::new());
  let suffix = source.place.projection.strip_prefix(moved.projection.as_slice())?;
  let target = holder.projection.strip_prefix(assigned.projection.as_slice())?;
  (moved.local == source.place.local && assigned.local == holder.local && suffix == target)
    .then_some((&source.place, holder))
}

/// A pattern can move one field out of an aggregate whose payload has
/// several reaching definitions. Each loan keeps its own definition edge
/// into the binding, although the binding has only one MIR assignment.
fn moves_payload<'tcx>(
  tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
  end: &Ev, aggregate: &EndPlace,
) -> bool {
  let [holder] = end.end_places.as_slice() else { return false };
  end.holder_transfers.iter().any(|[source, dest]| {
    if source.place.local.index() != aggregate.local || dest.place.local.index() != holder.local
      || dest.place.projection != holder.projection
      || !source.place.projection.strip_prefix(aggregate.projection.as_slice()).is_some_and(|p| !p.is_empty()) {
      return false;
    }
    let Some(store) = dest.store else { return false };
    let Some(stmt) = body[store.at.block].statements.get(store.at.statement_index) else { return false };
    let StatementKind::Assign(pair) = &stmt.kind else { return false };
    matches!(pair.1, Rvalue::Use(Operand::Move(place)) if
      source.place == crate::facts::TransientPlace::new(tcx, place) && holder.matches(tcx, pair.0))
  })
}

/// A write through this reference can finish the loan after the old value
/// has been dropped and the new value installed.
fn write_through(body: &rustc_middle::mir::Body<'_>, at: Location, holder: Local) -> bool {
  body[at.block].statements.get(at.statement_index).is_some_and(|st| {
    matches!(&st.kind, StatementKind::Assign(pair)
      if pair.0.local == holder && pair.0.projection.first() == Some(&ProjectionElem::Deref))
  })
}

fn arrow_rows<'e>(events: &'e [(usize, ExternalEvent)], map: &'e super::LineMap, rows: &mut Vec<(&'e [(usize, ExternalEvent)], &'e [ExternalEvent])>) {
  rows.extend(map.values().map(|arrows| (events, arrows.as_slice())));
  for (_, event) in events {
    if let ExternalEvent::Branch { branches, .. } = event {
      for arm in branches {
        arrow_rows(&arm.e_data, &arm.line_map, rows);
      }
    }
  }
}

impl<'a, 'tcx> ExprVisitor<'a, 'tcx> {
  /// A condition call and an edge that skips it can release the same
  /// loan at different points. Find the test on the taken edge in MIR,
  /// even when reaching it passes through another match or loop.
  pub(crate) fn nested_condition_end_needs_bypass(&self, branch: rustc_hir::HirId) -> bool {
    let Some(facts) = self.body_facts else { return false };
    if facts.dead_arms.get(&branch).is_some_and(|arms| !arms.is_empty()) { return false; }
    let body = &self.bwf.body;
    let feeds_test = |end: &Ev| {
      if !call_return(body, end) { return false; }
      let TerminatorKind::Call { destination, target: Some(next), .. } =
        body[end.location.block].terminator().kind else { return false; };
      let TerminatorKind::SwitchInt { discr, .. } = &body[next].terminator().kind else { return false; };
      discr.place() == Some(destination)
        && facts.switches.iter().any(|test| test.edge.switch == body.terminator_loc(next)
          && test.branch.is_some_and(|owner| owner != branch))
    };
    let ends = facts.rows.iter().flat_map(|row| &row.facts);
    ends.clone().any(|end| {
      let Fact::BorrowEnd { loan, .. } = end.fact else { return false };
      let bypass = crate::facts::SourceArm { branch, index: 1 };
      let [holder] = end.exact_end_places.as_slice() else { return false };
      let Some((_, borrow)) = self.bwf.borrow_set.location_map().get_index(loan) else { return false };
      end.drop_route == DropRoute::Normal && holder.projection.is_empty()
        && borrow.borrowed_place().as_local().is_some() && borrow.kind() == rustc_middle::mir::BorrowKind::Shared
        && facts.entered(end.location, end.occurrence.successor) == Some(bypass)
        && crate::facts::real_successor_blocks(body, end.location.block).into_iter().any(|taken| {
          let taken = taken.start_location();
          Some(taken) != end.occurrence.successor && ends.clone().any(|returned| {
            matches!(returned.fact, Fact::BorrowEnd { loan: other, .. } if other == loan)
              && returned.drop_route == DropRoute::Normal
              && matches!(returned.exact_end_places.as_slice(), [slot]
                if slot.local == holder.local && slot.projection == holder.projection)
              && feeds_test(returned)
              && crate::event_order::edge_dominates_use(&body.basic_blocks, end.location, taken, returned.location)
          })
        })
    })
  }

  /// An otherwise empty labeled exit needs a drawn leg when its switch
  /// releases a local loan that stays live into a call on the other leg.
  pub(crate) fn labeled_break_end_needs_arm(&self, arm: crate::facts::SourceArm) -> bool {
    let Some(facts) = self.body_facts else { return false };
    let body = &self.bwf.body;
    let ends = facts.rows.iter().flat_map(|row| &row.facts);
    ends.clone().any(|end| {
      let Fact::BorrowEnd { loan, .. } = end.fact else { return false };
      end.drop_route == DropRoute::Normal && facts.entered(end.location, end.occurrence.successor) == Some(arm)
        && self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(_, data)|
          data.borrowed_place().as_local().is_some())
        && matches!(end.end_places.as_slice(), [place] if {
          let local = Local::from_usize(place.local);
          if place.projection.is_empty() {
            body.local_decls[local].ty.is_ref()
          } else {
            self.raps.place(local, &place.name).is_some_and(|slot|
              slot.rap.is_mutref() && Self::end_slot_matches(facts, place, &slot.rap))
          }
        })
        && ends.clone().any(|other| {
          matches!(other.fact, Fact::BorrowEnd { loan: id, .. } if id == loan)
            && other.drop_route == DropRoute::Normal && call_return(body, other)
            && (end.end_places.iter().any(|place|
              !place.projection.is_empty() || body.local_decls[Local::from_usize(place.local)].ty.ref_mutability()
                == Some(rustc_hir::Mutability::Mut))
              || other.occurrence.successor.is_some_and(|next| {
                facts.switches.iter().filter_map(|test| test.branch)
                  .any(|branch| {
                    let tests = facts.tests_of(branch);
                    tests.len() > 1 && tests.iter().all(|&test| dominates(body, next, test))
                  })
              }))
            && (end.end_places == other.end_places || moved_release(self.tcx, body, other)
              .is_some_and(|(from, _)| matches!(end.end_places.as_slice(), [place] if place == from)))
            && crate::facts::real_successor_blocks(body, end.location.block).into_iter().any(|bb| {
              let to = bb.start_location();
              Some(to) != end.occurrence.successor
                && crate::event_order::edge_dominates_use(&body.basic_blocks, end.location, to, other.location)
            })
        })
    })
  }

  pub(crate) fn end_slot_matches(facts: &crate::facts::BodyFacts, place: &EndPlace, column: &ResourceAccessPoint) -> bool {
    let local = Local::from_usize(place.local);
    if column.scope_local() != Some(local) {
      return false;
    }
    if !column.is_member() { return place.projection.is_empty(); }
    facts.column_places.get(&(local, column.name().clone()))
      .is_some_and(|paths| paths.len() == 1 && paths.contains(&place.projection))
  }

  pub(super) fn common_reborrow_parent(facts: &crate::facts::BodyFacts, loans: &[usize]) -> Option<usize> {
    let mut parents = loans.iter().map(|loan| facts.definite_reborrow_sources.get(loan).copied());
    let parent = parents.next().flatten()?;
    parents.all(|other| other == Some(parent)).then_some(parent)
  }

  pub(super) fn unique_normal_release(&self, loan: usize, occurrence: Occurrence) -> bool {
    self.reference_effects.ends(loan).filter(|end| end.release && end.fact.drop_route == DropRoute::Normal)
      .all(|end| end.fact.occurrence == occurrence)
  }

  fn moved_call_result_slot(
    &self, facts: &'a crate::facts::BodyFacts, end: Boundary<'a>, holder: &ResourceAccessPoint,
  ) -> Option<&'a EndPlace> {
    let body = &self.bwf.body;
    let mut results = self.reference_effects.ends(end.loan).filter_map(|stop| {
      if stop.release || stop.fact.drop_route != DropRoute::Normal { return None; }
      let [source] = stop.fact.end_places.as_slice() else { return None };
      if !Self::end_slot_matches(facts, source, holder) { return None; }
      let call = body.terminator_loc(stop.fact.location.block);
      if stop.fact.occurrence.successor != Some(call) || !moved_call_operand(self.tcx, body, call, source) {
        return None;
      }
      let TerminatorKind::Call { destination, target: Some(next), .. } = body[call.block].terminator().kind
      else { return None };
      if !dominates(body, next.start_location(), end.fact.location) { return None; }
      let relationship = facts.call_relationships.call(call)?;
      let result = relationship.holders.as_ref()?.result.as_ref()?;
      if !result.argument_loans.contains(&end.loan) { return None; }
      // A subsequent call can end the restriction through a reborrow
      // of the result. Check the result's definition and the MIR
      // operand before using it in place of the moved-from slot.
      let reborrows_result = |slot: &EndPlace| {
        if !slot.matches(self.tcx, destination) || next != end.fact.location.block || !call_return(body, end.fact)
          || body.basic_blocks.predecessors()[next].iter().any(|&pred| pred != call.block
            && crate::facts::real_successor_blocks(body, pred).contains(&next))
          || !self.bwf.borrow_set.location_map().get_index(end.loan).is_some_and(|(_, borrow)|
            relationship.return_lender.as_ref().is_some_and(|lender| lender.matches(self.tcx, borrow.borrowed_place())))
        {
          return false;
        }
        let TerminatorKind::Call { args, .. } = &body[next].terminator().kind else { return false; };
        args.iter().filter_map(|arg| arg.node.place()).any(|argument| {
          let Some((issue, place)) = crate::facts::call_wording::operand_borrow(body, end.fact.location, argument)
          else { return false; };
          if issue.block != next || place.local.index() != slot.local || place.projection.as_slice() != [ProjectionElem::Deref] {
            return false;
          }
          body[next].statements.iter().enumerate().all(|(index, stmt)| {
            index == issue.statement_index || matches!(stmt.kind,
              StatementKind::FakeRead(_) | StatementKind::StorageLive(_) | StatementKind::StorageDead(_)
              | StatementKind::PlaceMention(_) | StatementKind::Nop)
          }) && self.bwf.borrow_set.location_map().get_index_of(&issue).is_some_and(|child|
            self.reference_effects.ends(child).any(|release| release.release
              && release.fact.drop_route == DropRoute::Normal && release.fact.occurrence == end.fact.occurrence))
        })
      };
      let mut slots = result.slots.iter().filter(|slot| slot.loans.contains(&end.loan)
        && !Self::end_slot_matches(facts, &slot.place, holder)
        && (end.fact.wording_end_places.contains(&slot.place)
          || facts.call_result_ends.get(&end.key()).is_some_and(|places| places.contains(&slot.place))
          || reborrows_result(&slot.place)));
      slots.next().filter(|_| slots.next().is_none()).map(|slot| &slot.place)
    });
    results.next().filter(|_| results.next().is_none())
  }

  /// Several definitions can reach a reference before a fork. If one
  /// leg overwrites the slot and the sibling passes its old value to a
  /// call, the slot ends each incoming generation at the same two edges.
  fn overwritten_fork_generations(
    &self, facts: &crate::facts::BodyFacts, holder: &ResourceAccessPoint, loans: &[usize],
    entry: &Ev, returned: &Ev,
  ) -> Option<BTreeMap<Occurrence, Vec<Boundary<'a>>>> {
    let local = holder.ref_local()?;
    let successor = entry.occurrence.successor?;
    let body = &self.bwf.body;
    let mut stores = self.reference_effects.stores.values().filter(|store| {
      store.destination.as_local() == Some(local)
        && matches!(&store.fact.fact, Fact::Repoint { definitions, maybe_uninitialized: false, .. } if definitions.len() > 1)
        && store.incoming.is_some_and(|old| old.len() == loans.len() && loans.iter().all(|id| old.contains(id))
          && old.iter().all(|id| !store.installed.contains(id)))
        && crate::event_order::edge_dominates_use(
          &body.basic_blocks, entry.occurrence.at, successor, store.fact.occurrence.at)
    });
    let store = stores.next().filter(|_| stores.next().is_none())?;
    let mut placements = BTreeMap::<_, Vec<_>>::new();
    for &loan in store.incoming? {
      let ends: Vec<_> = self.reference_effects.ends(loan).filter(|end| end.release && end.fact.drop_route == DropRoute::Normal).collect();
      if ends.len() != 2 { return None; }
      for edge in [entry, returned] {
        let end = ends.iter().find(|end| end.fact.occurrence == edge.occurrence)?;
        if !matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder)) {
          return None;
        }
        placements.entry(edge.occurrence).or_default().push(*end);
      }
    }
    Some(placements)
  }

  /// An end template can summarize two generations of the same slot.
  /// Separate them when the first has already ended before the fork
  /// and the replacement's entire loan belongs to one arm.
  fn independent_generation_ends(
    &self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>,
    template: &ExternalEvent, holder: &ResourceAccessPoint, lender: &ResourceAccessPoint,
    origin: &Path, loans: &[usize],
  ) -> Option<Vec<(Site, Vec<Boundary<'a>>)>> {
    let [_, _] = loans else { return None };
    let recorded = self.drawn_references.ends.get(&template.get_id())?;
    let body = &self.bwf.body;
    let local = lender.owner_local()?;
    let placed: Option<Vec<_>> = loans.iter().map(|&loan| {
      let (issued, borrow) = self.bwf.borrow_set.location_map().get_index(loan)?;
      if borrow.borrowed_place().as_local() != Some(local) { return None; }
      let mut ends = self.reference_effects.ends(loan).filter(|end| end.release);
      let end = ends.next().filter(|_| ends.next().is_none())?;
      let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
      if end.fact.drop_route != DropRoute::Normal || !facts.usable_after_release.contains(&end.key())
        || !super::dominates(body, *issued, end.fact.location)
        || !matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder))
        || !recorded.iter().any(|boundary| boundary.release && boundary.key() == end.key())
      {
        return None;
      }
      let (site, entry) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
      (!entry).then_some((site, end, *issued))
    }).collect();
    let placed = placed?;
    let [first, second] = placed.as_slice() else { return None };
    let (old, new) = if first.0.path == *origin { (first, second) } else { (second, first) };
    let [(branch, arm)] = new.0.path.strip_prefix(origin.as_slice())? else { return None };
    let Some((_, ExternalEvent::Branch { branches, branch_type, .. })) =
      branch_at(self.preprocessed_events, *branch, &mut Vec::new()) else { return None };
    let source = branches[*arm].source?;
    let next = old.1.fact.occurrence.successor?;
    let tests = switches.get(branch).filter(|tests| !tests.is_empty())?;
    if old.0.path != *origin || matches!(branch_type, BranchType::Loop(..))
      || !tests.iter().all(|&test| super::dominates(body, next, test))
      || ![new.2, new.1.fact.location].into_iter().all(|at|
        crate::facts::location_arms(self.tcx, body, facts, at).contains(&source))
    {
      return None;
    }
    Some(placed.into_iter().map(|(site, end, _)| (site, vec![end])).collect())
  }

  fn place_generation_ends(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let body = &self.bwf.body;
    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut put = Vec::new();
    for (row, template, path) in slots {
      let ExternalEvent::StaticDie { from: ResourceTy::Value(holder), to: ResourceTy::Value(lender),
        exhaustion, still_borrowed_by, .. } = &template else { continue };
      if !exhaustion.is_empty() || !still_borrowed_by.is_empty() || holder.is_member() || lender.is_member() { continue; }
      let id = template.get_id();
      let loans = &self.end_loans[&id];
      let [first, _, ..] = loans.as_slice() else { continue };
      if !loans.iter().any(|&loan| self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(_, data)|
        data.borrowed_place().as_local().is_some_and(|local| Some(local) == lender.owner_local()))) {
        continue;
      }
      let placed = self.independent_generation_ends(facts, switches, &template, holder, lender, &path, loans).or_else(|| {
        let boundaries: Vec<_> = self.reference_effects.ends(*first)
          .filter(|end| end.release && end.fact.drop_route == DropRoute::Normal).collect();
        let [left, right] = boundaries.as_slice() else { return None };
        let (entry, returned) = if call_return(body, right.fact) { (left, right) } else { (right, left) };
        if !call_return(body, returned.fact) || call_return(body, entry.fact) { return None; }
        let site = |end: &Boundary<'_>| {
          let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { unreachable!() };
          let (mut site, entry) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
          if entry { site.row = end.row; }
          site
        };
        let before_store = site(entry);
        let after_call = site(returned);
        let [(branch, arm)] = before_store.path.strip_prefix(path.as_slice())? else { return None };
        if !matches!(after_call.path.strip_prefix(path.as_slice()), Some([(id, other)])
          if id == branch && other != arm) {
          return None;
        }
        let mut generations = self.overwritten_fork_generations(facts, holder, loans, entry.fact, returned.fact)?;
        Some([(before_store, entry), (after_call, returned)].into_iter().map(|(site, end)|
          (site, generations.remove(&end.fact.occurrence).unwrap())).collect())
      });
      let Some(mut placed) = placed else { continue };
      let template_loans = loans.clone();
      placed.sort_by_key(|(site, _)| site.row != row);
      removed.insert(id);
      for (i, (site, ends)) in placed.into_iter().enumerate() {
        let mut event = template.clone();
        let loans = template_loans.iter().copied().filter(|id| ends.iter().any(|end| end.loan == *id)).collect();
        identify_end(&mut event, i != 0, loans, self.unique_id, &mut self.end_loans);
        self.row_layout.record_arm_point(event.get_id(), ends[0].fact);
        self.drawn_references.ends.insert(event.get_id(), ends);
        let reserve = i == 0 && site.row == row;
        if reserve { reserved.insert(id); }
        let stack = reserve && self.event_line_map.get(&row).is_some_and(|arrows| arrows.len() > 1);
        put.push((site, event, stack));
      }
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// The last holder can differ between sibling arms. Place the two
  /// releases and the unused copies' stops as one unit.
  fn place_switched_copy_ends(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let mut templates = BTreeMap::<_, Vec<_>>::new();
    for (row, event, path) in &slots {
      if path.is_empty() && matches!(event, ExternalEvent::StaticDie { from: ResourceTy::Value(holder), exhaustion, still_borrowed_by, .. }
        if holder.is_ref() && holder.scope_local().is_some() && exhaustion.is_empty() && still_borrowed_by.is_empty())
      {
        templates.entry(self.end_loans[&event.get_id()].clone()).or_default().push((*row, event));
      }
    }

    let body = &self.bwf.body;
    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut put = Vec::new();
    for (loans, templates) in templates {
      let [(_, left), (_, right)] = templates.as_slice() else { continue };
      let anonymous_lenders = [left, right].iter().all(|event| {
        let (from, to) = endpoints(event);
        matches!(to, ResourceTy::Deref(holder) if from.extract_rap() == Some(holder))
      });
      if endpoints(left) == endpoints(right) || (endpoints(left).1 != endpoints(right).1 && !anonymous_lenders) {
        continue;
      }
      let template_for = |place: &EndPlace| templates.iter().copied().find(|(_, e)|
        endpoints(e).0.extract_rap().is_some_and(|holder| Self::end_slot_matches(facts, place, holder)));
      let selected_ends = |loan| self.reference_effects.ends(loan).filter(|end| end.release
        || facts.entered(end.fact.location, end.fact.occurrence.successor).is_some());
      let ends: Vec<_> = selected_ends(loans[0]).collect();
      let pairs: Option<Vec<_>> = ends.iter().filter(|end| !end.release && (!anonymous_lenders
        || matches!(end.fact.end_places.as_slice(), [place] if template_for(place).is_some())))
        .map(|stop| {
        let Fact::HoldEnd { to_line, .. } = stop.fact.fact else { return None };
        let [unused] = stop.fact.end_places.as_slice() else { return None };
        let [last] = stop.fact.continuing_places.as_slice() else { return None };
        let successor = stop.fact.occurrence.successor?;
        let mut returns = ends.iter().filter(|end| end.release && call_return(body, end.fact)
          && end.fact.end_places.as_slice() == std::slice::from_ref(last)
          && crate::event_order::edge_dominates_use(&body.basic_blocks,
            stop.fact.occurrence.at, successor, end.fact.occurrence.at));
        let release = returns.next().filter(|_| returns.next().is_none())?;
        let Fact::BorrowEnd { to_line: after, .. } = release.fact.fact else { return None };
        let (mut entry, enters) = self.normal_fork_site(facts, switches, stop.row, stop.fact, to_line);
        let (site, _) = self.normal_fork_site(facts, switches, release.row, release.fact, after);
        let [(branch, arm)] = site.path.as_slice() else { return None };
        if !enters || entry.path != site.path { return None; }
        let Some((_, ExternalEvent::Branch { branches, branch_type, .. })) =
          branch_at(self.preprocessed_events, *branch, &mut Vec::new()) else { return None };
        if matches!(branch_type, BranchType::Loop(..)) { return None; }
        entry.row = stop.row;
        entry.before = branches[*arm].e_data.first().map(|(_, event)| event.get_id());
        Some((entry, site, *stop, *release, template_for(unused)?, template_for(last)?))
      }).collect();
      let Some(pairs) = pairs else { continue };
      let [first, second] = pairs.as_slice() else { continue };
      if first.0.path[0].0 != second.0.path[0].0 || first.0.path == second.0.path
        || first.2.fact.occurrence.at != second.2.fact.occurrence.at
        || first.4.1 != second.5.1 || second.4.1 != first.5.1
      {
        continue;
      }
      let paired = [first.2, first.3, second.2, second.3];
      // An inserted reborrow can add a compiler restriction to the same
      // reference. Every restriction must agree on these slots and edges.
      let mut boundaries = BTreeMap::<_, Vec<_>>::new();
      if !loans.iter().all(|&loan| {
        let others: Vec<_> = selected_ends(loan).collect();
        if anonymous_lenders {
          // An undisplayed residual can end both references before the
          // fork. A release from a different slot has its own template.
          let finishes_before_fork = |end: &Boundary<'_>| {
            let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
            if !end.fact.end_places.is_empty() && end.fact.end_places.iter().all(|p| template_for(p).is_none()) {
              return true;
            }
            let (site, _) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
            site.path.is_empty() && residual_return(self.tcx, body, end.fact)
          };
          if !others.iter().filter(|end| !paired.iter().any(|p|
            p.fact.occurrence == end.fact.occurrence && p.release == end.release))
            .all(finishes_before_fork) { return false; }
        } else if others.len() != paired.len() {
          return false;
        }
        paired.iter().all(|end| {
          let mut matches = others.iter().filter(|other| other.release == end.release
            && other.fact.drop_route == DropRoute::Normal && other.fact.occurrence == end.fact.occurrence
            && other.fact.end_places == end.fact.end_places && other.fact.continuing_places == end.fact.continuing_places);
          let Some(other) = matches.next().filter(|_| matches.next().is_none()) else { return false };
          boundaries.entry((end.fact.occurrence, end.release)).or_default().push(*other);
          true
        })
      }) { continue; }
      for (entry, site, stop, release, (_, unused), (row, last)) in pairs {
        let id = last.get_id();
        removed.insert(id);
        self.row_layout.record_arm_point(id, release.fact);
        self.drawn_references.ends.insert(id, boundaries[&(release.fact.occurrence, true)].clone());
        let reserve = row == site.row;
        if reserve { reserved.insert(id); }
        let stack = reserve && self.event_line_map.get(&row).is_some_and(|arrows| arrows.len() > 1);
        put.push((site, last.clone(), stack));

        let mut event = ExternalEvent::RefDie { slot: unused.end_slot().unwrap(), id: unused.get_id(),
          from: endpoints(unused).0.clone(), to: endpoints(unused).1.clone(), num_curr_borrowers: 1 };
        identify_end(&mut event, true, loans.clone(), self.unique_id, &mut self.end_loans);
        let id = event.get_id();
        self.row_layout.record_arm_point(id, stop.fact);
        self.drawn_references.ends.insert(id, boundaries[&(stop.fact.occurrence, false)].clone());
        let stopped = styled_name_html(&endpoints(unused).0.name());
        let continuing = styled_name_html(&endpoints(last).0.name());
        self.row_layout.holder_handoff_titles.insert(id, format!(
          "{stopped} has no further use of this reference on this path. The shared borrow continues through {continuing} until its call returns."));
        put.push((entry, event, false));
      }
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// One arm transfers a projected holder by moving its containing value.
  /// The other arm bypasses the move and releases through the old slot.
  fn place_moved_field_fork_ends(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let body = &self.bwf.body;
    let mut removed = BTreeSet::new();
    let mut put = Vec::new();
    for (row, event, path) in &slots {
      let (ResourceTy::Value(holder), to) = endpoints(event) else { continue };
      let id = event.get_id();
      if !holder.is_member() || !holder.is_ref() || !matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. }) {
        continue;
      }
      let &[loan] = self.end_loans[&id].as_slice() else { continue };
      let ends: Vec<_> = self.reference_effects.ends(loan)
        .filter(|e| e.release && e.fact.drop_route == DropRoute::Normal).collect();
      let [first, second] = ends.as_slice() else { continue };
      let belongs = |p: &EndPlace| Self::end_slot_matches(facts, p, holder);
      let (bypass, release) = if matches!(first.fact.end_places.as_slice(), [place] if belongs(place)) {
        (*first, *second)
      } else if matches!(second.fact.end_places.as_slice(), [place] if belongs(place)) {
        (*second, *first)
      } else {
        continue;
      };
      let Some((source, dest)) = moved_release(self.tcx, body, release.fact) else { continue };
      if !belongs(source) || !call_return(body, release.fact) { continue; }
      let Fact::BorrowEnd { to_line, .. } = bypass.fact.fact else { continue };
      let Fact::BorrowEnd { to_line: next, .. } = release.fact.fact else { continue };
      let (site, entry) = self.normal_fork_site(facts, switches, bypass.row, bypass.fact, to_line);
      let (other, _) = self.normal_fork_site(facts, switches, release.row, release.fact, next);
      let Some((&(branch, arm), parent)) = site.path.split_last() else { continue };
      if !entry || parent != path || !matches!(other.path.strip_prefix(parent), Some([(id, other_arm)])
        if *id == branch && *other_arm != arm) {
        continue;
      }
      let mut returns = slots.iter().filter(|(row, event, path)| {
        matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
          && endpoints(event).1 == to && self.end_loans[&event.get_id()] == [loan]
          && endpoints(event).0.extract_rap().is_some_and(|rap| Self::end_slot_matches(facts, dest, rap))
          && other.matches(self.preprocessed_events, path, *row, event.get_id())
      });
      let Some((_, returned, _)) = returns.next().filter(|_| returns.next().is_none()) else { continue };
      let return_id = returned.get_id();
      self.row_layout.record_arm_point(id, bypass.fact);
      self.row_layout.record_arm_point(return_id, release.fact);
      self.drawn_references.ends.insert(id, vec![bypass]);
      self.drawn_references.ends.insert(return_id, vec![release]);
      removed.insert(id);
      put.push((site, event.clone(), *row));
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &BTreeSet::new());
    for (site, event, original_row) in put {
      let stack = site.row == original_row && self.event_line_map.get(&original_row).is_some_and(|arrows| !arrows.is_empty());
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// An iterator's exhausted path and a sibling call using the original
  /// reference can end the same caller loan. The reference's caller slot
  /// still identifies it when the exhausted iterator has no named holder.
  /// An enclosing fork can skip the loop or let its own exit end the loan.
  fn place_fork_exhaustion_ends(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    use crate::facts::LoopEdgeKind;

    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let body = &self.bwf.body;
    let mut removed = BTreeSet::new();
    let mut put = Vec::new();
    for (row, event, path) in slots {
      let (ExternalEvent::StaticDie { from: ResourceTy::Value(holder), to, exhaustion, still_borrowed_by, .. }
        | ExternalEvent::MutableDie { from: ResourceTy::Value(holder), to, exhaustion, still_borrowed_by, .. }) = &event else { continue };
      let id = event.get_id();
      if exhaustion.is_empty() {
        if let Some((site, ends)) = self.repointed_loop_release_site(facts, switches, &event, &path) {
          self.row_layout.record_arm_point(id, ends[0].fact);
          self.drawn_references.ends.insert(id, ends);
          removed.insert(id);
          put.push((site, event));
        }
        continue;
      }
      let [exhaustion] = exhaustion.as_slice() else { continue };
      let &[loan] = self.end_loans[&id].as_slice() else { continue };
      let Some(loop_state) = facts.loops.get(&exhaustion.target) else { continue };
      let caller = matches!(to, ResourceTy::Caller);
      if !caller && !matches!(to, ResourceTy::Value(lender) if !lender.is_ref() && !lender.is_member()
        && still_borrowed_by.is_empty()
        && self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(_, borrow)|
          borrow.borrowed_place().as_local().is_some_and(|local| Some(local) == lender.owner_local())))
      {
        continue;
      }
      let ends = || self.reference_effects.ends(loan).filter(|end| {
        let matches_slot = if caller {
          end.fact.caller_slot.as_ref().is_some_and(|p| Self::end_slot_matches(facts, p, holder))
        } else {
          matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder))
            && facts.usable_after_release.contains(&end.key())
        };
        end.release && end.fact.drop_route == DropRoute::Normal && matches_slot
      });
      if !caller && (ends().count() != 2 || self.reference_effects.ends(loan).filter(|end| end.release).count() != 2) {
        continue;
      }
      let mut exhausted = ends().filter(|end| {
        let Some(successor) = end.fact.occurrence.successor else { return false };
        // The release can precede the iterator's drop on the None path.
        // That edge is reachable from the loop head and cannot take it
        // to another iteration.
        let on_exhaustion = !caller && normal_reaches(body, loop_state.at, end.fact.location)
          && !normal_reaches(body, successor, loop_state.at);
        loop_state.edges.iter().any(|edge| edge.kind == LoopEdgeKind::Exhaustion && edge.runs
          && (on_exhaustion || caller && successor.block == edge.from.block)
          && crate::event_order::edge_dominates_use(&body.basic_blocks, end.fact.occurrence.at, successor, edge.from))
      });
      let Some(exhausted) = exhausted.next().filter(|_| exhausted.next().is_none()) else { continue };
      let closing_row = exhaustion.closing_row;
      let (close, _) = self.normal_fork_site(facts, switches, closing_row, exhausted.fact, closing_row);
      if caller && close.matches(self.preprocessed_events, &path, row, id) {
        self.row_layout.record_arm_point(id, exhausted.fact);
        self.drawn_references.ends.insert(id, vec![exhausted]);
        continue;
      }
      let Some((&(branch, arm), parent)) = close.path.split_last() else { continue };
      if path != parent || !matches!(branch_at(self.preprocessed_events, branch, &mut Vec::new()),
        Some((_, ExternalEvent::Branch { branches, .. })) if branches.len() == 2) {
        continue;
      }
      let mut siblings = ends().filter_map(|end| {
        let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
        if caller && (!call_return(body, end.fact) || end.fact.end_places.as_slice() != end.fact.caller_slot.as_slice()) {
          return None;
        }
        let (site, entry) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
        if !caller && !entry { return None; }
        matches!(site.path.strip_prefix(parent), Some([(id, other_arm)]) if *id == branch && *other_arm != arm)
          .then_some((site, end))
      });
      let Some((site, sibling)) = siblings.next().filter(|_| siblings.next().is_none()) else { continue };
      if ends().any(|end| end.key() != sibling.key() && !super::dominates(body, loop_state.at, end.fact.location)) {
        continue;
      }
      let mut release = event.clone();
      match &mut release {
        ExternalEvent::StaticDie { exhaustion, .. } | ExternalEvent::MutableDie { exhaustion, .. } => exhaustion.clear(),
        _ => unreachable!(),
      }
      identify_end(&mut release, true, vec![loan], self.unique_id, &mut self.end_loans);
      self.row_layout.record_arm_point(release.get_id(), sibling.fact);
      self.drawn_references.ends.insert(release.get_id(), vec![sibling]);
      self.row_layout.record_arm_point(id, exhausted.fact);
      self.drawn_references.ends.insert(id, vec![exhausted]);
      removed.insert(id);
      put.extend([(close, event), (site, release)]);
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &BTreeSet::new());
    for (site, event) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), false);
    }
  }

  /// A replacement can introduce both a tracked borrow and the reference
  /// derived from it. If they both end on the same loop exit, the two
  /// restrictions belong to a single mark after the loop.
  fn repointed_loop_release_site(
    &self, facts: &crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>,
    event: &ExternalEvent, origin: &Path,
  ) -> Option<(Site, Vec<Boundary<'a>>)> {
    use crate::facts::{LoopEdgeKind, SegmentPoint};

    let ExternalEvent::StaticDie { from: ResourceTy::Value(holder), to: ResourceTy::Deref(lender), still_borrowed_by, id, .. }
      = event else { return None };
    let (slot, owner) = (holder.ref_local()?, lender.owner_local()?);
    let body = &self.bwf.body;
    if !still_borrowed_by.is_empty() || lender.is_member() || !body.local_decls[owner].ty.is_box() {
      return None;
    }
    let loans = self.end_loans.get(id)?;
    if loans.len() < 2 || !loans.iter().all(|&loan| {
      let place = self.bwf.borrow_set.location_map().get_index(loan)
        .filter(|(_, borrow)| borrow.kind() == rustc_middle::mir::BorrowKind::Shared)
        .map(|(_, borrow)| borrow.borrowed_place())
        .or_else(|| {
          let issued = facts.loans.iter().find(|info| info.loan == loan && info.source == "untracked")?.issue?;
          let StatementKind::Assign(pair) = &body[issued.block].statements.get(issued.statement_index)?.kind else { return None };
          let Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Shared, place) = pair.1 else { return None };
          Some(place)
        });
      place.is_some_and(|place| {
        let place = crate::facts::resolve_temp_deref(self.tcx, body, place);
        place.local == owner && place.projection.as_slice() == [ProjectionElem::Deref]
      })
    }) {
      return None;
    }
    let ends = self.drawn_references.ends.get(id)?;
    let first = ends.first()?;
    let occurrence = first.fact.occurrence;
    let to = occurrence.successor?;
    if ends.iter().map(|end| end.loan).collect::<BTreeSet<_>>().into_iter().ne(loans.iter().copied())
      || !ends.iter().all(|end| end.release && end.fact.occurrence == occurrence
      && end.fact.drop_route == DropRoute::Normal && self.unique_normal_release(end.loan, occurrence)
      && matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder)))
    {
      return None;
    }
    let mut stores = self.reference_effects.stores.values().filter(|store|
      store.destination.as_local() == Some(slot) && loans.iter().all(|id| store.installed.contains(id))
        && store.incoming.is_some_and(|old| !old.is_empty() && loans.iter().all(|id| !old.contains(id))));
    let store = stores.next().filter(|_| stores.next().is_none())?;
    let state = facts.segment_points.get(&SegmentPoint::Edge { from: occurrence.at, to })?;
    if state.locals.get(lender.name()) != Some(&Some(owner)) || state.state.get(lender.name()) != Some(&"own")
      || state.parts.contains_key(lender.name())
      || state.lent.get(lender.name()).is_some_and(|lent| !lent.is_empty()) {
      return None;
    }
    let mut loops = facts.loops.iter().filter(|(_, state)| {
      dominates(body, store.fact.location, state.at) && normal_reaches(body, state.at, occurrence.at)
        && !normal_reaches(body, to, state.at)
        && state.edges.iter().any(|edge| edge.kind == LoopEdgeKind::Exhaustion && edge.runs
          && crate::event_order::edge_dominates_use(&body.basic_blocks, occurrence.at, to, edge.from))
    });
    let (&loop_id, _) = loops.next().filter(|_| loops.next().is_none())?;
    let row = crate::expr_visitor_utils::span_end_line(&self.tcx.hir_span(loop_id), &self.tcx);
    let (site, _) = self.normal_fork_site(facts, switches, row, first.fact, row);
    (site.path.starts_with(origin) && site.path.len() > origin.len()).then(|| (site, ends.clone()))
  }

  /// The same shared loan can stay in the original slot on one leg
  /// and be used through a copy on another. The copy's release accounts
  /// for the loan on that leg. The original slot gets only a holder stop.
  fn place_forked_copies(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut put = Vec::new();
    for (row, template, origin) in &slots {
      if !origin.is_empty()
        || !matches!(template, ExternalEvent::StaticDie { exhaustion, still_borrowed_by, .. }
          if exhaustion.is_empty() && still_borrowed_by.is_empty())
      {
        continue;
      }
      let (ResourceTy::Value(holder), to) = endpoints(template) else { continue };
      let Some(lender) = to.extract_rap() else { continue };
      let parent = lender.ref_local();
      let owner = lender.owner_local().filter(|_| !lender.is_member());
      if parent.is_none() && owner.is_none() { continue; }
      let id = template.get_id();
      if removed.contains(&id) { continue; }
      let loans = &self.end_loans[&id];
      let body = &self.bwf.body;
      let mut infos = facts.loans.iter().filter(|loan| loans.contains(&loan.loan));
      let Some(first) = infos.next() else { continue };
      let parent_loan = parent.and_then(|parent| Some((parent, Self::common_reborrow_parent(facts, loans)?)));
      let borrows_lender = |loan: &crate::facts::LoanInfo| {
        if let Some(owner) = owner {
          return loan.kind == "shared" && loans == &[loan.loan]
            && self.bwf.borrow_set.location_map().get_index(loan.loan)
              .is_some_and(|(_, data)| data.borrowed_place().as_local() == Some(owner));
        }
        let Some(parent) = parent else { return false };
        if loan.kind != "shared" || loan.lender_local != Some(parent) { return false; }
        let Some(at) = loan.issue else { return false };
        let Some(st) = body[at.block].statements.get(at.statement_index) else { return false };
        let StatementKind::Assign(pair) = &st.kind else { return false };
        let Rvalue::Ref(_, _, place) = pair.1 else { return false };
        let place = crate::facts::resolve_temp_deref(self.tcx, body, place);
        place.local == parent && place.projection.as_slice() == [ProjectionElem::Deref]
      };
      if !borrows_lender(first) || !infos.all(borrows_lender) { continue; }
      let mut destinations = BTreeMap::<_, Vec<_>>::new();
      let mut releases = BTreeMap::new();
      let mut handoffs = BTreeMap::new();
      let mut copy_releases = BTreeMap::<_, Vec<_>>::new();
      let initialization = holder.ref_local()
        .filter(|&local| local.index() > body.arg_count && body.local_decls[local].mutability.is_not())
        .and_then(|local| {
          let mut inits = facts.rows.iter().flat_map(|row| &row.facts).filter(|event| {
            event.place_local == Some(local) && matches!(event.fact, Fact::Init { .. })
          });
          inits.next().filter(|_| inits.next().is_none()).map(|event| event.location)
        });
      let ends = loans.iter().flat_map(|&loan| self.reference_effects.ends(loan)).filter(|end| end.release);
      let complete = ends.into_iter().all(|end| {
        let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
        // A pattern can release the borrow on a path that never receives
        // the binding. That edge cannot belong to this holder's template.
        if end.fact.drop_route == DropRoute::Normal && end.fact.end_places.is_empty()
          && initialization.is_some_and(|at| !normal_reaches(body, at, end.fact.location)) {
          return true;
        }
        if end.fact.drop_route != DropRoute::Normal
          || owner.is_some() && !facts.usable_after_release.contains(&end.key()) {
          return false;
        }
        let (mut site, entry) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
        let Some(&(branch, arm)) = site.path.last() else { return false };
        let Some((_, ExternalEvent::Branch { branch_type, branches, .. })) =
          branch_at(self.preprocessed_events, branch, &mut Vec::new())
        else { return false };
        if matches!(branch_type, BranchType::Loop(..)) || branches.iter().any(|arm| arm.decl_vars.contains(holder)) {
          return false;
        }
        if matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder)) {
          if entry {
            site.row = branch_type.get_start_end(arm).0;
            site.before = branches[arm].e_data.first().map(|(_, e)| e.get_id());
          }
          if releases.insert(end.fact.occurrence, site.clone()).is_some_and(|prior| prior != site) {
            return false;
          }
          destinations.entry((site, false)).or_default().push(end);
          return true;
        }
        // The fact's reaching definition must be a copy from the
        // original slot into the very slot that releases the borrow.
        let [place] = end.fact.end_places.as_slice() else { return false };
        let [path] = end.fact.transfer_paths.as_slice() else { return false };
        let [.., source, dest] = path.as_slice() else { return false };
        if !Self::end_slot_matches(facts, &source.place, holder) || dest.place != *place { return false; }
        let Some((block, statement_index)) = dest.assigned_at else { return false };
        let at = Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index };
        if !body[at.block].statements.get(at.statement_index).is_some_and(|st|
          matches!(&st.kind, StatementKind::Assign(pair) if place.matches(self.tcx, pair.0)
            && matches!(pair.1, Rvalue::Use(Operand::Copy(src)) if source.place.matches(self.tcx, src))))
        {
          return false;
        }
        let Some(events) = events_at(self.preprocessed_events, &site.path) else { return false };
        let mut returns = events.iter().filter(|(row, event)| matches!(event, ExternalEvent::StaticDie { .. })
          && endpoints(event).1 == to
          && endpoints(event).0.extract_rap().is_some_and(|r| Self::end_slot_matches(facts, place, r))
          && site.matches(self.preprocessed_events, &site.path, *row, event.get_id())
          && self.end_loans.get(&event.get_id()).is_some_and(|ids| ids.contains(&end.loan)));
        let Some((_, returned)) = returns.next().filter(|_| returns.next().is_none()) else { return false };
        let returned = returned.get_id();
        if self.row_layout.arm_end_occurrences.get(&returned).is_some_and(|edge| *edge != end.fact.occurrence)
        {
          return false;
        }
        let mut holds = self.reference_effects.ends(end.loan).filter(|boundary| !boundary.release
          && boundary.fact.drop_route == DropRoute::Normal
          && boundary.fact.occurrence.at == at
          && boundary.fact.end_places.contains(&source.place) && boundary.fact.continuing_places.contains(place));
        let Some(hold) = holds.next().filter(|_| holds.next().is_none()) else { return false };
        let Fact::HoldEnd { to_line, .. } = hold.fact.fact else { return false };
        let (destination, _) = self.normal_fork_site(facts, switches, hold.row, hold.fact, to_line);
        if destination.path != site.path { return false; }
        if releases.insert(end.fact.occurrence, site.clone()).is_some_and(|prior| prior != site) {
          return false;
        }
        let on_copy = release_after_transfer(body, at, end.fact.occurrence);
        if handoffs.insert(destination.clone(), (place, on_copy)).is_some_and(|other| other != (place, on_copy)) {
          return false;
        }
        copy_releases.entry(returned).or_default().push(end);
        destinations.entry((destination, true)).or_default().push(hold);
        true
      });
      if !complete || handoffs.is_empty() || destinations.values().any(|ends|
        ends.iter().any(|end| end.fact.occurrence != ends[0].fact.occurrence))
        || copy_releases.values().any(|ends| ends.iter().any(|end| end.fact.occurrence != ends[0].fact.occurrence))
      {
        continue;
      }

      for (id, ends) in copy_releases {
        let fact = ends[0].fact;
        self.row_layout.record_arm_point(id, fact);
        // All these loans borrow the same whole referent of `parent`.
        self.row_layout.copy_release_movement.insert(id,
          crate::svg_generator::hover_messages::borrow_end_movement(first.borrowed_noun()));
        self.drawn_references.ends.insert(id, ends);
      }
      removed.insert(id);
      let mut destinations: Vec<_> = destinations.into_iter().collect();
      destinations.sort_by_key(|((site, stop), _)| (*stop, site.row != *row));
      for (i, ((site, stop), ends)) in destinations.into_iter().enumerate() {
        let mut event = if stop {
          ExternalEvent::RefDie { slot: template.end_slot().unwrap(), from: ResourceTy::Value(holder.clone()),
            to: to.clone(), id, num_curr_borrowers: 1 }
        } else {
          template.clone()
        };
        let loans = ends.iter().map(|end| end.loan).collect::<BTreeSet<_>>().into_iter().collect();
        identify_end(&mut event, i > 0, loans, self.unique_id, &mut self.end_loans);
        if let Some((place, on_copy)) = handoffs.get(&site).filter(|_| stop) {
          let name = styled_name_html(holder.name());
          let copy = styled_name_html(&place.name);
          let lesson = if *on_copy {
            let mut text = format!("{copy} receives a copy of {name}. The shared borrow ends on this statement.");
            if owner.is_some() {
              let noun = if lender.drops_nothing() { "value" } else { "resource" };
              text.push_str(&format!(" Ending the borrow doesn't move the {noun}."));
            }
            text
          } else {
            format!("The shared borrow continues through {copy}.")
          };
          self.row_layout.holder_handoff_titles.insert(event.get_id(),
            format!("{name} has no further use of this reference on this path. {lesson}"));
          self.row_layout.fork_copy_stops.insert(event.get_id(), *on_copy);
        }
        self.row_layout.record_arm_point(event.get_id(), ends[0].fact);
        self.drawn_references.ends.insert(event.get_id(), ends);
        let reserve = i == 0 && !stop && site.row == *row;
        if reserve { reserved.insert(id); }
        let stack = reserve && self.event_line_map.get(row).is_some_and(|arrows| arrows.len() > 1);
        put.push((site, event, stack));
      }

      // On either leg the original reference's loan can end on the
      // same occurrence as its child. A matching lender or source row
      // would not prove that the reference carried this parent's loan.
      let Some((parent, parent_loan)) = parent_loan else { continue };
      let mut parents = slots.iter().filter(|(_, event, path)| path.is_empty()
        && !removed.contains(&event.get_id())
        && endpoints(event).0.extract_rap().and_then(|r| r.ref_local()) == Some(parent)
        && self.end_loans[&event.get_id()] == [parent_loan]);
      let Some((parent_row, template, _)) = parents.next().filter(|_| parents.next().is_none()) else { continue };
      let parent_ends = self.reference_effects.ends(parent_loan).filter(|end| end.release);
      let parent_sites: Option<Vec<_>> = parent_ends.map(|end| {
        let site = releases.get(&end.fact.occurrence)?;
        let original_slot = |place: &EndPlace| place.local == parent.index() && place.projection.is_empty();
        (end.fact.drop_route == DropRoute::Normal
          && (end.fact.wording_end_places.iter().any(original_slot)
            || end.fact.caller_slot.as_ref().is_some_and(original_slot)))
          .then_some((site, end))
      }).collect();
      let Some(mut parent_sites) = parent_sites.filter(|sites| sites.iter().map(|(_, end)| end.fact.occurrence)
        .collect::<BTreeSet<_>>().into_iter().eq(releases.keys().copied())) else { continue };
      parent_sites.sort_by_key(|(site, _)| site.row != *parent_row);
      let id = template.get_id();
      removed.insert(id);
      for (i, (site, end)) in parent_sites.into_iter().enumerate() {
        let mut event = template.clone();
        identify_end(&mut event, i > 0, vec![parent_loan], self.unique_id, &mut self.end_loans);
        self.row_layout.record_arm_point(event.get_id(), end.fact);
        self.drawn_references.ends.insert(event.get_id(), vec![end]);
        let reserve = i == 0 && site.row == *parent_row && event.is_var_arrow_ev();
        if reserve { reserved.insert(id); }
        let stack = reserve && self.event_line_map.get(parent_row).is_some_and(|arrows| arrows.len() > 1);
        put.push((site.clone(), event, stack));
      }
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// A call can store a reference in an outer receiver even when borrowck
  /// stops tracking the loan on that very return edge. There is no live
  /// named holder at the successor, so use the call's recorded store.
  fn place_arm_receiver_ends(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut moves = Vec::new();
    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    for (line, event) in self.preprocessed_events.iter() {
      let id = event.get_id();
      if !matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
      {
        continue;
      }
      let (ResourceTy::Value(holder), ResourceTy::Value(lender)) = endpoints(event) else { continue };
      let Some(lender_local) = lender.scope_local() else { continue };
      let mut ends = facts.rows.iter().flat_map(|row| row.facts.iter().map(move |e| (row.line, e))).filter_map(|(row, e)| {
        let Fact::BorrowEnd { loan, to_line, .. } = e.fact else { return None };
        if e.drop_route != DropRoute::Normal || !call_return(&self.bwf.body, e) {
          return None;
        }
        let receiver = facts.call_relationships.call(e.occurrence.at)?.holders.as_ref()?.receiver.as_ref()?;
        if !Self::end_slot_matches(facts, &receiver.place, holder) { return None; }
        let input = receiver.loans.iter().find(|input|
          input.loan == loan && input.definite_source && receiver.stored_arguments.contains(&input.argument))?;
        let info = facts.loans.iter().find(|info| info.loan == loan && info.lender_local == Some(lender_local))?;
        if info.source == "caller" && !self.end_loans.contains_key(&id)
          && e.caller_slot.as_ref().is_some_and(|place| Self::end_slot_matches(facts, place, lender))
        {
          return Some((row, e, to_line, info, input.operand));
        }
        if !e.end_places.is_empty() || lender.is_ref() { return None; }
        if self.end_loans.get(&id).is_some_and(|loans|
          loans.as_slice() != [loan] || info.kind != "mut" || input.operand != StoredOperand::SharedReference)
        {
          return None;
        }
        let (_, borrow) = self.bwf.borrow_set.location_map().get_index(loan)?;
        let borrowed = crate::facts::resolve_temp_deref(self.tcx, &self.bwf.body, borrow.borrowed_place());
        let place = EndPlace::new(self.tcx, borrowed, info.lender.clone());
        Self::end_slot_matches(facts, &place, lender).then_some((row, e, to_line, info, input.operand))
      });
      let Some((row, edge, next, loan, operand)) = ends.next().filter(|_| ends.next().is_none()) else { continue };
      let caller_store = loan.source == "caller";
      if !self.unique_normal_release(loan.loan, edge.occurrence)
        && (!caller_store || self.receiver_can_reach_another_release(facts, holder, loan.loan, edge.occurrence))
      {
        continue;
      }
      let (site, _) = self.normal_fork_site(facts, switches, row, edge, next);
      let Some(kind) = super::cases::borrow_kind(loan.kind) else { continue };
      let lender_name = styled_name_html(lender.name());
      let shared_input = kind == "mutable" && operand == StoredOperand::SharedReference;
      let title = if shared_input {
        let holder = styled_name_html(holder.name());
        format!("{holder} stores a shared reference. The original mutable borrow of {lender_name} ends here. This borrow no longer restricts access to {lender_name}.")
      } else {
        super::cases::release_title(Some(holder.name()), &lender_name, kind)
      };
      if site.path.is_empty() {
        if shared_input && site.matches(self.preprocessed_events, &site.path, *line, id) {
          self.row_layout.fork_arrow_titles.insert(id, title);
        }
        continue;
      }
      // The lender belongs to this leg and must have no column in the
      // other legs. The outer receiver's borrow begins and ends here.
      if !caller_store && !site.path.iter().any(|&(branch, arm)| {
        matches!(branch_at(self.preprocessed_events, branch, &mut Vec::new()),
          Some((_, ExternalEvent::Branch { branches, .. })) if branches[arm].decl_vars.get(lender)
            .is_some_and(|binding| binding.scope_local() == Some(lender_local)))
      }) {
        continue;
      }
      if !caller_store {
        self.end_loans.insert(id, vec![loan.loan]);
        self.row_layout.fork_arrow_titles.insert(id, title);
      } else {
        self.row_layout.stored_caller_releases.insert(id);
      }
      self.drawn_references.ends.insert(id, vec![Boundary { loan: loan.loan, fact: edge, release: true, row }]);
      self.row_layout.record_arm_point(id, edge);
      removed.insert(id);
      if *line == site.row {
        reserved.insert(id);
      }
      let stack = reserved.contains(&id) && self.event_line_map.get(line).is_some_and(|es| es.len() > 1);
      moves.push((site, event.clone(), stack));
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in moves {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// A sibling that never stores the caller's reference has no receiver
  /// release to draw. A store whose normal return can reach another end
  /// may leave the receiver responsible for that end.
  fn receiver_can_reach_another_release(
    &self, facts: &crate::facts::BodyFacts, holder: &ResourceAccessPoint, loan: usize, selected: Occurrence,
  ) -> bool {
    let other_ends: BTreeSet<_> = self.reference_effects.ends(loan)
      .filter(|end| end.release && end.fact.drop_route == DropRoute::Normal && end.fact.occurrence != selected)
      .map(|end| end.fact.occurrence.at.block).collect();
    let body = &self.bwf.body;
    let mut pending: Vec<_> = facts.call_relationships.calls.iter().filter_map(|call| {
      let receiver = call.holders.as_ref()?.receiver.as_ref()?;
      if !Self::end_slot_matches(facts, &receiver.place, holder)
        || !receiver.loans.iter().any(|input| input.loan == loan && receiver.stored_arguments.contains(&input.argument))
      {
        return None;
      }
      let TerminatorKind::Call { target, .. } = body[call.location.block].terminator().kind else { return None };
      target
    }).collect();
    let mut visited = BTreeSet::new();
    while let Some(block) = pending.pop() {
      if other_ends.contains(&block) { return true; }
      if visited.insert(block) {
        pending.extend(crate::facts::real_successor_blocks(body, block).into_iter().filter(|&bb| !body[bb].is_cleanup));
      }
    }
    false
  }

  /// Successive shared generations can all refer to one caller-visible
  /// place. Only the boundary for the root loan can give that place back.
  /// Each intermediate generation stops at its own compiler edge.
  fn place_shared_generations(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let body = &self.bwf.body;
    for (row, event, path) in &slots {
      let (ResourceTy::Value(holder), ResourceTy::Value(lender)) = endpoints(event) else { continue };
      let Some(local) = lender.owner_local() else { continue };
      let [root, derived] = self.end_loans[&event.get_id()].as_slice() else { continue };
      if !path.is_empty() || !holder.is_ref() || lender.is_member()
        || !matches!(event, ExternalEvent::StaticDie { exhaustion, still_borrowed_by, .. }
          if exhaustion.is_empty() && still_borrowed_by.is_empty())
        || !self.bwf.borrow_set.location_map().get_index(*root).is_some_and(|(_, borrow)|
          borrow.borrowed_place().as_local() == Some(local)
            && borrow.kind() == rustc_middle::mir::BorrowKind::Shared)
      {
        continue;
      }
      let mut pending = BTreeSet::from([*derived]);
      let mut visited = BTreeSet::new();
      let complete = loop {
        let Some(id) = pending.pop_first() else { break visited.contains(root) };
        if !visited.insert(id) || id == *root { continue; }
        let Some(info) = facts.loans.iter().find(|info| info.loan == id && info.source == "untracked"
          && info.kind == "shared" && !info.made_through.is_empty()) else { break false };
        let Some(at) = info.issue else { break false };
        if !body[at.block].statements.get(at.statement_index).is_some_and(|st|
          matches!(&st.kind, StatementKind::Assign(pair)
            if matches!(pair.1, Rvalue::Ref(_, _, p) if p.projection.as_slice() == [ProjectionElem::Deref])))
        {
          break false;
        }
        pending.extend(info.made_through.iter().copied());
      };
      if complete {
        groups.entry(*root).or_default().push((*row, event, holder, *derived));
      }
    }

    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut put = Vec::new();
    for (root, templates) in groups {
      if templates.len() < 2 { continue; }
      let template_for = |place: &EndPlace| {
        let mut eligible = templates.iter().filter(|(_, _, holder, _)| Self::end_slot_matches(facts, place, holder));
        eligible.next().filter(|_| eligible.next().is_none())
      };
      let root_sites: Option<Vec<_>> = self.reference_effects.ends(root).filter(|end| end.release).map(|end| {
        let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
        let [place] = end.fact.end_places.as_slice() else { return None };
        let template = template_for(place)?;
        let (mut site, entry) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
        let [(branch, arm)] = site.path.as_slice() else { return None };
        let Some((_, ExternalEvent::Branch { branch_type, branches, .. })) =
          branch_at(self.preprocessed_events, *branch, &mut Vec::new()) else { return None };
        if end.fact.drop_route != DropRoute::Normal || matches!(branch_type, BranchType::Loop(..)) {
          return None;
        }
        if entry {
          site.row = branch_type.get_start_end(*arm).0;
          site.before = branches[*arm].e_data.first().map(|(_, e)| e.get_id());
        }
        (entry || call_return(body, end.fact)).then_some((site, entry, template.1.get_id(), end))
      }).collect();
      let Some(root_sites) = root_sites else { continue };
      let [(first, first_entry, _, _), (second, second_entry, _, _)] = root_sites.as_slice() else { continue };
      if first.path[0].0 != second.path[0].0 || first.path == second.path || first_entry == second_entry { continue; }
      let derived_sites: Option<Vec<_>> = templates.iter().map(|(row, template, holder, loan)| {
        let mut ends = self.reference_effects.ends(*loan).filter(|end| end.release);
        let end = ends.next().filter(|_| ends.next().is_none())?;
        let [place] = end.fact.end_places.as_slice() else { return None };
        let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
        let (site, _) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
        if end.fact.drop_route != DropRoute::Normal || !Self::end_slot_matches(facts, place, holder)
          || !call_return(body, end.fact) || site.row != *row
          || !root_sites.iter().any(|(root_site, entry, _, _)| !entry && root_site.path == site.path)
        {
          return None;
        }
        Some((site, *template, end))
      }).collect();
      let Some(derived_sites) = derived_sites else { continue };
      let complete = root_sites.iter().filter(|(_, entry, _, _)| !entry).all(|(_, _, id, release)| {
        derived_sites.iter().any(|(_, template, end)|
          template.get_id() == *id && release.fact.occurrence == end.fact.occurrence)
          && derived_sites.iter().all(|(_, template, end)| template.get_id() == *id
            || crate::facts::repoints::precedes(body, end.fact, release.fact))
      });
      if !complete { continue; }

      for (site, _, id, end) in root_sites.iter().filter(|(_, entry, _, _)| *entry) {
        let (_, event, _, _) = templates.iter().find(|(_, event, _, _)| event.get_id() == *id).unwrap();
        let mut event = (*event).clone();
        identify_end(&mut event, true, vec![root], self.unique_id, &mut self.end_loans);
        self.row_layout.record_arm_point(event.get_id(), end.fact);
        self.drawn_references.ends.insert(event.get_id(), vec![*end]);
        put.push((site.clone(), event, false));
      }
      for (site, template, end) in derived_sites {
        let id = template.get_id();
        let (_, ResourceTy::Value(lender)) = endpoints(template) else { unreachable!() };
        let overlaps = root_sites.iter().find(|(_, entry, owner, release)| !entry
          && *owner == id && release.fact.occurrence == end.fact.occurrence);
        let mut event = template.clone();
        let loans = if let Some((_, _, _, release)) = overlaps {
          reserved.insert(id);
          self.drawn_references.ends.insert(id, vec![*release, end]);
          vec![root, end.loan]
        } else {
          let (from, to) = endpoints(template);
          event = ExternalEvent::RefDie { slot: template.end_slot().unwrap(), id,
            from: from.clone(), to: to.clone(), num_curr_borrowers: 1 };
          self.row_layout.holder_handoff_titles.insert(id, format!(
            "{} has no further use of this reference on this path.", styled_name_html(&from.name())));
          self.row_layout.fork_copy_stops.insert(id, false);
          self.drawn_references.ends.insert(id, vec![end]);
          vec![end.loan]
        };
        identify_end(&mut event, false, loans, self.unique_id, &mut self.end_loans);
        self.row_layout.generation_ends.insert(id, (lender.owner_local().unwrap(), lender.name().clone()));
        self.row_layout.record_arm_point(id, end.fact);
        removed.insert(id);
        let stack = reserved.contains(&id);
        put.push((site, event, stack));
      }
    }
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (site, event, stack) in put {
      insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), stack);
    }
  }

  /// A later operand in a let-chain is drawn on the success leg after it
  /// passes the earlier MIR switch, even when its own test ultimately fails.
  pub(super) fn normal_fork_site(
    &self,
    facts: &crate::facts::BodyFacts,
    switches: &BTreeMap<usize, Vec<Location>>,
    row: usize,
    e: &Ev,
    next: usize,
  ) -> (Site, bool) {
    let mut s = Site { row, path: Path::new(), before: None };
    let entry = self.locate(self.preprocessed_events, switches, e.display_location, e, next, &mut s);
    let body = &self.bwf.body;
    if !entry {
      // Bindings and later condition operands are drawn on the success
      // leg. Only use that layout once a real earlier switch was passed.
      let id = body.location_to_hir_id(e.display_location);
      for arm in crate::facts::enclosing_arms(self.tcx, id, true).into_iter().rev() {
        let Some((_, ExternalEvent::Branch { id, branch_type, .. })) =
          super::events_at(self.preprocessed_events, &s.path).and_then(|es| {
            es.iter().find(|(_, ev)| {
              matches!(ev, ExternalEvent::Branch { branches, .. }
                if branches.get(arm.index).is_some_and(|b| b.source == Some(arm)))
            })
          })
        else {
          continue;
        };
        let passed = facts.switches.iter().any(|x| {
          x.branch == Some(arm.branch)
            && super::dominates(body, x.edge.switch, e.location)
            && x.edge.switch != e.location
        });
        if passed && !matches!(branch_type, BranchType::Loop(..)) {
          s.path.push((*id, arm.index));
          s.before = None;
        }
      }
    }
    (s, entry)
  }

  /// A release may occur just after the switch, at the empty block
  /// that forwards execution to the selected arm.
  fn fork_site_through_false_edge(
    &self, facts: &crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>, row: usize, end: &Ev, next: usize,
  ) -> (Site, bool) {
    if let Some(source) = facts.entered_on_false_edge(&self.bwf.body, end.occurrence) {
      let mut site = Site { row, path: Path::new(), before: None };
      if self.locate_with_entry(self.preprocessed_events, switches, end.display_location, end, next, &mut site, Some(source)) {
        return (site, true);
      }
    }
    self.normal_fork_site(facts, switches, row, end, next)
  }

  fn shares_ending_arm(
    &self, facts: &crate::facts::BodyFacts, site: &Site, issued: Location, edge: &Ev,
  ) -> bool {
    let body = &self.bwf.body;
    let issued_arms = crate::facts::location_arms(self.tcx, body, facts, issued);
    let ending_arms = crate::facts::location_arms(self.tcx, body, facts, edge.location);
    site.path.iter().any(|&(branch, arm)| {
      matches!(branch_at(self.preprocessed_events, branch, &mut Vec::new()),
        Some((_, ExternalEvent::Branch { branches, .. }))
          if branches[arm].source.is_some_and(|source|
            issued_arms.contains(&source) && ending_arms.contains(&source)))
    })
  }

  fn arm_reborrow_release(
    &self, facts: &crate::facts::BodyFacts, event: &ExternalEvent, loan: usize, site: &Site, edge: &Ev,
  ) -> bool {
    let (ResourceTy::Value(holder), ResourceTy::Deref(lender)) = endpoints(event) else { return false };
    let body = &self.bwf.body;
    !holder.is_member() && holder.ref_local().is_some() && call_return(body, edge)
      && matches!(event, ExternalEvent::StaticDie { exhaustion, still_borrowed_by, .. }
        | ExternalEvent::MutableDie { exhaustion, still_borrowed_by, .. }
        if exhaustion.is_empty() && still_borrowed_by.is_empty())
      && edge.exact_end_places.iter().any(|place| Self::end_slot_matches(facts, place, holder))
      && self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(issued, borrow)| {
        let place = crate::facts::resolve_temp_deref(self.tcx, body, borrow.borrowed_place());
        place.projection.as_slice() == [ProjectionElem::Deref] && lender.ref_local() == Some(place.local)
          && dominates(body, *issued, edge.location)
          && self.shares_ending_arm(facts, site, *issued, edge)
      })
      && self.reference_effects.ends(loan).filter(|end| end.release)
        .all(|end| end.fact.occurrence == edge.occurrence && end.fact.drop_route == edge.drop_route)
  }

  /// A holder can stop while an unnamed MIR operand carries the reference.
  /// The recorded stops identify the slot even without a continuing column.
  fn recorded_shared_holder_stops(
    &self, facts: &crate::facts::BodyFacts, event: &ExternalEvent, loan: usize,
  ) -> Option<Vec<Boundary<'a>>> {
    let ExternalEvent::RefDie { from: ResourceTy::Value(holder), .. } = event else { return None };
    if holder.is_mutref() || holder.is_member() || holder.ref_local().is_none() { return None; }
    let ends = self.drawn_references.ends.get(&event.get_id())?;
    let matches_slot = |end: &Boundary<'_>| end.loan == loan && end.fact.drop_route == DropRoute::Normal
      && matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder));
    if !ends.iter().all(|end| !end.release && matches_slot(end))
      || !ends.iter().any(|end| end.fact.continuing_places.is_empty())
    {
      return None;
    }
    if ends.len() == 2 { return Some(ends.clone()); }
    let [stop] = ends.as_slice() else { return None };
    let after_stop = stop.fact.occurrence.successor?;
    // After the holder stops, an unnamed operand can keep the loan
    // through several pattern tests. A separate switch bypass can end
    // the loan in the original slot without creating that operand.
    let mut bypasses = self.reference_effects.ends(loan).filter(|end| {
      end.release && end.fact.drop_route == DropRoute::Normal
        && !dominates(&self.bwf.body, after_stop, end.fact.location)
    });
    let bypass = bypasses.next().filter(|_| bypasses.next().is_none())?;
    (matches_slot(&bypass) && facts.entered(bypass.fact.location, bypass.fact.occurrence.successor).is_some())
      .then_some(vec![*stop, bypass])
  }

  /// Identify an existing arm return only when it represents one compiler
  /// edge. Two uses of the same reference can end its loan on different
  /// edges, even on one source line. A holder or an arm alone cannot decide.
  fn fork_return_slots(
    &self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>,
    slots: &[(usize, ExternalEvent, Path)], loan: usize, lender: &ResourceTy,
  ) -> BTreeMap<usize, &'a Ev> {
    let mut represented = BTreeMap::new();
    for (row, slot, path) in slots {
      let (from, to) = endpoints(slot);
      if path.is_empty() || to != lender || !self.end_loans[&slot.get_id()].contains(&loan)
        || !matches!(slot, ExternalEvent::StaticDie { still_borrowed_by, .. }
          | ExternalEvent::MutableDie { still_borrowed_by, .. } if still_borrowed_by.is_empty()) {
        continue;
      }
      let Some(holder) = from.extract_rap().and_then(|r| r.ref_local()) else { continue };
      let mut edges = facts.rows.iter().flat_map(|r| r.facts.iter().map(move |e| (r.line, e))).filter_map(|(line, e)| {
        let Fact::BorrowEnd { loan: id, to_line, .. } = e.fact else { return None };
        if id != loan || e.drop_route != crate::facts::DropRoute::Normal
          || !matches!(e.end_places.as_slice(), [p] if p.projection.is_empty() && p.local == holder.index()) {
          return None;
        }
        let (site, _) = self.normal_fork_site(facts, switches, line, e, to_line);
        site.matches(self.preprocessed_events, path, *row, slot.get_id()).then_some(e)
      });
      if let Some(edge) = edges.next().filter(|first| edges.all(|e| e.occurrence == first.occurrence)) {
        represented.insert(slot.get_id(), edge);
      }
    }
    represented
  }

  /// Place the original copy's stop separately from a release already
  /// drawn from a different holder of this loan.
  fn shared_handoff_returns(
    &self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>,
    slots: &[(usize, ExternalEvent, Path)], sites: &BTreeMap<(Site, bool), &'a Ev>,
    holder: &ResourceAccessPoint, loan: usize, lender: &ResourceTy,
  ) -> Option<BTreeMap<usize, Boundary<'a>>> {
    let body = &self.bwf.body;
    let original_slot = |edge: &Ev| matches!(edge.end_places.as_slice(), [place]
      if Self::end_slot_matches(facts, place, holder));
    let source_sites = sites.iter().filter(|(_, edge)| original_slot(edge));
    let ((first, _), _) = source_sites.clone().next()?;
    let &(fork, _) = first.path.first()?;
    let mut holds = BTreeSet::new();
    let mut releases = BTreeSet::new();
    for ((site, hold), _) in source_sites.clone() {
      if !matches!(site.path.first(), Some(&(branch, _)) if branch == fork) {
        return None;
      }
      let paths = if *hold { &mut holds } else { &mut releases };
      if !paths.insert(&site.path) { return None; }
    }
    if holds.is_empty() || releases.is_empty() || !holds.iter().all(|hold|
      releases.iter().any(|release| hold.iter().zip(*release)
        .any(|(&(branch, arm), &(other, sibling))| branch == other && arm != sibling)))
    {
      return None;
    }
    let represented = self.fork_return_slots(facts, switches, slots, loan, lender);
    let mut handoffs = BTreeMap::new();
    for end in self.reference_effects.ends(loan).filter(|end| end.release) {
      if end.fact.drop_route != DropRoute::Normal { return None; }
      if source_sites.clone().any(|((_, hold), edge)| !hold && edge.occurrence == end.fact.occurrence) {
        continue;
      }
      let [dest] = end.fact.end_places.as_slice() else { return None };
      let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return None };
      let (site, _) = self.normal_fork_site(facts, switches, end.row, end.fact, to_line);
      let same_slot = |left: &EndPlace, right: &EndPlace| left.local == right.local && left.projection == right.projection;
      let continued = source_sites.clone().any(|((stop, hold), edge)| *hold
        && stop.path.first() == site.path.first()
        && edge.occurrence.successor.is_some_and(|next| normal_reaches(body, next, end.fact.location))
        && (edge.continuing_places.iter().any(|slot| same_slot(slot, dest)) || end.fact.transfer_paths.iter().any(|path| {
          path.split_last().is_some_and(|(last, sources)| same_slot(&last.place, dest)
            && sources.iter().any(|source| edge.continuing_places.iter().any(|slot| same_slot(slot, &source.place))))
        })));
      if !continued { return None; }
      let mut marks = represented.iter().filter(|(_, edge)| edge.occurrence == end.fact.occurrence);
      let (&id, _) = marks.next().filter(|_| marks.next().is_none())?;
      if self.drawn_references.ends.get(&id).is_some_and(|ends|
        !ends.iter().all(|drawn| drawn.release && drawn.key() == end.key()))
      {
        return None;
      }
      handoffs.insert(id, end);
    }
    (!handoffs.is_empty()).then_some(handoffs)
  }

  /// Account for all other normal ends before deleting a fieldless return.
  /// If a single legacy template straddles a nested fork, split it only
  /// when each missing call return has a distinct MIR site in its scope.
  fn fieldless_sibling_returns(
    &self,
    facts: &'a crate::facts::BodyFacts,
    switches: &BTreeMap<usize, Vec<Location>>,
    slots: &[(usize, ExternalEvent, Path)],
    represented: &BTreeMap<usize, &'a Ev>,
    loan: usize,
    lender: &ResourceTy,
    (branch, arm): (usize, usize),
    empty: &Ev,
  ) -> Option<BTreeMap<usize, BTreeMap<Site, &'a Ev>>> {
    let sibling = |path: &Path| path.iter().any(|&(b, a)| b == branch && a != arm);
    let mut replacements = BTreeMap::<usize, BTreeMap<Site, &Ev>>::new();
    for (row, end) in facts.rows.iter().flat_map(|r| r.facts.iter().map(move |e| (r.line, e))) {
      let Fact::BorrowEnd { loan: id, to_line, .. } = end.fact else { continue };
      if id != loan || end.drop_route != crate::facts::DropRoute::Normal || empty.occurrence == end.occurrence {
        continue;
      }
      if slots.iter().any(|(_, slot, path)| sibling(path)
        && represented.get(&slot.get_id()).is_some_and(|e| e.occurrence == end.occurrence)) {
        continue;
      }

      let [place] = end.end_places.as_slice() else { return None };
      if !place.projection.is_empty() || !call_return(&self.bwf.body, end) { return None; }
      let (site, _) = self.normal_fork_site(facts, switches, row, end, to_line);
      let mut eligible = slots.iter().filter(|(_, slot, path)| {
        let (from, to) = endpoints(slot);
        sibling(path) && site.path.starts_with(path) && to == lender
          && self.end_loans[&slot.get_id()] == [loan]
          && from.extract_rap().and_then(|r| r.ref_local()) == Some(Local::from_usize(place.local))
          && matches!(slot, ExternalEvent::StaticDie { still_borrowed_by, .. }
            | ExternalEvent::MutableDie { still_borrowed_by, .. } if still_borrowed_by.is_empty())
      });
      let (_, slot, _) = eligible.next()?;
      if eligible.next().is_some() { return None; }
      let dests = replacements.entry(slot.get_id()).or_default();
      if dests.insert(site, end).is_some_and(|old| old.occurrence != end.occurrence) { return None; }
    }
    for (id, sites) in &mut replacements {
      if let Some(&old) = represented.get(id) {
        let (row, _, path) = slots.iter().find(|(_, slot, _)| slot.get_id() == *id)?;
        let site = Site { row: *row, path: path.clone(), before: None };
        if sites.insert(site, old).is_some_and(|e| e.occurrence != old.occurrence) { return None; }
      }
    }
    Some(replacements)
  }

  /// A pattern in an inlined condition can skip the final use of an
  /// incoming reference. Its other successor copies the payload before
  /// making that use. Draw both outcomes of the inline test at the
  /// condition, with the payload release ordered before the call return.
  fn place_inline_pattern_releases(&mut self, facts: &'a crate::facts::BodyFacts, switches: &BTreeMap<usize, Vec<Location>>) {
    let body = &self.bwf.body;
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    let site_of = |end: Boundary<'_>| {
      let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { unreachable!() };
      self.normal_fork_site(facts, switches, end.row, end.fact, to_line).0
    };
    let same_lender = |loan, local| self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(_, data)|
      data.kind() == rustc_middle::mir::BorrowKind::Shared && data.borrowed_place().as_local() == Some(local));
    let releases = |loan| self.reference_effects.ends(loan).filter(|end| end.release).collect::<Vec<_>>();
    let mut changes = Vec::new();
    let mut payload_uses = BTreeMap::<usize, usize>::new();
    for (_, template, origin) in &slots {
      let ExternalEvent::StaticDie { from: ResourceTy::Value(holder), to: ResourceTy::Value(owner), still_borrowed_by, .. }
        = template else { continue };
      let Some(local) = owner.owner_local().filter(|_| !owner.is_member() && holder.ref_local().is_some()) else { continue };
      let [loan] = self.end_loans[&template.get_id()].as_slice() else { continue };
      if !origin.is_empty() || !still_borrowed_by.is_empty() || !same_lender(*loan, local) { continue; }
      let ends = releases(*loan);
      if ends.len() < 2 || !ends.iter().all(|end| {
        end.fact.drop_route == DropRoute::Normal && facts.usable_after_release.contains(&end.key())
          && matches!(end.fact.end_places.as_slice(), [p] if Self::end_slot_matches(facts, p, holder))
      }) { continue; }
      let sites: Vec<_> = ends.into_iter().map(|end| (site_of(end), end)).collect();
      for (site, returned) in &sites {
        if !call_return(body, returned.fact) { continue; }
        let Some(test) = returned.fact.occurrence.successor else { continue };
        let mut skipped = sites.iter().filter(|(other, end)| other == site && !call_return(body, end.fact));
        let Some((_, bypass)) = skipped.next().filter(|_| skipped.next().is_none()) else { continue };
        let Some(skipped) = bypass.fact.occurrence.successor else { continue };
        let at = bypass.fact.location;
        if facts.entered(at, Some(skipped)).is_none_or(|arm| !facts.tests_of(arm.branch).contains(&test)) {
          continue;
        }
        if switches.values().any(|locations| locations.contains(&at)) || at != body.terminator_loc(at.block) { continue; }
        let TerminatorKind::SwitchInt { discr, .. } = &body[at.block].terminator().kind else { continue };
        let Some(discr) = discr.place() else { continue };
        let Some(Rvalue::Discriminant(tested)) = body[at.block].statements.iter().rev().find_map(|statement| {
          let StatementKind::Assign(pair) = &statement.kind else { return None };
          (pair.0 == discr).then_some(&pair.1)
        }) else { continue };
        let successors = crate::facts::real_successor_blocks(body, at.block);
        let [first, second] = successors.as_slice() else { continue };
        let taken = if *first == skipped.block { *second } else if *second == skipped.block { *first } else { continue };
        if !crate::facts::all_normal_paths_reach(body, taken, returned.fact.location.block) { continue; }
        // The payload is absent on the bypass and copied into its named
        // slot on the other path. Its MIR release must precede the call.
        let mut payloads = slots.iter().filter_map(|(row, event, path)| {
          let ExternalEvent::StaticDie { from: ResourceTy::Value(binding), to: ResourceTy::Value(lender), .. } = event else { return None };
          let [payload_loan] = self.end_loans[&event.get_id()].as_slice() else { return None };
          if *payload_loan == *loan || lender != owner || !same_lender(*payload_loan, local) || row != &site.row {
            return None;
          }
          let edges = releases(*payload_loan);
          let mut skip = edges.iter().filter(|end| end.fact.occurrence == bypass.fact.occurrence
            && end.fact.end_places.iter().all(|p| !Self::end_slot_matches(facts, p, binding)));
          skip.next().filter(|_| skip.next().is_none())?;
          let mut copies = edges.iter().filter(|end| {
            let copied = end.fact.location;
            end.fact.drop_route == DropRoute::Normal && copied.block == returned.fact.location.block
              && copied.statement_index < returned.fact.location.statement_index
              && end.fact.occurrence.successor == Some(copied.successor_within_block())
              && matches!(end.fact.end_places.as_slice(), [p] if Self::end_slot_matches(facts, p, binding))
              && matches!(&body[copied.block].statements[copied.statement_index].kind,
                StatementKind::Assign(pair) if pair.0.as_local() == binding.ref_local()
                  && matches!(pair.1, Rvalue::Use(Operand::Copy(src))
                    if src.local == tested.local && src.projection.starts_with(tested.projection.as_slice())
                      && matches!(src.projection.get(tested.projection.len()), Some(ProjectionElem::Downcast(..)))))
              && site_of(**end).path == site.path && path == &site.path
          });
          let copy = copies.next().filter(|_| copies.next().is_none() && edges.len() == 2)?;
          // The named binding has a single MIR initialization on this
          // instruction. Include its borrow arrow before the release
          // in the stack for the same statement.
          let local = binding.ref_local()?;
          let mut inits = facts.rows.iter().flat_map(|row| &row.facts)
            .filter(|init| init.place_local == Some(local) && matches!(init.fact, Fact::Init { .. }));
          inits.next().filter(|init| init.location == copy.fact.location && inits.next().is_none())?;
          let mut arrivals = events_at(self.preprocessed_events, path)?.iter().filter(|(_, event)| {
            matches!(event, ExternalEvent::StaticBorrow { from: ResourceTy::Value(source), to: ResourceTy::Value(dest), .. }
              if source == owner && dest == binding)
          });
          let (line, arrival) = arrivals.next().filter(|_| arrivals.next().is_none())?;
          (*line == site.row).then_some((event.clone(), *copy, arrival.get_id()))
        });
        let Some((payload, copy, arrival)) = payloads.next().filter(|_| payloads.next().is_none()) else { continue };
        let mut bypasses = vec![*bypass];
        let mut other_arms = Vec::new();
        if !sites.iter().filter(|(_, end)| end.key() != bypass.key() && end.key() != returned.key()).all(|(other, end)| {
          if matches!(site.path.iter().zip(&other.path).find(|(a, b)| a != b), Some(((id, _), (other, _))) if id == other) {
            other_arms.push((other.clone(), *end));
            return true;
          }
          // An enclosing inlined test can skip the entire pattern.
          // Require its alternative successor to lead to this pattern
          // test and account for that extra way to skip the call.
          let outer = end.fact.location;
          let next = end.fact.occurrence.successor;
          if other.path != site.path || facts.entered(outer, next).is_none()
            || switches.values().any(|tests| tests.contains(&outer))
            || !super::dominates(body, outer, at) { return false; }
          let successors = crate::facts::real_successor_blocks(body, outer.block);
          let mut alternatives = successors.into_iter().filter(|bb| Some(bb.start_location()) != next).peekable();
          if alternatives.peek().is_none()
            || !alternatives.all(|bb| crate::facts::all_normal_paths_reach(body, bb, at.block)) { return false; }
          bypasses.push(*end);
          true
        }) { continue; }
        let TerminatorKind::Call { fn_span, .. } = body[returned.fact.location.block].terminator().kind else { unreachable!() };
        let Ok(call) = self.tcx.sess.source_map().span_to_snippet(fn_span) else { continue };
        let holder_name = styled_name_html(holder.name());
        let lender_name = styled_name_html(owner.name());
        let noun = if owner.drops_nothing() { "value" } else { "resource" };
        let skipped = if bypasses.len() == 1 { "the pattern fails" } else { "a condition skips the last use" };
        let title = format!("The shared borrow of {lender_name} reaching {holder_name} ends when {skipped} or when {} returns. This borrow no longer restricts access to {lender_name}. Ending the borrow doesn't move the {noun}", styled_name_html(&call));
        *payload_uses.entry(payload.get_id()).or_default() += 1;
        other_arms.push((site.clone(), *returned));
        changes.push((template.clone(), payload, copy, arrival, bypasses, *returned, title, other_arms));
        break;
      }
    }
    for (template, mut payload, copy, arrival, bypasses, returned, title, sites) in changes {
      if payload_uses[&payload.get_id()] != 1 { continue; }
      let (holder, _) = endpoints(&template);
      let ExternalEvent::StaticDie { still_borrowed_by, .. } = &mut payload else { unreachable!() };
      *still_borrowed_by = vec![holder.real_name()];
      let (binding, lender) = endpoints(&payload);
      let binding_name = styled_name_html(&binding.name());
      let holder_name = styled_name_html(&holder.name());
      let lender_name = styled_name_html(&lender.name());
      let payload_title = format!("When the pattern matches, the shared borrow reaching {binding_name} ends at the copy. The shared borrow reaching {holder_name} keeps {lender_name} borrowed");
      let id = template.get_id();
      let payload_id = payload.get_id();
      remove_from(self.preprocessed_events, self.event_line_map, &BTreeSet::from([id, payload_id]));
      self.row_layout.checked_shared_ends.insert(payload_id);
      self.drawn_references.ends.insert(payload_id, vec![copy]);
      self.row_layout.record_arm_point(payload_id, copy.fact);
      self.row_layout.joined_end_titles.insert(payload_id, (payload_title, None));
      for (i, (site, end)) in sites.into_iter().enumerate() {
        let mut event = template.clone();
        identify_end(&mut event, i != 0, vec![end.loan], self.unique_id, &mut self.end_loans);
        let id = event.get_id();
        self.row_layout.record_arm_point(id, end.fact);
        self.row_layout.checked_shared_ends.insert(id);
        if end.key() == returned.key() {
          self.drawn_references.ends.insert(id, bypasses.iter().copied().chain([end]).collect());
          self.row_layout.joined_end_titles.insert(id, (title.clone(), None));
          self.row_layout.stack_arm_ends(payload_id, &[(arrival, copy.fact), (payload_id, copy.fact), (id, end.fact)]);
          // The outgoing edge of the copy follows the arrival in the slot.
          self.row_layout.stack_points.get_mut(&payload_id).unwrap().1.3 = 1;
          insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, payload.clone()), true);
        } else {
          self.drawn_references.ends.insert(id, vec![end]);
        }
        insert(self.preprocessed_events, self.event_line_map, &site.path, site.before, (site.row, event), true);
      }
    }
  }

  /// Two calls on one row can release shared loans in a different
  /// sequence from the initialization and declaration order of their
  /// references. Reserve rows in the order their return edges execute.
  fn order_shared_call_releases(&mut self, facts: &'a crate::facts::BodyFacts) {
    let body = &self.bwf.body;
    let mut changes = Vec::new();
    let mut rows = Vec::new();
    arrow_rows(self.preprocessed_events, self.event_line_map, &mut rows);
    for (events, arrows) in rows {
      let [_, _, _] = arrows else { continue };
      let mut arrivals = arrows.iter().filter(|event| matches!(event, ExternalEvent::StaticBorrow { .. }));
      let Some(arrival) = arrivals.next().filter(|_| arrivals.next().is_none()) else { continue };
      let ExternalEvent::StaticBorrow { from: ResourceTy::Value(owner), to: ResourceTy::Value(binding), .. } = arrival
      else { continue };
      let Some(local) = owner.owner_local().filter(|_| !owner.is_member()) else { continue };
      let returns: Vec<_> = arrows.iter().filter_map(|event| {
        let ExternalEvent::StaticDie { from: ResourceTy::Value(holder), to: ResourceTy::Value(lender), .. } = event else { return None };
        if lender != owner || holder.ref_local().is_none() || holder.is_mutref() { return None; }
        let [loan] = self.end_loans.get(&event.get_id())?.as_slice() else { return None };
        let (issue, data) = self.bwf.borrow_set.location_map().get_index(*loan)?;
        if data.kind() != rustc_middle::mir::BorrowKind::Shared || data.borrowed_place().as_local() != Some(local) {
          return None;
        }
        let mut ends = self.reference_effects.ends(*loan).filter(|end| end.release);
        let end = ends.next().filter(|_| ends.next().is_none())?;
        (end.fact.drop_route == DropRoute::Normal && call_return(body, end.fact)
          && matches!(end.fact.end_places.as_slice(), [place] if Self::end_slot_matches(facts, place, holder)))
          .then_some((event, holder, *issue, end))
      }).collect();
      let [left, right] = returns.as_slice() else { continue };
      let ((earlier, _, issued, first), (later, continuing, other_issue, second)) = match (left.1 == binding, right.1 == binding) {
        (true, false) => (*left, *right),
        (false, true) => (*right, *left),
        _ => continue,
      };
      if !crate::facts::repoints::precedes(body, first.fact, second.fact)
        || !super::dominates(body, other_issue, issued)
        || !facts.usable_after_release.contains(&second.key())
        || !crate::facts::all_normal_paths_reach(body, first.fact.occurrence.successor.unwrap().block, second.fact.location.block)
      { continue; }
      let Some(init) = facts.rows.iter().flat_map(|row| &row.facts).find(|ev| {
        ev.location == issued && ev.place_local == binding.ref_local() && matches!(ev.fact, Fact::Init { .. })
      }) else { continue };
      let mut event = earlier.clone();
      let ExternalEvent::StaticDie { still_borrowed_by, .. } = &mut event else { unreachable!() };
      *still_borrowed_by = vec![continuing.name().clone()];
      // A receiver's temporary reborrow belongs at its own call. Keep
      // that mark between the slot's arrival and the release of the slot.
      let calls: Vec<_> = events.iter().filter_map(|(_, call)| {
        let ExternalEvent::PassByStaticReference { from, id, .. } = call else { return None; };
        let at = self.shared_call_sites.get(id)?;
        if *at == first.fact.location && from.extract_rap() == Some(binding) {
          Some((*id, first.fact))
        } else if *at == second.fact.location && from.extract_rap() == Some(continuing) {
          Some((*id, second.fact))
        } else {
          None
        }
      }).collect();
      let binding = styled_name_html(binding.name());
      let holder = styled_name_html(continuing.name());
      let lender = styled_name_html(owner.name());
      let title = format!("The shared borrow reaching {binding} ends when its call returns. The shared borrow reaching {holder} keeps {lender} borrowed");
      changes.push((event, first, later.get_id(), second, arrival.get_id(), init, title, calls));
    }
    for (event, first, later, second, arrival, init, title, mut calls) in changes {
      let id = event.get_id();
      calls.extend([(arrival, init), (id, first.fact), (later, second.fact)]);
      self.row_layout.stack_arm_ends(id, &calls);
      self.row_layout.joined_end_titles.insert(id, (title, None));
      self.drawn_references.ends.insert(id, vec![first]);
      self.drawn_references.ends.insert(later, vec![second]);
      self.row_layout.checked_shared_ends.extend([id, later]);
      replace_end(self.preprocessed_events, self.event_line_map, &event);
    }
  }

  pub(crate) fn place_proven_fork_ends(&mut self) -> (BTreeSet<(usize, crate::facts::SwitchEdge)>, BTreeSet<usize>) {
    let mut empty_payloads = BTreeSet::new();
    let mut fallthrough_releases = BTreeSet::new();
    let Some(facts) = self.body_facts else { return (empty_payloads, fallthrough_releases) };
    self.order_shared_call_releases(facts);
    if facts.switches.is_empty() {
      return (empty_payloads, fallthrough_releases);
    }

    let switches = self.branch_switches();
    self.place_arm_receiver_ends(facts, &switches);
    self.place_switched_copy_ends(facts, &switches);
    self.place_moved_field_fork_ends(facts, &switches);
    self.place_forked_copies(facts, &switches);
    self.place_shared_generations(facts, &switches);
    self.place_generation_ends(facts, &switches);
    self.place_fork_exhaustion_ends(facts, &switches);
    self.place_inline_pattern_releases(facts, &switches);
    let mut slots = Vec::new();
    templates_in(self.preprocessed_events, &mut Vec::new(), Some(&self.end_loans), &mut slots);
    // Check caller releases after planning the releases that feed them.
    slots.sort_by_key(|(_, event, _)| matches!(endpoints(event).1, ResourceTy::Caller));
    let mut fieldless_lenders = BTreeMap::new();
    let mut removed = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    let mut placed = BTreeSet::new();
    let mut calls = BTreeSet::new();
    let mut put = Vec::new();
    let mut split_fields = BTreeSet::new();
    let mut split_boundaries = BTreeMap::new();
    'slots: for (line, template, origin) in &slots {
      if matches!(template, ExternalEvent::StaticDie { exhaustion, .. } | ExternalEvent::MutableDie { exhaustion, .. } if !exhaustion.is_empty())
      {
        continue;
      }
      let (from, to) = endpoints(template);
      let field_releases = match from {
        ResourceTy::Index(..) if self.row_layout.lender_only_field_releases.contains(&template.get_id()) =>
          self.drawn_references.ends.get(&template.get_id()),
        _ => None,
      };
      let holder = match from {
        ResourceTy::Value(holder) => holder,
        ResourceTy::Index(holder, ..) if field_releases.is_some() => holder,
        _ => continue,
      };
      let caller_reborrow = matches!(template, ExternalEvent::StaticDie { to: ResourceTy::Deref(parent), .. }
        if self.end_loans[&template.get_id()].iter().all(|child| facts.reborrow_parents.get(child).is_some_and(|parent_loan|
          parent.ref_local().is_some_and(|local| facts.loans.iter().any(|info|
            info.loan == *parent_loan && info.source == "caller" && info.direct_locals.contains(&local))))));
      if !origin.is_empty() && !caller_reborrow && !self.dead_loan_checked.values().any(|&(_, local, placement)| {
        matches!(placement, DeadLoanPlacement::ProvedNote(_)) && holder.ref_local() == Some(local)
      }) {
        continue;
      }
      if to.extract_rap().is_some_and(|l| l.is_fn()) {
        continue;
      }
      let holder_stop = matches!(template, ExternalEvent::RefDie { .. });
      let transferred_caller = holder_stop && holder.is_mutref() && matches!(to, ResourceTy::Caller);
      if holder_stop && !transferred_caller && holder.ref_local().is_none_or(|_| holder.is_mutref() || holder.is_member()) {
        continue;
      }
      let loans = &self.end_loans[&template.get_id()];
      let loan = if let &[loan] = loans.as_slice() {
        loan
      } else {
        // An aggregate return can summarize a reborrow as well as its
        // parent. The lender column identifies which loan it returns.
        let Some(lender) = to.extract_rap().filter(|lender| !lender.is_member()).and_then(|lender| lender.owner_local())
          .filter(|_| holder.holds_borrow()) else { continue };
        let mut roots = loans.iter().copied().filter(|&loan| self.bwf.borrow_set.location_map()
          .get_index(loan).is_some_and(|(_, data)| data.borrowed_place().as_local() == Some(lender)));
        let Some(loan) = roots.next().filter(|_| roots.next().is_none()) else { continue };
        if !loans.iter().all(|id| *id == loan || facts.reborrow_parents.get(id) == Some(&loan)) {
          continue;
        }
        loan
      };
      let body = &self.bwf.body;
      let belongs = |place: &EndPlace| Self::end_slot_matches(facts, place, holder);
      // An incoming mutable reference can move into an immutable local
      // binding before the fork. Borrowck's caller_slot still describes
      // the parameter, so identify the alias by its actual transfer.
      let caller_alias = if !holder_stop && matches!(to, ResourceTy::Caller) && holder.is_mutref() && !holder.is_member() {
        holder.ref_local().filter(|&local| body.local_decls[local].mutability.is_not())
          .zip(facts.loans.iter().find(|info| info.loan == loan && info.source == "caller")
            .and_then(|info| info.lender_local))
          .filter(|&(alias, param)| alias != param && self.reference_effects.ends(loan).any(|end| {
            end.release && moved_release(self.tcx, body, end.fact).is_some_and(|(source, dest)|
              source.local == param.index() && source.projection.is_empty() && belongs(dest))
          }))
          .map(|(alias, _)| alias)
      } else { None };
      let ends_caller_alias = |edge: &Ev| caller_alias.is_some_and(|alias| {
        if matches!(edge.end_places.as_slice(), [place] if belongs(place)) {
          return true;
        }
        // The reborrow's own end represents the loan to its child. The
        // original reference stops on that same successor.
        edge.end_places.is_empty() && facts.definite_reborrow_sources.iter().any(|(&child, &parent)| {
          parent == loan && self.bwf.borrow_set.location_map().get_index(child).is_some_and(|(_, data)| {
            let place = data.borrowed_place();
            place.local == alias && place.projection.as_slice() == [ProjectionElem::Deref]
          }) && self.reference_effects.ends(child).any(|end| end.release
            && end.fact.drop_route == edge.drop_route && end.fact.occurrence == edge.occurrence)
        })
      });
      let recorded_stops = self.recorded_shared_holder_stops(facts, template, loan);
      let recorded_stops = recorded_stops.as_deref();
      // The end of one shared loan can stop its reference while another
      // shared loan keeps the lender read-only. Keep the holder-only mark
      // when the compiler names the other holders on every release edge.
      let shared_stop = holder_stop && !transferred_caller && {
        let mut releases = self.reference_effects.ends(loan).filter(|end|
          end.release && end.fact.drop_route == DropRoute::Normal).peekable();
        releases.peek().is_some() && releases.all(|end| {
          matches!(end.fact.exact_end_places.as_slice(), [place] if belongs(place))
            && facts.shared_after_release.get(&end.key()).is_some_and(|remaining|
              !remaining.is_empty() && remaining.iter().all(|place| !belongs(place)))
        })
      };
      let tested_payload = |end: &Ev| end.fieldless_operand.as_ref().is_some_and(|operand| {
        if operand.projection.is_empty() {
          return belongs(operand) && end.end_places.contains(operand);
        }
        // The end can name the enclosing aggregate. The reached payload
        // definition identifies the field that the switch actually tests.
        Self::end_slot_matches(facts, operand, holder)
          && end.end_places.iter().any(|place| place.local == operand.local
            && operand.projection.starts_with(&place.projection))
          && end.holder_transfers.iter().any(|[_, dest]| dest.place.local.index() == operand.local
            && dest.place.projection.len() > operand.projection.len()
            && dest.place.projection.starts_with(&operand.projection))
      });
      let retained_field = |end: &Ev| holder.is_member() && holder.is_ref() && !holder.is_mutref()
        && facts.retained_field_ends.get(&(loan, end.occurrence))
          .is_some_and(|places| places.len() == 1 && places.iter().all(&belongs))
        && facts.usable_after_release.contains(&(loan, end.occurrence))
        && self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(_, data)| {
          data.borrowed_place().as_local().zip(to.extract_rap().and_then(|lender| lender.owner_local()))
            .is_some_and(|(actual, drawn)| actual == drawn)
        });
      // A call can consume a reborrow of this slot after several
      // argument histories have merged. The slot is resolved at the
      // reborrow's issuance, where its value still has a named origin.
      let joined_returns: BTreeSet<_> = self.reference_effects.ends(loan)
        .filter(|end| end.release && end.fact.drop_route == DropRoute::Normal && call_return(&self.bwf.body, end.fact))
        .filter_map(|end| {
          let edge = end.fact.occurrence;
          facts.joined_arguments.range((edge.at, 0)..=(edge.at, usize::MAX))
            .flat_map(|(_, argument)| &argument.reborrows)
            .any(|(&child, origin)| origin.parents.contains(&loan) && belongs(&origin.holder)
              && self.reference_effects.ends(child).any(|end| end.release && end.fact.occurrence == edge))
            .then_some(edge)
        }).collect();
      let mut sites = BTreeMap::<(Site, bool), &Ev>::new();
      let mut argument_bypasses = Vec::new();
      let mut residual_bypasses = Vec::new();
      let mut entry_alternatives = BTreeMap::<Site, Vec<&Ev>>::new();
      let mut exit_sites = BTreeMap::new();
      let mut fieldless_edges = Vec::new();
      let mut vacant_lenders = BTreeSet::new();
      let mut qualified = BTreeMap::new();
      let mut labeled_breaks = BTreeSet::new();
      // A move on the fall-through leg gives the release template to the
      // destination. The break leg still ends the loan in the source.
      let mut handoffs = self.reference_effects.ends(loan).filter_map(|end| {
        if !end.release || end.fact.drop_route != DropRoute::Normal || !call_return(body, end.fact) { return None; }
        let (from, to) = moved_release(self.tcx, body, end.fact)?;
        if !holder.is_mutref() || !Self::end_slot_matches(facts, to, holder) { return None; }
        let rap = &self.raps.place(Local::from_usize(from.local), &from.name)?.rap;
        (rap.is_member() && rap.is_mutref() && Self::end_slot_matches(facts, from, rap))
          .then_some((from, rap))
      });
      let handoff = handoffs.next().filter(|_| handoffs.next().is_none());
      let mut bypass_holders = BTreeMap::new();
      let moved_holders: BTreeMap<_, _> = self.reference_effects.ends(loan).filter_map(|end| {
        if !end.release || end.fact.drop_route != DropRoute::Normal || !holder.is_mutref() {
          return None;
        }
        let (source, dest) = moved_release(self.tcx, body, end.fact)?;
        if !belongs(source) { return None; }
        let (block, statement_index) = end.fact.transfer_paths[0].last()?.assigned_at?;
        let assigned_at = Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index };
        if !release_after_transfer(body, assigned_at, end.fact.occurrence) { return None; }
        let dest_rap = &self.raps.place(Local::from_usize(dest.local), &dest.name)?.rap;
        (dest_rap.is_mutref() && Self::end_slot_matches(facts, dest, dest_rap) && dest_rap != holder)
          .then_some((end.fact.occurrence, (dest, dest_rap)))
      }).collect();
      let restores_referent = |end: &Ev, loan| end.occurrence.successor.is_some_and(|next|
        facts.restored_reborrows.contains(&(end.location, next, loan)));
      let child_spans_fork = |child| self.bwf.borrow_set.location_map().get_index(child)
        .is_some_and(|(issued, _)| self.reference_effects.ends(loan)
          .filter(|end| end.release && end.fact.drop_route == DropRoute::Normal)
          .all(|end| super::dominates(body, *issued, end.fact.location)));
      // A reborrow can outlive the last direct use of the reference it
      // came through. When the compiler records both ends on the same
      // successor, the parent's holder stop identifies the source slot.
      let retained_reborrow = |end: &Ev| {
        end.end_places.is_empty() && holder.ref_local().is_some_and(|slot| {
          facts.loans.iter().any(|child| {
            if child.made_through.as_slice() != [loan] { return false; }
            let Some((issued, borrow)) = self.bwf.borrow_set.location_map().get_index(child.loan) else { return false };
            let place = borrow.borrowed_place();
            place.local == slot && place.projection.as_slice() == [ProjectionElem::Deref]
              && self.reference_effects.ends(loan).any(|stop| !stop.release
                && stop.fact.drop_route == DropRoute::Normal && stop.fact.location == *issued
                && stop.fact.end_places.iter().any(&belongs))
              && self.reference_effects.ends(child.loan).any(|release| release.release
                && release.fact.drop_route == DropRoute::Normal && release.fact.occurrence == end.occurrence)
          })
        })
      };
      let restored_by_child = |end: &Ev| facts.reborrow_parents.iter().any(|(&child, &parent)| {
        parent == loan && self.reference_effects.ends(child).any(|effect| {
          let boundary = effect.fact;
          let projected = boundary.end_places.iter().any(|slot| !slot.projection.is_empty())
            || boundary.transfer_paths.iter().flatten().any(|step| !step.place.projection.is_empty())
            || self.bwf.borrow_set.location_map().get_index(child).is_some_and(|(_, data)| {
              let place = data.borrowed_place();
              place.is_indirect() && place.projection.len() > 1
            });
          effect.release && boundary.drop_route == DropRoute::Normal && boundary.occurrence == end.occurrence
            && (projected || matches!(template, ExternalEvent::StaticDie { .. }) || child_spans_fork(child))
            && restores_referent(boundary, child)
        })
      });
      let with_reborrow = matches!(template,
        ExternalEvent::MutableDie { still_borrowed_by, .. } | ExternalEvent::StaticDie { still_borrowed_by, .. }
        if still_borrowed_by.is_empty()) && holder.ref_local().is_some()
        && self.reference_effects.ends(loan).any(|end| end.release && end.fact.drop_route == DropRoute::Normal
          && call_return(body, end.fact) && restored_by_child(end.fact));
      for (row, e) in facts
        .rows
        .iter()
        .flat_map(|r| r.facts.iter().map(move |e| (r.line, e)))
        .chain(facts.inline_holder_ends.iter().filter(|(_, e)| !e.continuing_places.is_empty()
          || recorded_stops.is_some_and(|ends| ends.iter().any(|end| std::ptr::eq(end.fact, e))))
          .map(|(r, e)| (*r, e)))
      {
        let (id, next, hold) = match e.fact {
          Fact::BorrowEnd { loan, to_line, .. } => (loan, to_line, false),
          Fact::HoldEnd { loan, to_line, .. } => (loan, to_line, true),
          _ => continue,
        };
        if id != loan || e.drop_route != DropRoute::Normal && field_releases.is_none() {
          continue;
        }
        if recorded_stops.is_some_and(|ends| !ends.iter().any(|end|
          end.release != hold && end.fact.occurrence == e.occurrence)) {
          continue;
        }
        if field_releases.is_some_and(|ends| hold || !ends.iter().any(|end|
          end.fact.occurrence == e.occurrence && end.fact.drop_route == e.drop_route)) {
          continue;
        }
        let caller = matches!(to, ResourceTy::Caller)
          && (e.caller_slot.as_ref().is_some_and(&belongs) || !hold && ends_caller_alias(e));
        if transferred_caller && !caller { continue; }
        let bypass = handoff.filter(|(source, _)| !hold
          && matches!(e.end_places.as_slice(), [place] if place == *source));
        let retained = !hold && e.drop_route == DropRoute::Normal && retained_field(e);
        let restored_slot = with_reborrow && !hold && e.wording_end_places.iter().any(&belongs);
        if !caller && !retained && !restored_slot && !e.end_places.iter().any(&belongs) && !tested_payload(e) && bypass.is_none()
          && !moved_holders.contains_key(&e.occurrence)
          && (hold || !retained_reborrow(e))
          && !joined_returns.contains(&e.occurrence) { continue; }
        if shared_stop && hold { continue; }
        if holder_stop && !transferred_caller && !shared_stop && !hold && recorded_stops.is_none() { continue 'slots; }
        if hold && recorded_stops.is_none()
          && (e.continuing_places.is_empty() || matches!(to, ResourceTy::Caller) || !joined_returns.is_empty()) {
          continue;
        }
        if hold && body[e.location.block].statements.get(e.location.statement_index).is_some_and(|statement| {
          matches!(&statement.kind, StatementKind::Assign(pair)
            if matches!(pair.1, Rvalue::Use(Operand::Move(src)) if src.as_local() == holder.ref_local())
              && moved_holders.values().any(|&(dest, _)|
                e.continuing_places.contains(dest) && dest.matches(self.tcx, pair.0)))
        }) {
          // The transfer already draws the source's stop on this edge.
          continue;
        }
        let (mut s, entry) = if holder.is_closure() {
          self.fork_site_through_false_edge(facts, &switches, row, e, next)
        } else {
          self.normal_fork_site(facts, &switches, row, e, next)
        };
        if !entry && !hold && e.drop_route == DropRoute::Normal && residual_return(self.tcx, body, e) {
          residual_bypasses.push((s.path, e.occurrence));
          continue;
        }
        if e.drop_route != DropRoute::Normal && s.path.is_empty() {
          continue;
        }
        if let Some(&(branch, a)) = s.path.last() {
          let (_, ExternalEvent::Branch { branches, branch_type, .. }) =
            branch_at(self.preprocessed_events, branch, &mut Vec::new()).unwrap()
          else {
            unreachable!()
          };
          if (!entry || joined_returns.is_empty()) && s.path.iter().any(|(id, _)| {
            matches!(
              branch_at(self.preprocessed_events, *id, &mut Vec::new()),
              Some((_, ExternalEvent::Branch { branch_type: BranchType::Loop(..), .. }))
            )
          }) {
            continue;
          }
          if handoff.is_none() && branches.iter().any(|arm| arm.decl_vars.contains(holder)) {
            continue;
          }
          let bb = &self.bwf.body[e.location.block];
          if retained && !entry && self.let_else_branches.contains(&branch)
            && e.location == body.terminator_loc(e.location.block)
            && matches!(bb.terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
              if e.occurrence.successor == Some(real_target.start_location()))
            && branches[a].source.is_some_and(|arm| {
              let mut incoming = body.basic_blocks.predecessors()[e.location.block].iter().copied()
                .filter(|&pred| crate::facts::real_successor_blocks(body, pred).contains(&e.location.block))
                .peekable();
              incoming.peek().is_some() && incoming.all(|pred|
                facts.entered(body.terminator_loc(pred), Some(e.location.block.start_location())) == Some(arm))
            })
          {
            // The successful let-else pattern is drawn after the failure
            // body. The false edge's real successor enters that binding.
            s.row = branch_type.get_start_end(a).0;
            s.before = branches[a].e_data.first().map(|(_, event)| event.get_id());
          }
          if !entry
            && e.location.statement_index == bb.statements.len()
            && matches!(bb.terminator().kind, TerminatorKind::SwitchInt { .. })
          {
            // The selected successor belongs to a decision with no leg in this drawing.
            if !hold && !joined_returns.is_empty() && e.drop_route == DropRoute::Normal {
              argument_bypasses.push((s.path, e));
            }
            continue;
          }
          if entry && e.drop_route == DropRoute::Normal {
            if branches[a].exits.contains(&BranchExit::BreakBlock) {
              labeled_breaks.insert(e.occurrence);
              if let Some((_, rap)) = bypass {
                bypass_holders.insert(e.occurrence, rap);
              }
            }
            if let Some(cases) = branches[a].source.and_then(|arm| self.fork_end_cases(arm, loan)) {
              qualified.insert((branch, a), cases);
            }
            let single_entry = branches[a].source.is_some_and(|arm| {
              facts.switches.iter().filter(|s| s.branch == Some(arm.branch) && s.arm == Some(arm.index)).count() == 1
            });
            if single_entry && tested_payload(e) {
              fieldless_edges.push((branch, a, e));
              if let (Some(arm), Some(lender)) = (branches[a].source, to.extract_rap()) {
                if let Some(state) = facts
                  .arm_boundaries
                  .get(&arm.branch)
                  .and_then(|arms| arms.get(&arm.index))
                  .and_then(|b| b.entry.as_ref())
                {
                  if lender.owner_local().is_some_and(|l| state.locals.get(lender.name()) == Some(&Some(l)))
                    && state.state.get(lender.name()) == Some(&"own")
                    && state.lent.get(lender.name()).is_none_or(Vec::is_empty)
                  {
                    vacant_lenders.insert((branch, a, *lender.hash()));
                  }
                }
              }
              continue;
            }
            if !caller {
              s.row = if !e.continuing_places.is_empty() { row } else { branch_type.get_start_end(a).0 };
            }
            s.before = branches[a].e_data.iter().find(|(l, _)| *l >= s.row).map(|(_, e)| e.get_id());
          }
        }
        if bypass.is_some() && !bypass_holders.contains_key(&e.occurrence) { continue; }
        // Moving the payload into a binding ends its tenure in the aggregate.
        // The move already represents that handoff on this leg.
        if hold
          && !holder.is_ref()
          && self.bwf.body[e.location.block].statements.get(e.location.statement_index).is_some_and(|st| {
            matches!(&st.kind, StatementKind::Assign(pair) if matches!(&pair.1, Rvalue::Use(Operand::Move(p))
            if holder.owner_local() == Some(p.local)))
          })
        {
          continue;
        }
        if e.drop_route != DropRoute::Normal {
          // An exit-only release cannot establish or invalidate coverage
          // of the normal arms. Draw it only at its own located boundary.
          exit_sites.entry((s, hold)).and_modify(|point: &mut Option<&Ev>| {
            if point.is_some_and(|old| old.occurrence != e.occurrence) { *point = None; }
          }).or_insert(Some(e));
        } else if let Some(&other) = sites.get(&(s.clone(), hold)) {
          if other.occurrence == e.occurrence { continue; }
          let Some(cases) = s.path.last().and_then(|key| qualified.get(key)).filter(|cases| {
            entry && !hold && cases.ends.contains(&other.occurrence) && cases.ends.contains(&e.occurrence)
              && facts.entered(other.location, other.occurrence.successor) == facts.entered(e.location, e.occurrence.successor)
          }) else { continue 'slots; };
          if cases.common_holder.is_none() || cases.common_holder != holder.ref_local() { continue 'slots; }
          entry_alternatives.entry(s).or_default().push(e);
        } else {
          sites.insert((s, hold), e);
        }
      }
      let represented = if !fieldless_edges.is_empty() || !qualified.is_empty() {
        self.fork_return_slots(facts, &switches, &slots, loan, to)
      } else { BTreeMap::new() };
      let events = || facts.rows.iter().flat_map(|row| &row.facts);
      let body = &self.bwf.body;
      // A call in the condition can release the loan before later
      // operands lend the same place again. An earlier exit can also
      // end it, on an edge that bypasses this call and its fork.
      let mut before_fork = sites.iter().filter(|((site, hold), end)|
        !hold && site.path.is_empty() && call_return(body, end)
          && site.before.and_then(|id| switches.get(&id)).is_some_and(|tests| tests.len() > 1));
      let incoming = before_fork.next().filter(|((_, _), call)| before_fork.next().is_none() &&
        events().filter(|end| matches!(end.fact, Fact::BorrowEnd { loan: id, .. } if id == loan)).all(|end| {
          if end.occurrence == call.occurrence { return true; }
          let Some(next) = end.occurrence.successor else { return false; };
          if !dominates(body, end.location, call.location)
            || !labeled_breaks.contains(&end.occurrence)
            || !matches!(end.end_places.as_slice(), [place] if belongs(place))
          {
            return false;
          }
          let mut work = vec![next.block];
          let mut seen = BTreeSet::new();
          while let Some(block) = work.pop() {
            if block == call.location.block { return false; }
            if seen.insert(block) {
              work.extend(crate::facts::real_successor_blocks(body, block));
            }
          }
          true
        }));
      if let Some(((site, _), end)) = incoming.filter(|(_, end)|
        matches!(end.end_places.as_slice(), [place] if belongs(place)))
      {
        let original = template.get_id();
        fallthrough_releases.insert(original);
        for (site, edge, bypass) in std::iter::once((site, *end, false)).chain(
          sites.iter().filter(|(_, edge)| labeled_breaks.contains(&edge.occurrence))
            .map(|((site, _), edge)| (site, *edge, true)),
        ) {
          let mut event = template.clone();
          identify_end(&mut event, bypass, vec![loan], self.unique_id, &mut self.end_loans);
          let id = event.get_id();
          if let Some(fork) = site.before.filter(|_| !bypass) {
            self.row_layout.end_before_fork.insert(id, fork);
            self.row_layout.pre_chain_releases.insert(id);
          }
          self.row_layout.record_arm_point(id, edge);
          split_boundaries.insert(id, vec![Boundary { loan, fact: edge, release: true, row: site.row }]);
          let stays = !bypass && site.matches(self.preprocessed_events, origin, *line, original);
          if !bypass && !stays {
            removed.insert(original);
          }
          if !stays {
            put.push((site.clone(), event, true));
          }
        }
        continue;
      }
      let post_store = sites.first_key_value().filter(|((site, hold), end)| sites.len() == 1 && !hold
        && !site.path.is_empty() && facts.direct_releases.contains_key(&(loan, end.occurrence))
        && matches!(end.exact_end_places.as_slice(), [place] if belongs(place))
        && self.drawn_references.replaced_by.values().any(|store|
          store.destination.as_local().is_some_and(|local| holder.ref_local() == Some(local))
            && store.installed.contains(&loan)
            && self.reference_effects.earlier_copy_end(self.tcx, body, *store).is_some())
        && events().filter(|e| matches!(e.fact, Fact::BorrowEnd { loan: id, .. } if id == loan))
          .all(|e| e.occurrence == end.occurrence));
      if let Some(((site, _), end)) = post_store {
        if matches!(end.end_places.as_slice(), [place] if belongs(place)) {
          let id = template.get_id();
          let boundary = crate::facts::repoints::Boundary { loan, fact: end, release: true, row: site.row };
          if !site.matches(self.preprocessed_events, origin, *line, id) {
            removed.insert(id);
            put.push((site.clone(), template.clone(), true));
          }
          if let Some(fork) = site.before {
            self.row_layout.end_before_fork.insert(id, fork);
          }
          self.row_layout.record_arm_point(id, end);
          self.drawn_references.ends.insert(id, vec![boundary]);
          continue;
        }
      }
      // A fieldless variant cannot hand back a payload. Retire its outer
      // template only after accounting for every other normal end of this
      // loan in a sibling's named reference. An outer bypass may have no
      // end place of its own, even when the nested pattern is understood.
      let sibling_calls = match fieldless_edges.as_slice() {
        &[(branch, arm, edge)] if !vacant_lenders.is_empty() || edge.caller_slot.is_some() => {
          let earlier_reborrows = loans.iter().filter(|&&id| id != loan).all(|&id| {
            let mut ends = self.reference_effects.ends(id).filter(|end| end.release).peekable();
            ends.peek().is_some() && ends.all(|end| end.fact.drop_route == DropRoute::Normal
              && end.fact.occurrence.successor.is_some_and(|next| {
                if next.block == edge.location.block {
                  next.statement_index <= edge.location.statement_index
                } else {
                  crate::facts::all_normal_paths_reach(body, next.block, edge.location.block)
                }
              }))
          });
          let mut alternatives = events().filter_map(|other| {
            let Fact::BorrowEnd { loan: n, .. } = other.fact else { return None };
            (n != loan && other.occurrence == edge.occurrence && tested_payload(other))
              .then_some(n)
          }).peekable();
          let other_lender = alternatives.peek().is_some();
          // The empty variant carries none of the joined definitions.
          // Check the payload move and ending slot for every generation
          // before placing releases for any of them.
          let moved_payload = other_lender && !vacant_lenders.is_empty()
            && edge.fieldless_operand.as_ref().is_some_and(|operand| {
              std::iter::once(loan).chain(alternatives).all(|generation| {
                let mut releases = self.reference_effects.ends(generation)
                  .filter(|end| end.release
                    && (end.fact.drop_route != DropRoute::Normal || end.fact.occurrence != edge.occurrence)).peekable();
                releases.peek().is_some() && releases.all(|end|
                  end.fact.drop_route == DropRoute::Normal
                    && call_return(body, end.fact) && moves_payload(self.tcx, body, end.fact, operand))
              })
            });
          if !earlier_reborrows || (other_lender || loans.len() > 1) && !moved_payload { None } else {
            self.fieldless_sibling_returns(facts, &switches, &slots, &represented, loan, to, (branch, arm), edge)
          }
        }
        _ => None,
      };
      if loans.len() > 1 && sibling_calls.is_none() { continue; }
      // Two sibling call returns can share a source row with another fork.
      // Their MIR successors and the drawn source arms identify both sites.
      let all_read =
        sites.len() == 2 && sites.iter().all(|((s, hold), e)| {
          !hold
            && s.path.len() == 1
            && holder.ref_local().is_some()
            && e.exact_end_places.iter().any(&belongs)
            && call_return(&self.bwf.body, e)
        }) && {
          let mut arms = sites.keys().map(|(site, _)| site.path[0]);
          let (branch, a) = arms.next().unwrap();
          let (other, b) = arms.next().unwrap();
          branch == other && a != b
        }
          && events()
            .filter(|e| matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
            .all(|e| sites.values().any(|end| end.occurrence == e.occurrence));
      // A replacement through the reference ends its loan after the
      // write. The bypass end belongs on its own edge, even if another
      // borrow of the same lender starts on that leg.
      let write_fork = holder.ref_local().zip(sites.keys().next()).is_some_and(|(local, (first, _))| {
        let [(branch, _)] = first.path.as_slice() else { return false };
        let Some((_, ExternalEvent::Branch { branches, .. })) =
          branch_at(self.preprocessed_events, *branch, &mut Vec::new()) else { return false };
        sites.len() == branches.len()
          && sites.iter().all(|((s, hold), e)| !hold && matches!(s.path.as_slice(), [(id, _)] if id == branch)
            && matches!(e.end_places.as_slice(), [p] if p.local == local.index() && p.projection.is_empty()
              && e.exact_end_places.contains(p)))
          && (0..branches.len()).all(|arm| sites.keys().any(|(s, _)| s.path == [(*branch, arm)]))
          && sites.values().any(|e| write_through(&self.bwf.body, e.location, local))
          && events().filter(|e| matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
            .all(|e| sites.values().any(|end| end.occurrence == e.occurrence))
      });
      let cases_complete = !qualified.is_empty() && events()
        .filter(|e| e.drop_route == crate::facts::DropRoute::Normal && matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
        .all(|e| sites.iter().any(|((_, hold), end)| !hold && end.occurrence == e.occurrence)
          || entry_alternatives.values().flatten().any(|end| end.occurrence == e.occurrence)
          || represented.values().any(|end| end.occurrence == e.occurrence));
      if !entry_alternatives.is_empty() && !cases_complete { continue; }
      let covers_releases = || events()
        .filter(|e| e.drop_route == crate::facts::DropRoute::Normal && matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
        .all(|e| sites.values().any(|end| end.occurrence == e.occurrence));
      // When `?` has no drawn leg, its return leaves this arm instead of
      // flowing across the later use. Put the continuing path's release
      // after that use. The early return cannot change this leg's state.
      let covers_continuing_releases = || !residual_bypasses.is_empty() && events()
        .filter(|e| e.drop_route == DropRoute::Normal && matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
        .all(|e| sites.values().any(|end| end.occurrence == e.occurrence)
          || residual_bypasses.iter().any(|(path, occurrence)| {
            *occurrence == e.occurrence && sites.keys().any(|(site, hold)| !hold && &site.path == path)
          }));
      // A decision inside a call operand may have no drawn leg. Count
      // its release only if the argument histories account for it at the
      // call, on the same enclosing leg as the placed return.
      let covered_bypass = |end: &Ev| {
        let Some((path, bypass)) = argument_bypasses.iter().find(|(_, e)| e.occurrence == end.occurrence)
        else { return false };
        let Some(successor) = bypass.occurrence.successor else { return false };
        sites.iter().any(|((site, hold), returned)| {
          let edge = returned.occurrence;
          !hold && site.path == *path && joined_returns.contains(&edge)
            && facts.joined_arguments.range((edge.at, 0)..=(edge.at, usize::MAX)).any(|(_, argument)| {
              argument.reborrows.iter().any(|(&child, origin)| {
                origin.definite_parent == Some(loan) && belongs(&origin.holder)
                  && self.reference_effects.ends(child).any(|end| end.release && end.fact.occurrence == edge)
                  && argument.loans.iter().any(|&source|
                    super::cases::joined_argument_bypass(facts, argument, source, loan, &origin.holder, bypass))
              })
            })
            && crate::facts::all_normal_paths_reach(body, successor.block, edge.at.block)
        })
      };
      let joined_call_fork = !joined_returns.is_empty()
        && events().filter(|e| e.drop_route == DropRoute::Normal && matches!(e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan))
          .all(|end| sites.values().any(|placed| placed.occurrence == end.occurrence) || covered_bypass(end))
        && sites.len() > 1 && sites.keys().all(|(site, hold)| !hold && !site.path.is_empty())
        && sites.iter().any(|((site, _), end)| {
          joined_returns.contains(&end.occurrence) && sites.keys().any(|(other, _)| {
            site.path.iter().zip(&other.path).any(|((branch, arm), (sibling, leg))| branch == sibling && arm != leg)
          })
        });
      let same_slot_fork = sites.len() > 1 && sites.iter().all(|((_, hold), end)| {
        let selected_field = holder.is_member() && !holder.is_mutref()
          && matches!(end.wording_end_places.as_slice(), [slot] if belongs(slot)
            && end.end_places.iter().all(|p| p.local == slot.local && slot.projection.starts_with(&p.projection)));
        !hold && (matches!(end.end_places.as_slice(), [p] if belongs(p))
          || bypass_holders.contains_key(&end.occurrence) || retained_reborrow(end)
          || moved_holders.contains_key(&end.occurrence) || selected_field)
      });
      // A result can carry an argument's restriction according to its
      // signature without returning a reference to that argument.
      // Keep such a restriction up to the proven edge without using it
      // as evidence of a runtime referent.
      let projected_result = if same_slot_fork && holder.is_member() {
        let mut results = facts.call_relationships.calls.iter().filter_map(|call| {
          let result = call.holders.as_ref()?.result.as_ref()?;
          if !result.argument_loans.contains(&loan) { return None; }
          let slot = result.slots.iter().find(|slot| slot.loans.contains(&loan) && belongs(&slot.place))?;
          let TerminatorKind::Call { target: Some(next), .. } = body[call.location.block].terminator().kind
          else { return None; };
          Some((&slot.place, next.start_location()))
        });
        results.next().filter(|_| results.next().is_none())
      } else { None };
      let call_result_restriction = same_slot_fork && holder.is_ref() && holder.scope_local().is_some()
        && sites.values().all(|end| {
          let key = (loan, end.occurrence);
          facts.usable_after_release.contains(&key)
            && (facts.call_result_ends.get(&key).is_some_and(|slots| slots.iter().any(&belongs))
              || projected_result.is_some_and(|(slot, returned)| {
                matches!(end.end_places.as_slice(), [place]
                  if place.local == slot.local && place.projection == slot.projection)
                  && dominates(body, returned, end.location)
              }))
        });
      // A shared copy can stop in every arm while another slot keeps the
      // loan through the join. A stop describes only the copy's tenure.
      let sibling_stops = holder_stop && !transferred_caller && !shared_stop && {
        let mut legs = sites.keys();
        let (Some((first, _)), Some((second, _)), None) = (legs.next(), legs.next(), legs.next()) else { continue };
        let ([(branch, first_arm)], [(other, second_arm)]) = (first.path.as_slice(), second.path.as_slice()) else {
          continue;
        };
        // A shared row has a joint stop marker. Leave it as a summary
        // until the layout can show both occurrences on that row.
        first.row != second.row && branch == other && first_arm != second_arm
          && !self.let_else_branches.contains(branch)
          && (switches.get(branch).is_some_and(|tests| tests.len() == 1) || recorded_stops.is_some())
          && matches!(branch_at(self.preprocessed_events, *branch, &mut Vec::new()),
            Some((_, ExternalEvent::Branch { branches, .. })) if branches.len() == 2)
          && sites.iter().all(|((_, hold), edge)| {
            matches!(edge.end_places.as_slice(), [place] if belongs(place)
              && (recorded_stops.is_some()
                || *hold && self.reference_effects.loans_outliving_place(facts, edge.occurrence, place.local, &place.projection)
                  .definite.contains(&loan)))
          })
      };
      // A move is already drawn in its own arm. Place the source's
      // remaining stops only if the destination's release accounts for
      // every normal end away from the original caller slot.
      let caller_stops = transferred_caller && !sites.is_empty() && {
          let mut paths = BTreeSet::new();
          let source_paths = sites.keys().all(|(site, hold)| {
            !hold && !site.path.is_empty() && paths.insert(&site.path)
          });
          let mut handoffs = self.reference_effects.ends(loan).filter(|end| {
            end.release && end.fact.drop_route == DropRoute::Normal
              && !sites.values().any(|edge| edge.occurrence == end.fact.occurrence)
          }).peekable();
          source_paths && handoffs.peek().is_some() && handoffs.all(|end| {
            let Some((source, dest)) = moved_release(self.tcx, body, end.fact) else { return false };
            let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
            let (site, _) = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
            belongs(source) && !site.path.is_empty()
              && sites.iter().all(|((stop, _), edge)| stop.path != site.path
                && edge.occurrence.successor.zip(end.fact.occurrence.successor).is_some_and(|(source, destination)|
                  !normal_reaches(body, source, end.fact.location) && !normal_reaches(body, destination, edge.location)))
              && slots.iter().any(|(row, event, path)| {
                let (from, to) = endpoints(event);
                matches!(to, ResourceTy::Caller)
                  && from.extract_rap().is_some_and(|rap| Self::end_slot_matches(facts, dest, rap))
                  && self.end_loans[&event.get_id()] == [loan]
                  && site.matches(self.preprocessed_events, path, *row, event.get_id())
              })
          })
        };
      // Keep the explanation on the write when its exact MIR instruction
      // is reached through one of the releases being placed. Other write
      // notes still depend on the existing drawn state.
      let write_notes: Option<Vec<_>> = self.dead_loan_checked.iter()
        .filter(|&(&(local, _), &(written_loan, _, _))| written_loan == loan
          && to.extract_rap().and_then(|lender| lender.owner_local()) == Some(local))
        .map(|(&(_, write), &(_, slot, placement))| {
          let note = match placement {
            DeadLoanPlacement::ProvedNote(id) => Some(id),
            DeadLoanPlacement::NoRepoint => None,
            DeadLoanPlacement::UnprovedRepoint => return None,
          };
          (holder.ref_local() == Some(slot) && sites.values().any(|end| {
            end.occurrence.successor.is_some_and(|to| crate::event_order::edge_dominates_use(
              &body.basic_blocks, end.occurrence.at, to, write))
          })).then_some(note)
        }).collect();
      let checked_write = write_notes.as_ref().is_some_and(|notes| !notes.is_empty());
      let explained_write = write_notes.as_ref().is_some_and(|notes| notes.iter().any(Option::is_some));
      let shared_after = |end: &Ev| facts.shared_after_release.get(&(loan, end.occurrence))
        .filter(|places| places.iter().all(|place| !belongs(place))).map(Vec::as_slice)
        .or_else(|| (checked_write && facts.usable_after_release.contains(&(loan, end.occurrence)))
          .then_some(&[][..]));
      let shared_handoff = if origin.is_empty() && holder.is_ref() && !holder.is_mutref()
        && fieldless_edges.is_empty() && write_notes.is_some() && sites.keys().any(|(_, hold)| *hold)
        && matches!(template, ExternalEvent::StaticDie { still_borrowed_by, .. } if still_borrowed_by.is_empty())
        && matches!(to, ResourceTy::Value(lender) if self.bwf.borrow_set.location_map().get_index(loan)
          .is_some_and(|(_, borrow)| borrow.kind() == rustc_middle::mir::BorrowKind::Shared
            && Self::end_slot_matches(facts, &EndPlace::new(self.tcx, borrow.borrowed_place(), String::new()), lender)))
        && sites.iter().all(|((_, hold), end)| *hold || !matches!(end.end_places.as_slice(), [place] if belongs(place))
          || shared_after(end).is_some() || facts.usable_after_release.contains(&(loan, end.occurrence))
          || end.occurrence.successor.is_some_and(|next| {
            let point = crate::facts::SegmentPoint::Edge { from: end.occurrence.at, to: next };
            to.extract_rap().is_some_and(|lender| facts.segment_points.get(&point).is_some_and(|state| {
              state.locals.get(lender.name()) == Some(&lender.scope_local())
                && state.state.get(lender.name()) == Some(&"own") && !state.parts.contains_key(lender.name())
            }))
          }))
      {
        self.shared_handoff_returns(facts, &switches, &slots, &sites, holder, loan, to)
      } else { None };
      // A sibling leg can keep a different shared loan after this
      // release. Retain that restriction when it is known on every
      // edge, even when the fork has only one level.
      let checked_shared = sites.values().all(|end| shared_after(end).is_some())
        && (checked_write || sites.keys().any(|(site, _)| site.path.len() > 1)
          || sites.values().any(|end| shared_after(end).is_some_and(|places| !places.is_empty())));
      // A boundary on a selected switch edge or inside its body can
      // belong to one arm even when the condition lowered to several
      // MIR tests. Each pair of releases must take opposite legs of
      // some common fork. Sequential forks can have overlapping histories.
      let distinct_arm_boundaries = sites.len() > 1 && fieldless_edges.is_empty()
        && (covers_releases() || covers_continuing_releases()) && {
        let mut paths = Vec::<(&Path, &Ev)>::new();
        sites.iter().all(|((site, hold), end)| {
          let Some(&(fork, arm)) = site.path.last() else { return false };
          let Some((_, ExternalEvent::Branch { branches, .. })) =
            branch_at(self.preprocessed_events, fork, &mut Vec::new()) else { return false };
          if *hold || !paths.iter().all(|(other, previous)| {
            match site.path.iter().zip(*other).find(|(a, b)| a != b) {
              Some(((branch, _), (other, _))) => branch == other,
              // A return can end the alias inside a nested fork. Its
              // successor cannot reach the release after that fork.
              None if caller_alias.is_some() && site.path.len() != other.len() =>
                end.occurrence.successor.zip(previous.occurrence.successor)
                  .is_some_and(|(after, before)| !normal_reaches(body, after, previous.location)
                    && !normal_reaches(body, before, end.location)),
              None => false,
            }
          }) {
            return false;
          }
          paths.push((&site.path, end));
          branches[arm].source.is_some_and(|source| {
            facts.entered(end.location, end.occurrence.successor) == Some(source)
              || holder.is_closure() && facts.entered_on_false_edge(body, end.occurrence) == Some(source)
              || crate::facts::location_arms(self.tcx, body, facts, end.location).contains(&source)
          })
        })
      };
      if holder_stop && !sibling_stops && !caller_stops && !(shared_stop && distinct_arm_boundaries) {
        continue;
      }
      // The borrowed local and the ending reference slot can be known
      // even when a call prevents us from proving the exact referent.
      // Require borrowck to restore access to the local on each successor.
      let initialized_holder = |end: &Ev| {
        if retained_reborrow(end) || moved_holders.contains_key(&end.occurrence) { return true; }
        let [slot] = end.end_places.as_slice() else { return false };
        let point = crate::facts::SegmentPoint::Before(end.location);
        end.exact_end_places.contains(slot) || end.wording_end_places.contains(slot)
          || facts.segment_points.get(&point).is_some_and(|state| {
            state.locals.get(&slot.name) == Some(&holder.scope_local())
              && state.state.get(&slot.name) == Some(&"own")
          })
      };
      // A guard is drawn on the approach to the candidate arm. Its
      // calls return before the guard has selected a match body. The
      // discriminant edge that enters a different arm skips those calls.
      let guarded_capture_fork = holder.is_closure() && same_slot_fork && covers_releases()
        && sites.iter().any(|((bypass, _), end)| {
          let [(fork, skipped)] = bypass.path.as_slice() else { return false };
          let Some((_, ExternalEvent::Branch { branch_type: BranchType::Match(..), branches, .. })) =
            branch_at(self.preprocessed_events, *fork, &mut Vec::new()) else { return false };
          let Some(successor) = end.occurrence.successor else { return false };
          let Some(skipped_arm) = branches[*skipped].source else { return false };
          if end.fieldless_operand.is_none() || facts.entered(end.location, Some(successor)) != Some(skipped_arm) {
            return false;
          }
          let mut taken = crate::facts::real_successor_blocks(body, end.location.block).into_iter()
            .filter(|&block| block != successor.block);
          let Some(taken) = taken.next().filter(|_| taken.next().is_none()) else { return false };
          sites.iter().all(|((site, _), returned)| {
            if site == bypass { return true; }
            matches!(site.path.first(), Some((id, arm)) if id == fork && arm != skipped)
              && call_return(body, returned)
              && crate::event_order::edge_dominates_use(&body.basic_blocks, end.location,
                taken.start_location(), returned.location)
              && sites.keys().all(|(other, _)| site == other || site.path.iter().zip(&other.path)
                .any(|((id, arm), (other_id, other_arm))| id == other_id && arm != other_arm))
          })
        });
      let closure_fork = holder.is_closure() && sites.iter().all(|((site, _), end)| {
        site.path.iter().all(|&(branch, _)| match branch_at(self.preprocessed_events, branch, &mut Vec::new()) {
          Some((_, ExternalEvent::Branch { branch_type: BranchType::If(..), .. })) => true,
          Some((_, ExternalEvent::Branch { branch_type: BranchType::Match(..), .. })) =>
            call_return(body, end) || facts.entered_on_false_edge(body, end.occurrence).is_some(),
          _ => false,
        })
      });
      let owner_fork_boundaries = (guarded_capture_fork || distinct_arm_boundaries && same_slot_fork
        && (holder.ref_local().is_some() || holder.holds_borrow() || closure_fork))
        // Let-else success has a separate boundary after the failure body.
        // Its placement still belongs to the let-else pass.
        && sites.keys().all(|(site, _)| site.path.iter().all(|(branch, _)| !self.let_else_branches.contains(branch)))
        && matches!(template, ExternalEvent::StaticDie { still_borrowed_by, .. }
          | ExternalEvent::MutableDie { still_borrowed_by, .. } if still_borrowed_by.is_empty())
        && self.bwf.borrow_set.location_map().get_index(loan).is_some_and(|(issued, data)| {
          let place = data.borrowed_place();
          let projected = EndPlace::new(self.tcx, place, String::new());
          let direct = matches!(to, ResourceTy::Value(rap) if !rap.is_ref() && !place.is_indirect()
            && Self::end_slot_matches(facts, &projected, rap));
          let boxed = matches!(to, ResourceTy::Value(rap) | ResourceTy::Deref(rap)
            if !rap.is_ref() && !rap.is_member() && rap.owner_local() == Some(place.local)
              && place.projection.as_slice() == [ProjectionElem::Deref]
              && body.local_decls[place.local].ty.is_box());
          (direct || boxed)
            && sites.values().all(|end| super::dominates(body, *issued, end.location)
            && facts.usable_after_release.contains(&(loan, end.occurrence)) && initialized_holder(end))
        }) && write_notes.is_some();
      let checked_arm = |branch, arm: usize, end: &Ev| {
        if self.let_else_branches.contains(&branch) { return false; }
        if switches.get(&branch).is_some_and(|tests| tests.len() == 1) { return true; }
        let Some((_, ExternalEvent::Branch { branches, .. })) =
          branch_at(self.preprocessed_events, branch, &mut Vec::new())
        else { return false; };
        let Some(source) = branches[arm].source else { return false; };
        let mut entries = facts.switches.iter()
          .filter(|e| e.branch == Some(source.branch) && e.arm == Some(source.index));
        let Some(entry) = entries.next().filter(|_| entries.next().is_none()) else { return false; };
        let from = entry.edge.switch;
        let to = entry.edge.successor.start_location();
        let at = if end.occurrence.at == from && end.occurrence.successor == Some(to) {
          to
        } else if crate::facts::location_arms(self.tcx, body, facts, end.location).contains(&source) {
          end.location
        } else {
          return false;
        };
        // The selected edge must be on every executable path to the
        // boundary. A match guard's false edges also make rustc check
        // paths that cannot reach this arm at runtime.
        let mut pending = vec![at.block];
        let mut seen = BTreeSet::new();
        while let Some(block) = pending.pop() {
          if block == rustc_middle::mir::START_BLOCK { return false; }
          if !seen.insert(block) { continue; }
          pending.extend(body.basic_blocks.predecessors()[block].iter().copied().filter(|&pred| {
            (pred, block) != (from.block, to.block)
              && crate::facts::real_successor_blocks(body, pred).contains(&block)
          }));
        }
        true
      };
      // When every normal release has the same proven reference slot,
      // distinguish the legs by their MIR occurrences. A fork can have
      // several nested bypasses and its last use need not be a call.
      let reference_fork = holder.is_ref() && same_slot_fork && fieldless_edges.is_empty()
        && to.extract_rap().is_some_and(|lender| {
          let tracked = self.bwf.borrow_set.location_map().get_index(loan);
          let actual = tracked.map(|(at, data)| (*at, data.borrowed_place())).or_else(|| {
            // Borrowck need not track a shared reborrow through a
            // shared reference. Its MIR assignment still identifies
            // the issuing place.
            let issued = facts.loans.iter().find(|info| info.loan == loan && info.source == "untracked")?.issue?;
            let StatementKind::Assign(pair) = &body[issued.block].statements.get(issued.statement_index)?.kind
            else { return None };
            let Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Shared, place) = pair.1 else { return None };
            Some((issued, place))
          });
          let Some((issued, borrowed)) = actual else { return false };
          let place = crate::facts::resolve_temp_deref(self.tcx, body, borrowed);
          let shared_reborrow = tracked.is_none() && place.projection.as_slice() == [ProjectionElem::Deref]
            && matches!(body.local_decls[place.local].ty.kind(),
              rustc_middle::ty::Ref(_, _, rustc_hir::Mutability::Not));
          if tracked.is_none() && !shared_reborrow { return false; }
          let whole_place = match place.projection.as_slice() {
            [] => lender.owner_local() == Some(place.local),
            [ProjectionElem::Deref] => lender.ref_local() == Some(place.local),
            _ => false,
          };
          // The caller's loan is the reference being reborrowed. It
          // protects the referent from the caller, while this column is
          // allowed to use it again when the child loan ends.
          let caller_parent = |other: &crate::facts::LoanInfo| place.is_indirect() && other.source == "caller"
            && facts.loans.iter().any(|current| current.loan == loan && current.made_through.contains(&other.loan));
          // A region may still mention a loan on a sibling of its
          // issuance. That sibling has no original reference to return.
          // Independent named loans need a combined view of the lender
          // before any one of their ends is moved onto an earlier leg.
          let restores_lender = sites.values().all(|end| {
            if place.projection.is_empty() {
              facts.usable_after_release.contains(&(loan, end.occurrence))
            } else {
              restores_referent(end, loan)
            }
          });
          let unshared = matches!(template,
            ExternalEvent::MutableDie { still_borrowed_by, .. } | ExternalEvent::StaticDie { still_borrowed_by, .. }
            if still_borrowed_by.is_empty());
          whole_place && sites.values().all(|end| super::dominates(body, issued, end.location))
            && (!holder.is_mutref() || unshared && restores_lender)
            && (restores_lender || shared_reborrow || checked_shared || call_result_restriction
              || facts.loans.iter().all(|other| other.loan == loan || other.lender_local != Some(place.local)
              || other.direct_locals.is_empty() || caller_parent(other)))
            && write_notes.is_some()
        })
        && {
          let mut paths = BTreeSet::new();
          let fork = sites.keys().next().and_then(|(site, _)| site.path.get(origin.len())).map(|(id, _)| id);
          sites.iter().all(|((site, _), end)| {
            let Some(path) = site.path.strip_prefix(origin.as_slice()) else { return false };
            paths.insert(site.path.as_slice())
              && path.first().is_some_and(|(id, _)| Some(id) == fork)
              && path.iter().all(|&(id, arm)| checked_arm(id, arm, end))
          })
        }
        && (call_result_restriction || sites.values().all(|end| {
          end.exact_end_places.iter().any(&belongs) || end.wording_end_places.iter().any(&belongs)
        }))
        && covers_releases();
      // A field reborrow can keep its parent live after the source
      // reference stops. The parent might only reach the field on some
      // histories. Move the field template only when all normal releases
      // are accounted for, and both sides of the same fork are drawn.
      let retained_field_fork = origin.is_empty() && !holder_stop && !holder.is_mutref()
        && matches!(template, ExternalEvent::StaticDie { still_borrowed_by, .. } if still_borrowed_by.is_empty())
        && sites.len() > 1 && covers_releases()
        && sites.keys().next().and_then(|(site, _)| site.path.first()).is_some_and(|&(fork, _)| {
          let mut arms = BTreeSet::new();
          sites.iter().all(|((site, hold), end)| !hold && retained_field(end)
            && matches!(site.path.as_slice(), [(id, arm)] if *id == fork && arms.insert(*arm)))
        });
      // Only the break's successor bypasses the fall-through call. The
      // call's return and the switch's exit must remain separate sites.
      let jump_fork = !labeled_breaks.is_empty() && holder.is_ref() && same_slot_fork
        && sites.values().all(|end| labeled_breaks.contains(&end.occurrence) || call_return(&self.bwf.body, end))
        && sites.values().any(|end| call_return(&self.bwf.body, end)) && covers_releases();
      if !bypass_holders.is_empty() && !jump_fork { continue; }
      // A receiver can use an older stored loan and store a different
      // one in the same call. Only the call's normal return releases
      // the older loan on this leg.
      let storage_fork = !holder.is_ref() && same_slot_fork && sites.keys().all(|(site, _)| !site.path.is_empty());
      let receiver_fork = storage_fork
        && sites.values().any(|end| {
          call_return(&self.bwf.body, end) && facts.call_relationships.call(end.occurrence.at)
            .and_then(|call| call.holders.as_ref()?.receiver.as_ref())
            .is_some_and(|receiver| end.end_places.contains(&receiver.place) && receiver.loans.iter().any(|input|
              input.loan != loan && input.definite_source
                && receiver.stored_arguments.contains(&input.argument)))
        }) && covers_releases();
      // The move and its following call belong to one arm. The other
      // releases end the loan on switch edges, independently of that move.
      let moved_receiver_fork = storage_fork && holder.owner_local().is_some_and(|local| {
        let consumed_at = |end: &Ev| {
          call_return(&self.bwf.body, end) && events().any(|event| {
            event.place_local == Some(local) && matches!(event.fact, Fact::Move { .. })
              && event.location.block == end.location.block
              && event.location.statement_index < end.location.statement_index
              && matches!(&self.bwf.body[event.location.block].statements[event.location.statement_index].kind,
                StatementKind::Assign(pair) if matches!(pair.1, Rvalue::Use(Operand::Move(place)) if place.as_local() == Some(local)))
          })
        };
        sites.values().all(|end| matches!(end.end_places.as_slice(), [place] if
          place.local == local.index() && place.projection.is_empty()))
          && sites.values().any(|end| consumed_at(end))
          && sites.values().any(|end| facts.entered(end.location, end.occurrence.successor).is_some())
          && sites.values().all(|end| consumed_at(end) || facts.entered(end.location, end.occurrence.successor).is_some())
          && covers_releases()
      });
      // Two histories can put different loans into one opaque slot.
      // Keep each template's lender and require the same bypass and
      // call-return occurrences for an alternative reaching that slot.
      let joined_holder_fork = storage_fork && sites.len() == 2
        && sites.values().any(|end| call_return(&self.bwf.body, end))
        && sites.values().any(|end| facts.entered(end.location, end.occurrence.successor).is_some())
        && facts.loans.iter().find(|info| info.loan == loan).is_some_and(|info| {
          facts.loans.iter().filter(|other| info.alternative_to(other)).any(|other| {
            sites.values().all(|end| events().any(|alternative| {
              alternative.occurrence == end.occurrence && alternative.drop_route == DropRoute::Normal
                && alternative.end_places == end.end_places
                && matches!(alternative.fact, Fact::BorrowEnd { loan: id, .. } if id == other.loan)
            }))
          })
        }) && covers_releases();
      // Require releases of the incoming slot itself: one on the
      // executable pattern edge and one on the sibling's normal return.
      let caller_pattern_fork = matches!(to, ResourceTy::Caller) && sites.len() == 2
        && {
          let mut paths = sites.keys().filter_map(|(site, _)| site.path.split_last());
          matches!((paths.next(), paths.next()), (Some((&(b, a), parent)), Some((&(c, d), other)))
            if b == c && a != d && parent == other)
        }
        && sites.values().any(|end| {
          let bb = &self.bwf.body[end.location.block];
          end.location.statement_index == bb.statements.len()
            && matches!(bb.terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
              if end.occurrence.successor == Some(real_target.start_location()))
        })
        && sites.values().any(|end| call_return(&self.bwf.body, end));
      let caller_write = matches!(to, ResourceTy::Caller) && holder.ref_local().is_some_and(|slot| {
        let Some((first, _)) = sites.keys().next() else { return false };
        let [(branch, _)] = first.path.as_slice() else { return false };
        let mut arms = BTreeSet::new();
        sites.len() > 1 && sites.iter().all(|((site, hold), end)| {
          !hold && matches!(site.path.as_slice(), [(id, arm)] if id == branch && arms.insert(*arm))
            && (write_through(body, end.location, slot)
              || facts.entered(end.location, end.occurrence.successor).is_some())
        }) && sites.values().any(|end| write_through(body, end.location, slot))
      });
      let caller_bypass = matches!(to, ResourceTy::Caller) && sites.len() == 2
        && facts.reborrow_parents.iter().any(|(&child, &parent)| parent == loan && child_spans_fork(child))
        && {
        let mut sites = sites.iter();
        let (((first, _), left), ((second, _), right)) = (sites.next().unwrap(), sites.next().unwrap());
        matches!((first.path.as_slice(), second.path.as_slice()), ([(a, i)], [(b, j)]) if a == b && i != j
          && switches.get(a).is_some_and(|tests| tests.len() == 1))
          && ((facts.entered(left.location, left.occurrence.successor).is_some() && call_return(body, right))
            || (facts.entered(right.location, right.occurrence.successor).is_some() && call_return(body, left)))
      };
      let caller_siblings = (matches!(to, ResourceTy::Caller) && sites.len() == 2).then(|| {
        let mut legs = sites.iter();
        let (((first, _), left), ((second, _), right)) = (legs.next().unwrap(), legs.next().unwrap());
        let (Some((&(branch, arm), parent)), Some((&(other, sibling), enclosing))) =
          (first.path.split_last(), second.path.split_last()) else { return None };
        (branch == other && arm != sibling && parent == enclosing)
          .then_some((branch, (arm, *left), (sibling, *right)))
      }).flatten();
      // Each call can reborrow the incoming reference on its own leg.
      let caller_sibling_calls = caller_siblings.is_some_and(|(branch, (a, left), (b, right))| {
        checked_arm(branch, a, left) && checked_arm(branch, b, right)
          && call_return(body, left) && call_return(body, right)
      });
      // A short-circuit test can skip the last call using the slot.
      // The call otherwise returns before its result is tested, so that
      // release covers paths where the later test chooses either arm.
      let caller_condition_bypass = caller_siblings.and_then(|(branch, (_, left), (_, right))| {
        let (entry, returned) = if call_return(body, right) { (left, right) } else { (right, left) };
        let bypass = entry.occurrence.successor?;
        let test = returned.occurrence.successor?;
        if !call_return(body, returned) || facts.entered(entry.location, Some(bypass)).is_none()
          || !switches.get(&branch).is_some_and(|tests| tests.contains(&entry.location) && tests.contains(&test)) {
          return None;
        }
        let successors = crate::facts::real_successor_blocks(body, entry.location.block);
        let mut called = successors.into_iter().filter(|&block| block != bypass.block).peekable();
        (called.peek().is_some() && called.all(|block|
          crate::facts::all_normal_paths_reach(body, block, returned.location.block)))
          .then_some(entry.occurrence)
      });
      // The child and caller return can be on the very same occurrence.
      // A child template still outside the arms would draw its reacquire
      // after the caller slot has already released the referent there.
      let mut coincident_reborrow = false;
      let ordered_caller_children = matches!(to, ResourceTy::Caller)
        && facts.loans.iter().filter(|child| child.made_through.contains(&loan)).all(|child| {
          slots.iter().filter(|(_, event, _)| {
            self.end_loans[&event.get_id()].contains(&child.loan)
              && endpoints(event).1.extract_rap() == Some(holder)
          }).all(|(row, event, path)| {
            sites.iter().all(|((site, _), edge)| {
              self.reference_effects.ends(child.loan).filter(|end| end.release && end.fact.occurrence == edge.occurrence)
                .all(|end| {
                  if path.iter().zip(&site.path).any(|((fork, arm), (other, sibling))| fork == other && arm != sibling) {
                    return true;
                  }
                  let exact_loan = self.end_loans[&event.get_id()] == [child.loan];
                  let coincident = exact_loan && self.arm_reborrow_release(facts, event, child.loan, site, end.fact);
                  coincident_reborrow |= coincident;
                  let id = event.get_id();
                  let recorded = |id| split_boundaries.get(&id).or_else(|| self.drawn_references.ends.get(&id))
                    .is_some_and(|ends| ends.iter().any(|placed| placed.release && placed.key() == end.key()));
                  let placed = put.iter().any(|(dest, mark, _)| {
                    dest.path == site.path && dest.row == site.row && recorded(mark.get_id())
                  });
                  let on_leg = site.matches(self.preprocessed_events, path, *row, id)
                    && (recorded(id) || self.end_loans[&id].iter().all(|&loan| {
                      self.reference_effects.ends(loan).any(|release| {
                        let Fact::BorrowEnd { to_line, .. } = release.fact.fact else { return false; };
                        if !release.release || release.fact.occurrence != edge.occurrence { return false; }
                        let (child_site, _) = self.normal_fork_site(facts, &switches, release.row, release.fact, to_line);
                        child_site.matches(self.preprocessed_events, path, *row, id)
                      })
                    }));
                  placed || on_leg || coincident || exact_loan && self.recorded_shared_holder_stops(facts, event, child.loan).is_some_and(|stops| {
                    stops.iter().any(|stop| {
                      let Fact::HoldEnd { to_line, .. } = stop.fact.fact else { return false };
                      let (stopped, _) = self.normal_fork_site(facts, &switches, stop.row, stop.fact, to_line);
                      stopped.path == site.path && crate::facts::repoints::precedes(body, stop.fact, end.fact)
                    })
                  })
                })
            })
          })
        });
      let caller_arm_boundaries = distinct_arm_boundaries && ordered_caller_children;
      let caller_fork = matches!(to, ResourceTy::Caller)
        && (caller_pattern_fork || caller_write || caller_bypass || caller_sibling_calls || caller_condition_bypass.is_some()
          || caller_arm_boundaries || sites.keys().any(|(site, _)| site.path.len() > 1))
        && sites.iter().all(|((site, hold), e)| {
          !hold && !site.path.is_empty() && e.caller_slot.as_ref().is_some_and(&belongs)
        }) && covers_releases() && ordered_caller_children;
      let caller_alias_fork = caller_alias.is_some() && distinct_arm_boundaries
        && sites.values().all(|edge| ends_caller_alias(edge));
      // A local or caller reference can finish when its last reborrow
      // ends. The old generation also finishes on the edge that skips
      // that use. Keep the parent on both legs of the same fork.
      let parent_reborrow_fork = with_reborrow && sites.len() == 2 && covers_releases() && {
          let mut legs = sites.iter();
          let (((first, first_hold), left), ((second, second_hold), right)) =
            (legs.next().unwrap(), legs.next().unwrap());
          let (entry, release) = if call_return(body, right) { (left, right) } else { (right, left) };
          !first_hold && !second_hold
            && matches!((first.path.as_slice(), second.path.as_slice()),
              ([(x, i)], [(y, j)]) if x == y && i != j)
            && facts.entered(entry.location, entry.occurrence.successor).is_some()
            && call_return(body, release)
            && sites.values().all(|end| {
              end.wording_end_places.iter().any(&belongs) || end.caller_slot.as_ref().is_some_and(&belongs)
            })
            && restored_by_child(release)
        };
      let field_fork = sites.len() > 1 && sites.keys().any(|(site, _)| !site.path.is_empty())
        && field_releases.is_some_and(|ends| ends.iter().filter(|end| end.fact.drop_route == DropRoute::Normal)
          .all(|end| sites.values().any(|edge| edge.occurrence == end.fact.occurrence)));
      // Copying the reference in one arm does not move its lender.
      // Its release can mention both the field and the copied binding.
      // On the bypass edge only the field can supply this loan.
      let field_copy_fork = (holder.is_member() && holder.is_ref() && !holder.is_mutref()
        && sites.len() == 2 && covers_releases()).then(|| {
          let mut ends = sites.iter();
          let (first, second) = (ends.next().unwrap(), ends.next().unwrap());
          let (bypass, copied) = if facts.entered(first.1.location, first.1.occurrence.successor).is_some() {
            (first, second)
          } else {
            (second, first)
          };
          let (((entry, entry_hold), bypass), ((use_site, use_hold), copy)) = (bypass, copied);
          let sibling = !entry_hold && !use_hold
            && matches!(entry.path.split_last(), Some((&(branch, arm), parent))
              if matches!(use_site.path.strip_prefix(parent), Some([(id, other)]) if *id == branch && *other != arm))
            && facts.entered(bypass.location, bypass.occurrence.successor).is_some()
            && matches!(bypass.end_places.as_slice(), [place] if belongs(place))
            && copy.occurrence.successor == Some(copy.location.successor_within_block());
          if !sibling { return None; }
          let at = copy.location;
          let StatementKind::Assign(assign) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
          let Rvalue::Use(Operand::Copy(place)) = assign.1 else { return None };
          let dest = copy.transfer_paths.iter().find_map(|path| {
            let [.., source, dest] = path.as_slice() else { return None };
            (belongs(&source.place) && source.place.matches(self.tcx, place)
              && dest.assigned_at == Some((at.block.index(), at.statement_index))
              && dest.place.matches(self.tcx, assign.0)).then_some(&dest.place)
          })?;
          Some((use_site, *copy, dest))
        }).flatten();
      // A return already drawn from the copied binding covers this
      // occurrence. The field stops on the same copy without giving the
      // lender back a second time.
      let copied_field_stop = field_copy_fork.and_then(|(site, edge, place)| {
        let mut returns = slots.iter().filter(|(row, event, path)| {
          matches!(event, ExternalEvent::StaticDie { .. })
            && endpoints(event).1 == to
            && endpoints(event).0.extract_rap().is_some_and(|r| Self::end_slot_matches(facts, place, r))
            && site.matches(self.preprocessed_events, path, *row, event.get_id())
            && self.drawn_references.ends.get(&event.get_id()).is_some_and(|ends| {
              matches!(ends.as_slice(), [end] if end.release && end.loan == loan
                && end.fact.occurrence == edge.occurrence && end.fact.drop_route == DropRoute::Normal)
            })
        });
        returns.next().filter(|_| returns.next().is_none()).map(|(_, event, _)| (edge, place, event.get_id()))
      });
      let field_copy_fork = field_copy_fork.is_some();
      // A generation created inside this arm cannot release its loan on
      // a sibling path. The only release may be the store of an unused
      // reference, or a later use in the same arm.
      let issued_generation_arm = holder.is_ref() && field_releases.is_none()
        && sites.len() == 1 && sites.first_key_value().is_some_and(|((site, hold), edge)| {
          if *hold || site.path.is_empty() { return false; }
          let exact_slot = edge.exact_end_places.iter().any(&belongs);
          let named_slot = exact_slot || edge.wording_end_places.iter().any(&belongs);
          let usable = facts.usable_after_release.contains(&(loan, edge.occurrence));
          let mutable_loan = matches!(template, ExternalEvent::MutableDie { .. });
          let returns_unshared = matches!(template,
            ExternalEvent::StaticDie { still_borrowed_by, .. } | ExternalEvent::MutableDie { still_borrowed_by, .. }
            if still_borrowed_by.is_empty());
          let store = self.reference_effects.stores.get(&Occurrence {
            at: edge.occurrence.at, exit: None, successor: None,
          });
          let field_store = holder.is_member() && edge.occurrence.successor == Some(edge.location.successor_within_block())
            && store.is_some_and(|store| store.installed.contains(&loan)
              && matches!(edge.end_places.as_slice(), [slot] if belongs(slot) && slot.matches(self.tcx, store.destination)))
            && usable;
          let issued_on_path = self.arm_reborrow_release(facts, template, loan, site, edge) || returns_unshared
            && self.bwf.borrow_set.location_map().get_index(loan)
              .is_some_and(|(issued, borrow)| {
                if !self.shares_ending_arm(facts, site, *issued, edge) { return false; }
                let place = crate::facts::resolve_temp_deref(self.tcx, body, borrow.borrowed_place());
                let local_call = !holder.is_member() && holder.ref_local().is_some() && call_return(body, edge);
                match to {
                  ResourceTy::Value(lender) if !lender.is_ref() && !lender.is_member() => {
                    // A join can pass another generation of the same slot.
                    // The child reborrow identifies this generation on the
                    // histories which actually carry it into the call.
                    let joined_generation = joined_returns.contains(&edge.occurrence)
                      && facts.joined_arguments.range((edge.location, 0)..=(edge.location, usize::MAX))
                        .any(|(_, argument)| argument.reborrows.iter().any(|(&child, origin)| {
                          origin.definite_parent == Some(loan) && belongs(&origin.holder)
                            && self.reference_effects.ends(child).any(|end| end.release
                              && end.fact.occurrence == edge.occurrence)
                        }));
                    let established_slot = if mutable_loan {
                      exact_slot && usable
                    } else {
                      named_slot || usable && matches!(edge.end_places.as_slice(), [slot] if belongs(slot))
                    };
                    let installed_here = usable && !mutable_loan
                      && matches!(edge.end_places.as_slice(), [slot] if belongs(slot)
                        && self.reference_effects.stores.values().any(|store| {
                          store.installed == [loan] && slot.matches(self.tcx, store.destination)
                            && super::dominates(body, *issued, store.fact.location)
                            && super::dominates(body, store.fact.location, edge.location)
                        }));
                    place.as_local().is_some_and(|local| lender.owner_local() == Some(local))
                      && (local_call && joined_generation
                        || dominates(body, *issued, edge.location)
                          && (installed_here || field_store && (!mutable_loan || exact_slot)
                            || local_call && established_slot))
                  }
                  _ => false,
                }
              });
          let direct_boundary = facts.direct_releases.contains_key(&(loan, edge.occurrence))
            && (holder.is_member() || (holder.is_mutref() || matches!(template, ExternalEvent::StaticDie { .. }))
              && store.is_some_and(|store| store.installed.contains(&loan) && store.destination.as_local() == holder.ref_local()));
          (issued_on_path || direct_boundary)
            && events().filter(|e| matches!(e.fact, Fact::BorrowEnd { loan: id, .. } if id == loan))
              .all(|e| e.occurrence == edge.occurrence && e.drop_route == edge.drop_route)
        });
      // A store between two decisions can install a generation that
      // reaches the body's call and can also reach the alternative's
      // call. On that alternative the existing joined mark describes
      // both possible references. Only the definite leg needs this
      // generation's separate return.
      let condition_alternative = (same_slot_fork && sites.len() == 2 && covers_releases()
        && facts.conditional_ends.contains(&loan)).then(|| {
        let ResourceTy::Value(lender) = to else { return None };
        let (issued, borrow) = self.bwf.borrow_set.location_map().get_index(loan)?;
        if holder.is_member() || holder.ref_local().is_none()
          || borrow.borrowed_place().as_local()? != lender.owner_local()? {
          return None;
        }
        let mut legs = sites.iter();
        let (((first, _), left), ((second, _), right)) = (legs.next().unwrap(), legs.next().unwrap());
        let ([(branch, a)], [(other, b)]) = (first.path.as_slice(), second.path.as_slice()) else { return None };
        if branch != other || a == b || !call_return(body, left) || !call_return(body, right) { return None; }
        let tests = switches.get(branch)?;
        if !tests.iter().any(|&test| super::dominates(body, test, *issued))
          || !tests.iter().any(|&test| super::dominates(body, *issued, test)) {
          return None;
        }
        let dominates = |end: &Ev| super::dominates(body, *issued, end.location);
        let (definite, alternative, site) = match (dominates(left), dominates(right)) {
          (true, false) => (*left, *right, second),
          (false, true) => (*right, *left, first),
          _ => return None,
        };
        let proven_referent = definite.exact_end_places.iter().any(&belongs) || definite.wording_end_places.iter().any(&belongs);
        let key = (loan, definite.occurrence);
        // A call's result can install the borrowck restriction even
        // when the returned referent itself cannot be identified.
        let proven_restriction = facts.usable_after_release.contains(&key)
          && self.reference_effects.stores.values().any(|store| {
            store.destination.as_local() == holder.ref_local() && store.installed == [loan]
              && super::dominates(body, *issued, store.fact.location)
              && super::dominates(body, store.fact.location, definite.location)
          });
        if !proven_referent && !proven_restriction {
          return None;
        }
        let events = events_at(self.preprocessed_events, &site.path)?;
        let mut summaries = events.iter().filter(|(row, event)| {
          matches!(event, ExternalEvent::OrAltBorrow { ro, into, end: true, chain: Some(_), .. }
            if ro.owner_local() == lender.owner_local() && into.ref_local() == holder.ref_local())
            && site.matches(self.preprocessed_events, &site.path, *row, event.get_id())
        });
        let (_, event) = summaries.next().filter(|_| summaries.next().is_none())?;
        Some((alternative.occurrence, event.get_id()))
      }).flatten();
      // The loan ends on the edge that makes a subsequent move legal.
      // A use on a different leg cannot keep this lender borrowed into
      // the arm that moves it.
      let body = &self.bwf.body;
      let issued = self.bwf.borrow_set.location_map().get_index(loan).and_then(|(_, data)| data.borrowed_place().as_local());
      // With a single MIR decision, a direct loan can end on entry to
      // one arm and on the last call's return on the other. Ending the
      // bypass at a later overwrite would leave the lender restricted
      // even during the arm's earlier statements.
      let entry_and_call = same_slot_fork && holder.is_ref() && sites.len() == 2
        && fieldless_edges.is_empty()
        && matches!(to, ResourceTy::Value(lender) if issued.is_some() && issued == lender.owner_local())
        && sites.iter().all(|((site, _), end)| {
          site.path.len() == 1 && matches!(end.exact_end_places.as_slice(), [place] if belongs(place))
        })
        && sites.iter().any(|((site, _), end)| {
          let (branch, arm) = site.path[0];
          let Some(test) = switches.get(&branch).filter(|tests| tests.len() == 1).map(|tests| tests[0])
          else { return false };
          end.location == test && facts.entered(test, end.occurrence.successor).is_some()
            && sites.iter().any(|((other, _), release)| {
              matches!(other.path.as_slice(), [(id, other_arm)] if *id == branch && *other_arm != arm)
                && call_return(body, release)
            })
        }) && covers_releases();
      // A consuming call can move the reference into a value with its
      // own release mark. The original slot releases only on the edge
      // that bypasses the transfer.
      let mut call_handoff_returns = Vec::new();
      let call_handoff_bypass = holder.is_mutref().then(|| {
          let mut bypasses = sites.iter().filter(|((_, hold), bypass)| !hold
            && matches!(bypass.exact_end_places.as_slice(), [p] if belongs(p))
            && facts.entered(bypass.location, bypass.occurrence.successor).is_some());
          let ((entry, _), bypass) = bypasses.next().filter(|_| bypasses.next().is_none())?;
          let (&(branch, arm), parent) = entry.path.split_last()?;
          let mut other = self.reference_effects.ends(loan).filter(|end| end.release
            && end.fact.drop_route == DropRoute::Normal && end.fact.occurrence != bypass.occurrence).peekable();
          (other.peek().is_some() && other.all(|end| {
            let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { return false };
            let (site, _) = self.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
            if !matches!(site.path.strip_prefix(parent), Some([(id, sibling), ..]) if *id == branch && *sibling != arm) {
              return false;
            }
            let dest = (|| {
              let [path] = end.fact.transfer_paths.as_slice() else { return None };
              let [.., source, dest] = path.as_slice() else { return None };
              if !belongs(&source.place) || end.fact.end_places.as_slice() != std::slice::from_ref(&dest.place) {
                return None;
              }
              let (block, statement_index) = dest.assigned_at?;
              let call = Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index };
              let result = facts.call_relationships.call(call)?.holders.as_ref()?.result.as_ref()?;
              (moved_call_operand(self.tcx, body, call, &source.place) && result.argument_loans.contains(&loan)
                && result.slots.iter().any(|slot| slot.place == dest.place && slot.loans.contains(&loan)))
                .then_some(&dest.place)
            })().or_else(|| self.moved_call_result_slot(facts, end, holder));
            let Some(dest) = dest else { return false; };
            let mut releases = slots.iter().filter(|(row, event, path)| {
              let (from, lender) = endpoints(event);
              let id = event.get_id();
              matches!(event, ExternalEvent::MutableDie { .. }) && lender == to
                && from.extract_rap().is_some_and(|rap| Self::end_slot_matches(facts, dest, rap))
                && self.end_loans[&id] == [loan] && site.matches(self.preprocessed_events, path, *row, id)
                && self.drawn_references.ends.get(&id).is_none_or(|ends| {
                  ends.iter().all(|drawn| drawn.release && drawn.key() == end.key())
                })
            });
            let Some((_, event, _)) = releases.next().filter(|_| releases.next().is_none()) else { return false };
            call_handoff_returns.push((event.get_id(), end));
            true
          })).then_some(bypass.occurrence)
        }).flatten();

      let before_move = sites.len() > 1 && issued.is_some() && issued == to.extract_rap().and_then(|rap| rap.owner_local())
        && sites.values().any(|end| {
          let Some(next) = end.occurrence.successor else { return false };
          if facts.entered(end.location, Some(next)).is_none() { return false; }
          let blocks = &body.basic_blocks;
          let dom = blocks.dominators();
          // A FalseEdge can target this arm for borrow checking. Only
          // executable predecessors can reach the move in the drawing.
          let forced = blocks.predecessors()[next.block].iter().all(|&pred| pred == end.location.block
            || !crate::facts::real_successor_blocks(body, pred).contains(&next.block)
            || dom.dominates(next.block, pred));
          forced && events().any(|event| event.place_local == issued && matches!(event.fact, Fact::Move { .. })
            && next.dominates(event.location, dom))
        }) && covers_releases();
      if !origin.is_empty() && !(reference_fork && (explained_write || caller_reborrow)) {
        continue;
      }
      if !sibling_stops && !caller_stops && !shared_stop && !cases_complete && sibling_calls.is_none() && !all_read && !write_fork && !caller_fork && !field_fork
        && !before_move && !jump_fork && !receiver_fork && !moved_receiver_fork && !joined_holder_fork
        && !entry_and_call && !reference_fork && !owner_fork_boundaries
        && !joined_call_fork && !issued_generation_arm && condition_alternative.is_none()
        && !field_copy_fork && !retained_field_fork && !parent_reborrow_fork && call_handoff_bypass.is_none()
        && !caller_alias_fork && shared_handoff.is_none() {
        continue;
      }
      if reference_fork {
        self.row_layout.fork_write_notes.extend(write_notes.unwrap().into_iter().flatten());
      }
      if let Some(bypass) = call_handoff_bypass {
        sites.retain(|(_, hold), end| !hold && end.occurrence == bypass);
        for (id, end) in call_handoff_returns {
          self.row_layout.record_arm_point(id, end.fact);
          split_boundaries.insert(id, vec![end]);
        }
      }
      let shared_handoff = shared_handoff.is_some_and(|handoffs| {
        sites.retain(|_, end| matches!(end.end_places.as_slice(), [place] if belongs(place)));
        for (id, end) in handoffs {
          self.row_layout.record_arm_point(id, end.fact);
          split_boundaries.insert(id, vec![end]);
        }
        true
      });
      if let Some(sibling_calls) = sibling_calls {
        for (id, dests) in sibling_calls {
          let (_, slot, _) = slots.iter().find(|(_, slot, _)| slot.get_id() == id).unwrap();
          removed.insert(id);
          for (i, (site, edge)) in dests.into_iter().enumerate() {
            let mut event = slot.clone();
            identify_end(&mut event, i != 0, vec![loan], self.unique_id, &mut self.end_loans);
            self.row_layout.record_arm_point(event.get_id(), edge);
            if let Some(info) = facts.loans.iter().find(|l| l.loan == loan) {
              if let Some((lender, kind)) = self.fork_lender(info).zip(super::cases::borrow_kind(info.kind)) {
                let holder = styled_name_html(&endpoints(slot).0.name());
                let exact = matches!(edge.end_places.as_slice(), [p] if edge.exact_end_places.contains(p));
                self.row_layout.fork_arrow_titles.insert(event.get_id(),
                  super::cases::call_title(&holder, &lender, kind, exact, info));
              }
            }
            put.push((site, event, false));
          }
        }
        for (_, _, e) in fieldless_edges {
          let successor = e.occurrence.successor.unwrap().block;
          empty_payloads.insert((loan, crate::facts::SwitchEdge { switch: e.location, successor }));
        }
        fieldless_lenders.extend(vacant_lenders.into_iter().map(|key| (key, *holder.hash())));
      }
      let original = template.get_id();
      removed.insert(original);
      if let Some((edge, _, returned)) = copied_field_stop {
        self.row_layout.record_arm_point(returned, edge);
      }
      let mut dests: Vec<_> = sites.into_iter().collect();
      if field_fork {
        split_fields.insert(original);
        self.row_layout.lender_only_field_releases.remove(&original);
        dests.extend(exit_sites.into_iter().filter_map(|(site, edge)| Some((site, edge?))));
      }
      // Retain the original reservation when this arrow still occupies its row.
      dests.sort_by_key(|((s, _), _)| s.row != *line);
      let mut first = true;
      for ((s, only_holder), edge) in dests {
        if let Some((_, existing)) = condition_alternative.filter(|(occurrence, _)| *occurrence == edge.occurrence) {
          self.row_layout.record_arm_point(existing, edge);
          continue;
        }
        if slots.iter().any(|(_, e, p)| {
          !p.is_empty()
            && p == &s.path
            && endpoints(e) == endpoints(template)
            && represented.get(&e.get_id()).is_some_and(|other| other.occurrence == edge.occurrence)
        }) {
          continue;
        }
        let moved_holder = moved_holders.get(&edge.occurrence).map(|&(_, dest)| dest);
        if moved_holder.is_some_and(|holder| slots.iter().any(|(row, event, path)| {
          endpoints(event).0.extract_rap() == Some(holder) && endpoints(event).1 == to
            && s.matches(self.preprocessed_events, path, *row, event.get_id())
            && self.drawn_references.ends.get(&event.get_id()).is_some_and(|ends| ends.iter().any(|end|
              end.release && end.key() == (loan, edge.occurrence)))
        })) {
          continue;
        }
        if !placed.insert((template.end_slot(), s.clone(), only_holder, loan)) {
          continue;
        }
        // A copied aggregate payload is a handoff. Its lender dot teaches
        // that the binding still carries the same loan after the copy.
        let copy = only_holder
          && !holder.is_ref()
          && self.bwf.body[edge.location.block].statements.get(edge.location.statement_index).is_some_and(|st| {
            matches!(&st.kind, StatementKind::Assign(pair) if matches!(pair.1, Rvalue::Use(Operand::Copy(src))
              if holder.owner_local() == Some(src.local) && edge.continuing_places.iter().any(|p|
                p.projection.is_empty() && pair.0.as_local() == Some(Local::from_usize(p.local)))))
          });
        let field_stop = copied_field_stop.filter(|&(copy, _, _)| copy.occurrence == edge.occurrence);
        let mut e = if only_holder && !copy || field_stop.is_some() {
          ExternalEvent::RefDie {
            slot: template.end_slot().unwrap(),
            from: ResourceTy::Value(holder.clone()),
            to: to.clone(),
            id: original,
            num_curr_borrowers: 1,
          }
        } else {
          template.clone()
        };
        if let Some(holder) = bypass_holders.get(&edge.occurrence).copied().or(moved_holder) {
          if let ExternalEvent::MutableDie { from, .. } = &mut e {
            *from = ResourceTy::Value(holder.clone());
          }
        }
        if copy {
          if let ExternalEvent::StaticDie { still_borrowed_by, .. }
          | ExternalEvent::MutableDie { still_borrowed_by, .. } = &mut e
          {
            *still_borrowed_by = edge
              .continuing_places
              .iter()
              .filter_map(|p| self.raps.place(Local::from_usize(p.local), &p.name).map(|r| r.rap.name().clone()))
              .collect();
          }
        }
        identify_end(&mut e, !first, vec![loan], self.unique_id, &mut self.end_loans);
        if caller_fork && (caller_sibling_calls || caller_arm_boundaries) {
          self.row_layout.retained_caller_slots.insert(e.get_id());
        }
        if caller_fork && caller_arm_boundaries && coincident_reborrow
          && matches!(edge.end_places.as_slice(), [place] if belongs(place)) {
          self.row_layout.caller_reborrow_returns.insert(e.get_id());
        }
        if !only_holder {
          if let Some(title) = self.conditional_entry_release(facts, loan, edge) {
            self.row_layout.joined_end_titles.insert(e.get_id(), (title, None));
          }
        }
        // Separate generations of a rebound slot may give back to
        // different places. The MIR borrow supplies this edge's place.
        let rebound = holder.is_mutref() && !only_holder && holder.ref_local().is_some_and(|local| {
          self.reference_effects.stores.values().any(|store| {
            store.destination.as_local() == Some(local) && store.incoming.is_some_and(|old| {
              !old.is_empty() && !store.installed.is_empty()
                && old.contains(&loan) != store.installed.contains(&loan)
            })
          })
        });
        if rebound && (reference_fork || parent_reborrow_fork || issued_generation_arm) {
          if let Some((_, borrow)) = self.bwf.borrow_set.location_map().get_index(loan) {
            let place = crate::facts::resolve_temp_deref(self.tcx, body, borrow.borrowed_place());
            if place.projection.as_slice() == [ProjectionElem::Deref] && to.extract_rap().is_some_and(|rap|
              rap.ref_local() == Some(place.local)) {
              self.row_layout.holder_handoff_titles.insert(e.get_id(),
                crate::svg_generator::hover_messages::event_dot_borrow_of_ends(holder.name(), &to.name(), true));
            }
          }
        }
        if caller_condition_bypass == Some(edge.occurrence) {
          let name = styled_name_html(holder.name());
          let kind = if holder.is_mutref() { "mutable" } else { "shared" };
          self.row_layout.holder_handoff_titles.insert(e.get_id(), format!(
            "{name}'s {kind} borrow has ended by the start of this branch. The condition either skips the last call that uses this reference or that call has already returned."));
        }
        if let Some((_, dest, _)) = field_stop {
          let field = styled_name_html(holder.name());
          let dest = styled_name_html(&dest.name);
          self.row_layout.holder_handoff_titles.insert(e.get_id(), format!(
            "{field} has no further use of this reference on this path. {dest} receives a copy of the reference, and the shared borrow ends on this statement."));
          self.row_layout.fork_copy_stops.insert(e.get_id(), true);
        }
        if reference_fork || shared_handoff {
          if let (ExternalEvent::StaticDie { still_borrowed_by, .. }, Some(remaining)) = (&mut e, shared_after(edge)) {
            *still_borrowed_by = remaining.iter().map(|place| place.name.clone()).collect();
            self.row_layout.checked_shared_ends.insert(e.get_id());
          }
        }
        if shared_handoff && only_holder {
          if let Some(info) = facts.loans.iter().find(|info| info.loan == loan) {
            self.row_layout.holder_handoff_titles.insert(e.get_id(), self.hold_end_title(holder.name(), info));
          }
          split_boundaries.insert(e.get_id(), vec![Boundary { loan, fact: edge, release: false, row: s.row }]);
        }
        // A direct MIR assignment transfers the same reference into its
        // destination. The holder-end dot describes that transfer.
        if only_holder && holder.is_mutref() {
          let moved_to = self.bwf.body[edge.location.block].statements.get(edge.location.statement_index).and_then(|st| {
            let StatementKind::Assign(pair) = &st.kind else { return None };
            let Rvalue::Use(Operand::Move(src)) = pair.1 else { return None };
            let dest = pair.0.as_local()?;
            if src.as_local() != holder.ref_local() { return None; }
            edge.continuing_places.iter().find(|p| p.projection.is_empty() && p.local == dest.index())
          });
          if let Some(dest) = moved_to {
            self.row_layout.holder_handoff_titles.insert(e.get_id(), format!("The mutable reference moves into {} and the loan continues there", styled_name_html(&dest.name)));
          }
        }
        if all_read || qualified.values().any(|cases| cases.calls.contains(&edge.location)) {
          if let Some(info) = facts.loans.iter().find(|info| info.loan == loan) {
            if let Some(kind) = super::cases::borrow_kind(info.kind) {
              let h = styled_name_html(holder.name());
              let title = self.fork_lender(info).map_or_else(
                || format!("{h}'s {kind} borrow ends"),
                |l| super::cases::call_title(&h, &l, kind, edge.exact_end_places.iter().any(&belongs), info),
              );
              self.row_layout.fork_arrow_titles.insert(e.get_id(), title);
            }
          }
        }
        if copy {
          let borrow = facts.loans.iter().find(|l| l.loan == loan)
            .and_then(|l| self.fork_lender(l).zip(super::cases::borrow_kind(l.kind)))
            .map_or_else(|| "borrow".to_owned(), |(lender, kind)| format!("{kind} borrow of {lender}"));
          let names = edge.continuing_places.iter().map(|p| styled_name_html(&p.name)).collect::<Vec<_>>().join(", ");
          let h = styled_name_html(holder.name());
          self
            .row_layout
            .fork_arrow_titles
            .insert(e.get_id(), format!("After the reference is copied out of {h}, the {borrow} continues in {names}"));
        }
        let alternative_ends = entry_alternatives.remove(&s);
        let alternatives = alternative_ends.as_deref().unwrap_or_default();
        let represented_boundaries = || {
          self.reference_effects.ends(loan).filter(|end| end.release && end.fact.drop_route == DropRoute::Normal
            && (end.fact.occurrence == edge.occurrence
              || alternatives.iter().any(|alternative| alternative.occurrence == end.fact.occurrence)))
            .collect::<Vec<_>>()
        };
        if let Some(cases) = s.path.last().and_then(|key| qualified.get(key)) {
          if let ExternalEvent::StaticDie { from, .. } | ExternalEvent::MutableDie { from, .. } = &mut e {
            calls.extend(&cases.calls);
            let mut text = cases.text.clone();
            if !alternatives.is_empty() {
              if let Some((info, lender)) = facts.loans.iter().find(|info| info.loan == loan)
                .and_then(|info| Some((info, self.fork_lender(info)?)))
              {
                let movement = crate::svg_generator::hover_messages::borrow_end_movement(info.borrowed_noun());
                text.push_str(&format!(". This borrow no longer restricts access to {lender}. {movement}"));
              }
            }
            // All histories leave this holder without its loan. Keep its
            // end dot and state even though the end may precede this leg.
            if cases.common_holder.is_some() && cases.common_holder == holder.ref_local() {
              let mut end = ExternalEvent::RefDie { slot: template.end_slot().unwrap(),
                from: from.clone(), to: ResourceTy::Anonymous, id: original, num_curr_borrowers: 0 };
              identify_end(&mut end, true, vec![loan], self.unique_id, &mut self.end_loans);
              self.row_layout.fork_end_cases.insert(end.get_id(), text.clone());
              if alternatives.is_empty() {
                self.row_layout.record_arm_point(end.get_id(), edge);
              } else {
                split_boundaries.insert(end.get_id(), represented_boundaries());
              }
              put.push((s.clone(), end, false));
            }
            *from = ResourceTy::Anonymous;
            if cases.ends_on_entry {
              self.row_layout.qualified_entry_ends.insert(e.get_id());
            } else {
              self.row_layout.fork_end_approach.insert(e.get_id(), cases.approach.clone());
            }
            self.row_layout.fork_end_cases.insert(e.get_id(), text);
          }
        }
        if alternatives.is_empty() {
          self.row_layout.record_arm_point(e.get_id(), edge);
        } else {
          split_boundaries.insert(e.get_id(), represented_boundaries());
        }
        if sibling_stops {
          if let Some(boundary) = self.reference_effects.ends(loan).find(|end| end.release != only_holder
            && end.fact.occurrence == edge.occurrence && end.fact.end_places.iter().any(&belongs)) {
            split_boundaries.insert(e.get_id(), vec![boundary]);
            if only_holder {
              if let Some(info) = facts.loans.iter().find(|info| info.loan == loan) {
                let title = self.hold_end_title(holder.name(), info);
                if recorded_stops.is_some_and(|ends| ends.iter().any(|end| end.release)) {
                  self.row_layout.holder_handoff_titles.insert(e.get_id(), title);
                } else {
                  self.row_layout.aggregate_titles.insert(e.get_id(), title);
                }
              }
            }
          }
        }
        if alternatives.is_empty() && (jump_fork || receiver_fork || moved_receiver_fork || caller_fork || caller_stops
          || joined_holder_fork || entry_and_call || reference_fork || joined_call_fork || issued_generation_arm
          || owner_fork_boundaries || shared_stop || condition_alternative.is_some()
          || field_copy_fork || retained_field_fork || parent_reborrow_fork || call_handoff_bypass.is_some() || caller_alias_fork
          || shared_handoff && !only_holder) {
          if let Some(mut boundary) = self.reference_effects.ends(loan).find(|end|
            end.release && end.fact.occurrence == edge.occurrence && end.fact.drop_route == edge.drop_route) {
            boundary.release &= field_stop.is_none();
            split_boundaries.insert(e.get_id(), vec![boundary]);
            if reference_fork && call_result_restriction && holder.is_member() {
              if let Some(title) = self.edge_release_title(facts, &e, &[boundary]) {
                self.row_layout.joined_end_titles.insert(e.get_id(), title);
              }
            }
          }
        }
        if field_fork {
          if let Some(boundary) = field_releases.and_then(|ends| ends.iter().find(|end|
            end.fact.occurrence == edge.occurrence && end.fact.drop_route == edge.drop_route)) {
            split_boundaries.insert(e.get_id(), vec![*boundary]);
            // On a sibling path the original reference can still be
            // in the field. Give its holder a dot only on those edges.
            if facts.direct_releases.contains_key(&boundary.key()) {
              if let ExternalEvent::StaticDie { from, .. } | ExternalEvent::MutableDie { from, .. } = &mut e {
                *from = ResourceTy::Value(holder.clone());
              }
            } else {
              self.row_layout.lender_only_field_releases.insert(e.get_id());
            }
            if let Some(title) = self.edge_release_title(facts, &e, &[*boundary]) {
              self.row_layout.joined_end_titles.insert(e.get_id(), title);
            }
          }
        }
        // The write can already occupy stacked rows of its own. The end
        // follows those effects, so it cannot keep the template's earlier
        // arrow reservation on that source line.
        let after_write = (write_fork || caller_write) && holder.ref_local().is_some_and(|local|
          write_through(&self.bwf.body, edge.location, local));
        if let (true, Some(&(branch, arm)), Some(lender)) =
          (after_write, s.path.last(), to.extract_rap().and_then(|r| r.owner_local()))
        {
          if let Some((_, ExternalEvent::Branch { branches, join_id, .. })) =
            branch_at(self.preprocessed_events, branch, &mut Vec::new())
          {
            let state = branches[arm].source.and_then(|arm| {
              let bounds = facts.arm_boundaries.get(&arm.branch)?.get(&arm.index)?;
              (!bounds.join_references_only).then_some(bounds.join.as_ref()).flatten()
            })
              .or_else(|| facts.joins.get(&(*join_id)?).filter(|j| !j.checked_only).map(|j| &j.state));
            if let Some(state) = state {
              for column in facts.columns.iter().filter(|c| c.local == lender) {
                let name = &column.name;
                if state.state.get(name) == Some(&"own") && state.locals.get(name) == Some(&Some(lender))
                  && !state.parts.contains_key(name)
                {
                  if let Some(data) = self.raps.place(lender, name).filter(|d| !d.rap.is_ref()) {
                    self.row_layout.fork_write_owners.insert((branch, arm, *data.rap.hash()));
                  }
                }
              }
            }
          }
        }
        let in_arm = !s.path.is_empty();
        if !in_arm && jump_fork {
          fallthrough_releases.insert(e.get_id());
        }
        let reserve = !after_write && first && s.row == *line && (in_arm || jump_fork) && e.is_var_arrow_ev();
        let stack = if !in_arm && jump_fork { !reserve } else {
          reserve && self.event_line_map.get(line).is_some_and(|es| es.len() > 1)
        };
        if reserve {
          reserved.insert(original);
        }
        first = false;
        put.push((s, e, stack));
      }
    }
    // An entry release and the last call of another shared loan can
    // land on the same drawn row. Give their arrows separate rows when
    // MIR proves their order, so the lender's two states have their own
    // dots. Releases on alternative paths do not form a stack.
    let mut shared_stacks = BTreeMap::<_, Vec<_>>::new();
    for (site, event, _) in &put {
      let id = event.get_id();
      if !event.is_var_arrow_ev() || !self.row_layout.checked_shared_ends.contains(&id) {
        continue;
      }
      let Some(&[end]) = split_boundaries.get(&id).map(Vec::as_slice) else { continue };
      let Some(lender) = endpoints(event).1.extract_rap() else { continue };
      shared_stacks.entry((&site.path, site.row, *lender.hash())).or_default().push((id, end.fact));
    }
    let mut ordered_shared = BTreeSet::new();
    for mut ends in shared_stacks.into_values() {
      ends.sort_by_key(|(_, edge)| edge.order);
      if ends.len() < 2
        || !ends.windows(2).all(|pair| crate::facts::repoints::precedes(&self.bwf.body, pair[0].1, pair[1].1)) {
        continue;
      }
      self.row_layout.stack_arm_ends(ends[0].0, &ends);
      ordered_shared.extend(ends.into_iter().map(|(id, _)| id));
    }
    self.name_fork_call_ends(&calls);
    self.row_layout.fieldless_lenders.extend(fieldless_lenders);
    self.drawn_references.ends.retain(|id, _| !split_fields.contains(id));
    self.drawn_references.ends.extend(split_boundaries);
    remove_except_reserved(self.preprocessed_events, self.event_line_map, &removed, &reserved);
    for (s, e, stack) in put {
      let stack = stack || ordered_shared.contains(&e.get_id());
      insert(self.preprocessed_events, self.event_line_map, &s.path, s.before, (s.row, e), stack);
    }
    (empty_payloads, fallthrough_releases)
  }

  fn conditional_entry_release(&self, facts: &crate::facts::BodyFacts, loan: usize, end: &Ev) -> Option<String> {
    let body = &self.bwf.body;
    let source = facts.entered(end.location, end.occurrence.successor)?;
    let info = facts.loans.iter().find(|info| info.loan == loan)?;
    let issue = info.issue.filter(|&issue| dominates(body, issue, end.location))?;
    let mut skipped = false;
    let covered = facts.switches.iter().filter(|entry| entry.branch == Some(source.branch)
      && entry.arm == Some(source.index) && super::cases::feasible(body, entry.edge)).all(|entry| {
      let switch = entry.edge.switch;
      if end.location == switch && end.occurrence.successor == Some(entry.edge.successor.start_location())
        || crate::facts::repoints::occurrence_precedes(body, end.occurrence, switch) {
        return true;
      }
      let bypass = !normal_reaches(body, issue, switch);
      skipped |= bypass;
      bypass
    });
    if !covered || !skipped { return None; }
    let adverb = match info.kind {
      "shared" => "immutably",
      "mut" => "mutably",
      _ => return None,
    };
    let lender = self.fork_lender(info)?;
    Some(format!("If {lender} was {adverb} borrowed during the condition, that borrow has ended by the start of this branch. It no longer restricts access to {lender}"))
  }
}
