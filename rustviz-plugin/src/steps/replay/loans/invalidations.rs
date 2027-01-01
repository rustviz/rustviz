//! A new use can extend a borrow beyond its present last use.
//! Start from rustc's invalidations, including those of loans not
//! live in the original program. Use the history only to name the
//! first applicable point. An unexplained point stops the check.
use super::{bad, Check, PoloniusInput, Walk};
use crate::steps::history::{Action, Cause, History, Id, Loan, Loss, Mode};
use rustc_borrowck::consumers::TwoPhaseActivation;
use rustc_middle::mir::{self, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

impl Walk<'_, '_> {
    pub(super) fn first_conflicts(
        &self,
        h: &History,
        input: &PoloniusInput,
    ) -> Check<BTreeMap<Id, Loss>> {
        // A call can require several inputs. Keep the original index
        // of each issue, even through saved copies and conversions.
        let mut watched = BTreeMap::new();
        for reference in h.shared.references.values() {
            for &issue in reference.origin.issues(&h.shared.results) {
                let index = self
                    .evidence
                    .issues
                    .get(&issue)
                    .ok_or(bad(issue, "unknown supplier"))?
                    .index;
                watched
                    .entry(index)
                    .or_insert_with(|| (issue, BTreeSet::new()));
            }
        }
        let mut first = BTreeMap::new();
        if watched.is_empty() {
            return Ok(first);
        }
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let steps: BTreeMap<_, _> = self
            .path
            .iter()
            .enumerate()
            .map(|(i, &loc)| (table.start_index(loc), i))
            .collect();
        if steps.len() != self.path.len() {
            return Err(bad(0, "repeated location"));
        }
        for &(point, loan) in &input.loan_invalidated_at {
            if let (Some(&step), Some((_, conflicts))) =
                (steps.get(&point), watched.get_mut(&loan.as_usize()))
            {
                conflicts.insert(step);
            }
        }
        let set = self.facts.borrow_set.location_map();
        for (index, (issue, points)) in watched {
            let loan = &h.shared.loans[&issue];
            let owner = self
                .outline
                .vars
                .get(loan.owner)
                .ok_or(bad(issue, "unnamed supplier of a saved reference"))?
                .local;
            let (reserve, data) = set.get_index(index).ok_or(bad(issue, "missing supplier"))?;
            if data.kind() != mir::BorrowKind::Shared
                || data.borrowed_place().as_local() != Some(owner)
                || self.path[self.points[issue] - 1] != *reserve
            {
                return Err(bad(issue, "expected a shared borrow of a whole local"));
            }
            // A reservation conflicts in the legacy table, but the
            // default checker permits it against a shared loan. Its
            // activation must itself occur in the table on this walk.
            // Keep the first point, including any intervening one.
            let mut after = points.range(self.points[issue]..);
            let at = loop {
                let &step = after
                    .next()
                    .ok_or(bad(issue, "no invalidation through return"))?;
                let Some(later) = set.get(&self.path[step]) else {
                    break step;
                };
                let TwoPhaseActivation::ActivatedAt(call) = later.activation_location() else {
                    break step;
                };
                let activation = *steps
                    .get(&table.start_index(call))
                    .ok_or(bad(step, "activation off path"))?;
                if later.borrowed_place().as_local() != Some(owner)
                    || later
                        .assigned_place()
                        .as_local()
                        .is_none_or(|l| self.outline.named(l).is_some())
                    || activation <= step
                    || !points.contains(&activation)
                {
                    return Err(bad(step, "unpaired reservation conflict"));
                }
            };
            let cause = self.describe_conflict(h, loan, at)?;
            if first.insert(issue, cause).is_some() {
                return Err(bad(issue, "two indices for one issue"));
            }
        }
        Ok(first)
    }

    fn describe_conflict(&self, h: &History, loan: &Loan, step: usize) -> Check<Loss> {
        let loc = self.path[step];
        let block = &self.facts.body[loc.block];
        let owner = loan.owner;
        let var = &self.outline.vars[owner];
        if self.dead.get(&var.local).is_some_and(|&end| step >= end) {
            return Err(bad(step, "invalidation after storage end"));
        }
        let mut drop = None;
        if let Some(s) = block.statements.get(loc.statement_index) {
            if let StatementKind::StorageDead(local) = s.kind {
                if local != var.local
                    || var.kind.needs_drop()
                    || self.dead.get(&local) != Some(&(step + 1))
                {
                    return Err(bad(step, "wrong end of borrowed local"));
                }
                return Ok(Loss::Close(owner));
            }
        } else {
            match block.terminator().kind {
                TerminatorKind::Return if !var.kind.needs_drop() && step + 1 == self.path.len() => {
                    return Ok(Loss::Close(owner))
                }
                TerminatorKind::Drop { place, replace, .. }
                    if place.as_local() == Some(var.local) =>
                {
                    drop = Some(replace)
                }
                _ => {}
            }
        }
        // All these events must be at exactly the compiler point
        // chosen above. A self-move and store at one point take
        // effect in operand order, with the move first.
        for j in self.events(step) {
            match h.events[j].action {
                Action::Read {
                    source,
                    mode: Mode::Move,
                    receipt,
                } if source.slot == owner && receipt == loan.receipt => return Ok(Loss::Move(j)),
                Action::Borrow { source, .. } if source.slot == owner => {
                    let later = self
                        .facts
                        .borrow_set
                        .location_map()
                        .get(&loc)
                        .ok_or(bad(step, "missing later issue"))?;
                    if matches!(
                        later.kind(),
                        mir::BorrowKind::Mut {
                            kind: mir::MutBorrowKind::Default
                        }
                    ) && later.borrowed_place().as_local() == Some(var.local)
                    {
                        return Ok(Loss::Borrow(j));
                    }
                }
                Action::Call { .. } => {
                    let set = &self.facts.borrow_set;
                    if set.activation_map().get(&loc).is_some_and(|active| {
                        active
                            .iter()
                            .any(|&i| set[i].borrowed_place().as_local() == Some(var.local))
                    }) {
                        return Ok(Loss::Activation(j));
                    }
                }
                Action::Drop { value, ref cause } if value == loan.receipt => match *cause {
                    Cause::Replace(s) if s == owner && drop == Some(true) => {
                        return Ok(Loss::Replace(j))
                    }
                    Cause::Exit(s) if s == owner && drop == Some(false) => {
                        return Ok(Loss::Close(owner))
                    }
                    _ => return Err(bad(step, "wrong first drop")),
                },
                Action::Write { target, .. } if target.slot == owner && !var.kind.needs_drop() => {
                    return Ok(Loss::Replace(j))
                }
                _ => {}
            }
        }
        Err(bad(step, "unexplained compiler invalidation"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{prove, Error, Machine};
    use super::*;
    use crate::steps::{compiler_test::with_compiler, file::File, history::Origin, lowered};

    #[test]
    fn a_result_keeps_the_conflicts_of_each_original_borrow() {
        with_compiler("45/kept_slice", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let owner = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "reserve")
                .unwrap();
            let chain = lowered::read(tcx, &file, owner).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, owner, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let proof = prove(&m, raw, &mut h).unwrap();
            let saved = |name| {
                h.shared
                    .references
                    .values()
                    .find(|r| m.outline.vars[r.slot].name == name)
                    .unwrap()
            };
            let r = saved("r");
            assert!(matches!(r.origin, Origin::Result(_)));
            let &[(x, Loss::Activation(last)), (y, Loss::Activation(first))] =
                r.conflicts.as_slice()
            else {
                panic!()
            };
            assert!(first < last);
            assert_eq!(r.lost, Some(Loss::Activation(first)));
            assert_eq!(h.shared.results.len(), 2);
            assert_eq!(r.origin.issues(&h.shared.results), &[x, y]);
            assert_eq!(r.conflicts, saved("copy").conflicts);
            assert_eq!(r.origin, saved("part").origin);
            assert!(saved("part").conflicts.is_empty());
            assert!(saved("fresh").conflicts.is_empty());
            let table = m.facts.location_table.as_ref().unwrap();
            let check = |input: &PoloniusInput| {
                let mut next = Machine::from_compiler(tcx, &file, owner, &chain).unwrap();
                let mut out = next.trace().unwrap();
                prove(&next, input, &mut out)?;
                Ok(out.shared)
            };
            let mut other_order = raw.clone();
            other_order.loan_invalidated_at.reverse();
            assert_eq!(check(&other_order).unwrap(), h.shared);
            // Keep everything except the activation for one input.
            // Even if a different input is already the first obstacle,
            // the other one still needs its own evidence.
            for (issue, call) in [(y, first), (x, last)] {
                let end = table.start_index(m.path[m.points[call] - 1]);
                let index = proof.issues[&issue].index;
                let mut changed = raw.clone();
                changed
                    .loan_invalidated_at
                    .retain(|&(at, k)| at != end || k.as_usize() != index);
                assert!(changed.loan_invalidated_at.len() < raw.loan_invalidated_at.len());
                assert!(matches!(
                    check(&changed),
                    Err(Error::Loan {
                        reason: "unpaired reservation conflict",
                        ..
                    })
                ));
            }
        })
    }

    #[test]
    fn a_shared_reference_lasts_past_the_reservation_but_not_the_activation() {
        with_compiler("16/reservations", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "prepare")
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let evidence = prove(&m, raw, &mut h).unwrap();
            let slot = |name| m.outline.vars.iter().position(|v| v.name == name).unwrap();
            let reference = |name| {
                h.shared
                    .references
                    .values()
                    .find(|r| r.slot == slot(name))
                    .unwrap()
            };
            let old = reference("old");
            let Origin::Issue(k) = old.origin else {
                panic!()
            };
            let Some(Loss::Activation(call)) = old.lost else {
                panic!()
            };
            let copy = reference("copy");
            assert_eq!(copy.origin, old.origin);
            assert_eq!(copy.lost, None); // closes inside the argument
            let activated = m.path[m.points[call] - 1];
            let (&reserved, _) = m
                .facts
                .borrow_set
                .location_map()
                .iter()
                .find(|(_, loan)| {
                    loan.activation_location() == TwoPhaseActivation::ActivatedAt(activated)
                })
                .unwrap();
            let earlier = h
                .events
                .iter()
                .position(|e| matches!(e.action,Action::Inspect{slot,..}if slot==old.slot))
                .unwrap();
            let table = m.facts.location_table.as_ref().unwrap();
            let prior = table.start_index(m.path[m.points[earlier] - 1]);
            let start = table.start_index(reserved);
            let end = table.start_index(activated);
            let index = evidence.issues[&k].index;
            let &(_, loan, _) = raw
                .loan_issued_at
                .iter()
                .find(|(_, l, _)| l.as_usize() == index)
                .unwrap();
            assert!(raw.loan_invalidated_at.contains(&(start, loan)));
            assert!(raw.loan_invalidated_at.contains(&(end, loan)));
            assert!(!raw.loan_invalidated_at.contains(&(prior, loan)));

            let check = |facts: &PoloniusInput| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                prove(&m, facts, &mut h)
            };
            let mut missing = raw.clone();
            missing.loan_invalidated_at.retain(|&x| x != (end, loan));
            assert!(matches!(
                check(&missing),
                Err(Error::Loan {
                    reason: "unpaired reservation conflict",
                    ..
                })
            ));
            let mut added = raw.clone();
            added.loan_invalidated_at.push((prior, loan));
            assert!(matches!(
                check(&added),
                Err(Error::Loan {
                    reason: "unexplained compiler invalidation",
                    ..
                })
            ));
        });
    }

    #[test]
    fn a_mutable_borrow_in_the_history_cannot_supply_a_missing_fact() {
        with_compiler("16/permissions", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "replace")
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            input.loan_invalidated_at.reverse();
            let proof = prove(&m, &input, &mut h).unwrap();
            let (&id, old) = h
                .shared
                .references
                .iter()
                .find(|(_, r)| m.outline.vars[r.slot].name == "old")
                .unwrap();
            let Origin::Issue(k) = old.origin else {
                panic!()
            };
            let Some(Loss::Borrow(j)) = old.lost else {
                panic!()
            };
            let at = m
                .facts
                .location_table
                .as_ref()
                .unwrap()
                .start_index(m.path[m.points[j] - 1]);
            let loan = proof.issues[&k].index;
            input
                .loan_invalidated_at
                .retain(|(p, l)| *p != at || l.as_usize() != loan);
            // The history of the instructions stays the same. Only the
            // compiler's table has changed. The comparison must now fail.
            let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut changed = next.trace().unwrap();
            prove(&next, &input, &mut changed).unwrap();
            assert_eq!(h.events, changed.events);
            assert_eq!(changed.shared.references[&id].lost, None);
            assert_ne!(h.shared.references, changed.shared.references);
        });
    }
}
