//! A new use can extend a borrow beyond its present last use.
//! Start from rustc's invalidations, including those of loans not
//! live in the original program. Use the history only to name the
//! first applicable point. An unexplained point stops the check.
use super::{bad, Check, Kind, PoloniusInput, Walk};
use crate::steps::history::{Action, Cause, History, Id, Input, Loan, Loss, Mode};
use rustc_borrowck::consumers::TwoPhaseActivation;
use rustc_middle::mir::{self, StatementKind, TerminatorKind};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) struct Conflict {
    // Path length through the instruction, then the first conflicting
    // event in operand order. An update is explained at its later store.
    pub(super) at: (usize, Id),
    pub(super) cause: Loss,
}

impl<'tcx> Walk<'_, 'tcx> {
    pub(super) fn first_conflicts(
        &self,
        h: &History,
        input: &PoloniusInput,
    ) -> Check<BTreeMap<Id, Conflict>> {
        // Watch the whole trail of each named receipt, including
        // ancestors, private adjustments and borrowed parameters.
        // Several receipts can share one index.
        let mut watched = BTreeMap::<usize, BTreeMap<usize, usize>>::new();
        for (_, c) in self.carriers.all().filter(|(_, c)| c.receipt.is_some()) {
            for &index in &c.trail {
                watched.entry(index).or_default();
            }
        }
        // A whole can retain a requirement even after the original
        // reference operand went out of scope.
        for (&l, indices) in &self.interior {
            if self.outline.named(l).is_some() {
                for &index in indices {
                    if self.issued.contains_key(&index) {
                        watched.entry(index).or_default();
                    }
                }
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
            if let (Some(&step), Some(conflicts)) =
                (steps.get(&point), watched.get_mut(&loan.as_usize()))
            {
                // The input on this pin has one entry per access.
                // An unchecked update can read and write at one point.
                *conflicts.entry(step).or_default() += 1;
            }
        }
        let set = self.facts.borrow_set.location_map();
        for (index, points) in watched {
            let (reserve, data) = set.get_index(index).ok_or(bad(0, "missing supplier"))?;
            let place = data.borrowed_place();
            let start = *steps
                .get(&table.start_index(*reserve))
                .ok_or(bad(0, "issue off path"))?;
            // Polonius lists conflicts independently of the
            // definition through which the address was taken.
            // A later definition kills this restriction. Uses of
            // the pointer after its replacement are unrelated.
            // A result extending a two-phase argument can first
            // conflict as an exclusive loan *after* activation.
            // The saved argument is checked through the call by
            // activations(), including the actual activating place.
            let active = match data.activation_location() {
                TwoPhaseActivation::ActivatedAt(loc) => {
                    let here = *steps
                        .get(&table.start_index(loc))
                        .ok_or(bad(start, "missing activation"))?;
                    if here <= start {
                        return Err(bad(start, "early activation"));
                    }
                    here
                }
                _ => start,
            };
            let mut after = points
                .range(active + 1..)
                .take_while(|&(&step, _)| self.alive(index, step));
            let Some(&issue) = self.issued.get(&index) else {
                // A private base used in a coercion is never accessed
                // again. Its shallow storage end cannot reach *temp.
                if self.outline.named(place.local).is_some()
                    || !matches!(place.projection.as_ref(), [mir::ProjectionElem::Deref])
                    || after.next().is_some()
                {
                    return Err(bad(start, "conflict on private base"));
                }
                continue;
            };
            let loan = &h.shared.loans[&issue];
            let base = &self.outline.vars[loan.owner];
            if self
                .evidence
                .issues
                .get(&issue)
                .is_none_or(|w| w.index != index)
                || self.points[issue] != start + 1
                || place.local != base.local
                || !matches!(place.projection.as_ref(), [] | [mir::ProjectionElem::Deref])
                || place.projection.is_empty() == base.kind.is_reference()
            {
                return Err(bad(issue, "wrong conflict supplier"));
            }
            let exclusive = match data.kind() {
                mir::BorrowKind::Shared => false,
                mir::BorrowKind::Mut {
                    kind: mir::MutBorrowKind::Default,
                } => true,
                mir::BorrowKind::Mut {
                    kind: mir::MutBorrowKind::TwoPhaseBorrow,
                } if active > start => true,
                _ => return Err(bad(issue, "unactivated reservation in a named reference")),
            };
            // Active mutable loans conflict even at reservations.
            // The default checker permits only shared loans past
            // them, and the table must also see the later activation.
            let at = loop {
                let Some((&step, &count)) = after.next() else {
                    break None;
                };
                if exclusive {
                    break Some((step, count));
                }
                let Some(later) = set.get(&self.path[step]) else {
                    break Some((step, count));
                };
                let TwoPhaseActivation::ActivatedAt(call) = later.activation_location() else {
                    break Some((step, count));
                };
                let activation = *steps
                    .get(&table.start_index(call))
                    .ok_or(bad(step, "activation off path"))?;
                if count != 1
                    || later.borrowed_place() != place
                    || later
                        .assigned_place()
                        .as_local()
                        .is_none_or(|l| self.outline.named(l).is_some())
                    || activation <= step
                    || !points.contains_key(&activation)
                {
                    return Err(bad(step, "unpaired reservation conflict"));
                }
            };
            let Some((at, count)) = at else {
                // Return invalidates every loan of a whole local.
                // A loan through a pointer can have no later conflict.
                if place.projection.is_empty() {
                    return Err(bad(issue, "no invalidation through return"));
                }
                continue;
            };
            let conflict = self.describe_conflict(h, loan, place, exclusive, at, count)?;
            if let Loss::Read(id) = conflict.cause {
                if let Some(earlier) = self.observations.earlier(id) {
                    // A projection through a mutable slice also
                    // conflicts at the compiler's length observation.
                    let copy = self.points[id] - 1;
                    if self.path[at] != earlier || count != 1 || points.get(&copy) != Some(&1) {
                        return Err(bad(at, "missing access through the slice"));
                    }
                }
            }
            if first.insert(issue, conflict).is_some() {
                return Err(bad(issue, "two indices for one issue"));
            }
        }
        Ok(first)
    }

    fn describe_conflict(
        &self,
        h: &History,
        loan: &Loan,
        place: mir::Place<'tcx>,
        exclusive: bool,
        step: usize,
        count: usize,
    ) -> Check<Conflict> {
        let at = |event, cause| Conflict {
            at: (step + 1, event),
            cause,
        };
        let loc = self.path[step];
        let block = &self.facts.body[loc.block];
        let owner = loan.owner;
        let var = &self.outline.vars[owner];
        if self.dead.get(&var.local).is_some_and(|&end| step >= end) {
            return Err(bad(step, "invalidation after storage end"));
        }
        let direct = place.projection.is_empty();
        let mut drop = None;
        if let Some(s) = block.statements.get(loc.statement_index) {
            if let StatementKind::StorageDead(local) = s.kind {
                if count != 1
                    || !direct
                    || local != var.local
                    || var.kind.needs_drop()
                    || self.dead.get(&local) != Some(&(step + 1))
                {
                    return Err(bad(step, "wrong end of borrowed local"));
                }
                return Ok(at(self.events(step).start, Loss::Close(owner)));
            }
        } else {
            match block.terminator().kind {
                TerminatorKind::Return
                    if count == 1
                        && direct
                        && !var.kind.needs_drop()
                        && step + 1 == self.path.len() =>
                {
                    return Ok(at(self.events(step).start, Loss::Close(owner)))
                }
                TerminatorKind::Drop {
                    place: dropped,
                    replace,
                    ..
                } if dropped == place => drop = Some(replace),
                _ => {}
            }
        }
        // Account for every access at this point. If an operand
        // and destination both conflict, the second cannot stand
        // in for the first, even though the dates coincide.
        let mut first = None;
        let mut explained = 0;
        for j in self.events(step).chain(self.observations.event(loc)) {
            let cause = match h.events[j].action {
                Action::Read {
                    source,
                    ref mode,
                    receipt,
                } if source.slot == owner && receipt == loan.receipt => match mode {
                    Mode::Move => Loss::Move(j),
                    _ if !exclusive => continue,
                    Mode::Copy | Mode::Share | Mode::Discriminant => Loss::Read(j),
                    // Only a shared parameter can supply a field address.
                    Mode::Field(_) => continue,
                    Mode::Update => {
                        // The compiler point is the read. Its public
                        // explanation is on the dot of the store.
                        if !matches!(h.events.get(j+2).map(|e| &e.action),
                            Some(Action::Write{target,input:Input::Computed(c),..}) if *c==j+1 && *target==source)
                        {
                            return Err(bad(step, "unpaired update"));
                        }
                        Loss::Update(j + 2)
                    }
                },
                Action::Borrow {
                    source, receipt, ..
                } if source.slot == owner && receipt == loan.receipt => {
                    let later = self
                        .facts
                        .borrow_set
                        .location_map()
                        .get(&loc)
                        .ok_or(bad(step, "missing later issue"))?;
                    // A deep read of r itself can conflict with
                    // a mutable borrow of *r on the same base.
                    if later.borrowed_place().local != place.local {
                        return Err(bad(step, "wrong later base"));
                    }
                    use mir::{BorrowKind as B, MutBorrowKind as M};
                    match later.kind() {
                        B::Mut { kind: M::Default } => Loss::Borrow(j),
                        B::Mut {
                            kind: M::TwoPhaseBorrow,
                        } if exclusive => Loss::Reservation(j),
                        B::Shared if exclusive => Loss::SharedBorrow(j),
                        _ => continue,
                    }
                }
                Action::Call { .. } => {
                    let set = &self.facts.borrow_set;
                    if !set.activation_map().get(&loc).is_some_and(|active| {
                        active.iter().any(|&i| set[i].borrowed_place() == place)
                    }) {
                        continue;
                    }
                    Loss::Activation(j)
                }
                Action::Load {
                    source,
                    receipt,
                    implicit,
                    ..
                } if !direct && exclusive && source.slot == owner && receipt == loan.receipt => {
                    if !implicit {
                        Loss::Read(j)
                    } else {
                        if !matches!(h.events.get(j+2).map(|e| &e.action),
                        Some(Action::Store{target,receipt:r,input:Input::Computed(c),..})
                            if *c==j+1 && *target==source && *r==receipt)
                        {
                            return Err(bad(step, "unpaired indirect update"));
                        }
                        Loss::Update(j + 2)
                    }
                }
                Action::DropThrough { target, receipt }
                    if !direct && target.slot == owner && receipt == loan.receipt =>
                {
                    if drop != Some(true) {
                        return Err(bad(step, "wrong indirect replacement"));
                    }
                    Loss::Replace(j)
                }
                Action::Store {
                    target, receipt, ..
                } if !direct && target.slot == owner && receipt == loan.receipt => {
                    // A replacing drop, when required, must already
                    // have appeared at a strictly earlier point.
                    let Kind::Mutable(t) = &var.kind else {
                        return Err(bad(step, "store without mutable pointer"));
                    };
                    if Kind::Value(t.clone()).needs_drop() {
                        return Err(bad(step, "missing conflict at replacing drop"));
                    }
                    Loss::Replace(j)
                }
                Action::Drop { value, ref cause } if direct && value == loan.receipt => {
                    match *cause {
                        Cause::Replace(s) if s == owner && drop == Some(true) => Loss::Replace(j),
                        Cause::Exit(s) if s == owner && drop == Some(false) => Loss::Close(owner),
                        _ => return Err(bad(step, "wrong first drop")),
                    }
                }
                Action::Write { target, .. }
                    if direct && target.slot == owner && !var.kind.needs_drop() =>
                {
                    Loss::Replace(j)
                }
                _ => continue,
            };
            first.get_or_insert(at(j, cause));
            explained += 1;
        }
        if explained != count {
            return Err(bad(step, "unexplained compiler invalidation"));
        }
        first.ok_or(bad(step, "empty conflict point"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{prove, Error, Machine};
    use super::*;
    use crate::steps::history::Origin;
    use crate::steps::{compiler_test::with_compiler, lowered};

    #[test]
    fn a_variant_test_reads_the_owner_at_the_tag_assignment() {
        use crate::steps::replay::runtime::Runtime;
        with_compiler("117/which_variant", |tcx, file| {
            for name in ["unused", "changed", "again"] {
                let def = tcx
                    .hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap();
                let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let facts =
                    rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
                let b = &facts.body;
                let rt = Runtime::new(tcx, b).unwrap();
                let table = facts.location_table.as_ref().unwrap();
                assert_eq!(program.normal.iter().len(), 2);
                for path in program.normal.iter() {
                    let mut m =
                        Machine::for_path(tcx, &file, def, &program, &path.via, &rt).unwrap();
                    let mut h = m.trace().unwrap();
                    let read = h
                        .events
                        .iter()
                        .position(|e| {
                            matches!(
                                e.action,
                                Action::Read {
                                    mode: Mode::Discriminant,
                                    ..
                                }
                            )
                        })
                        .unwrap();
                    let loc = m.path[m.points[read] - 1];
                    let Some(StatementKind::Assign(pair)) = b[loc.block]
                        .statements
                        .get(loc.statement_index)
                        .map(|s| &s.kind)
                    else {
                        panic!("{name} read at {loc:?}")
                    };
                    let mir::Rvalue::Discriminant(base) = pair.1 else {
                        panic!("{name}")
                    };
                    let switch = b.terminator_loc(loc.block);
                    assert_eq!(m.path[m.points[read]], switch);
                    assert!(matches!(&b[loc.block].terminator().kind,
                            TerminatorKind::SwitchInt { discr: mir::Operand::Move(tag), .. }
                            if *tag == pair.0));
                    let raw = facts.input_facts.as_deref().unwrap();
                    let proof = prove(&m, raw, &mut h).unwrap();
                    let (&receipt, r) = h.shared.references.last_key_value().unwrap();
                    let Origin::Issue(k) = r.origin else { panic!() };
                    assert_eq!(r.lost, Some(Loss::Read(read)));
                    let index = proof.issues[&k].index;
                    assert_eq!(
                        facts
                            .borrow_set
                            .location_map()
                            .get_index(index)
                            .unwrap()
                            .1
                            .borrowed_place(),
                        base
                    );
                    // A true fact at the mention or the switch would
                    // be about a different instruction. A second
                    // copy of this fact would need another access.
                    let point = table.start_index(loc);
                    let fact = raw
                        .loan_invalidated_at
                        .iter()
                        .copied()
                        .find(|&(p, l)| p == point && l.as_usize() == index)
                        .unwrap();
                    for to in [m.path[m.points[read] - 2], loc, switch] {
                        let mut fake = raw.clone();
                        if to != loc {
                            fake.loan_invalidated_at.retain(|&x| x != fact);
                        }
                        fake.loan_invalidated_at
                            .push((table.start_index(to), fact.1));
                        let mut next =
                            Machine::for_path(tcx, &file, def, &program, &path.via, &rt).unwrap();
                        let mut other = next.trace().unwrap();
                        assert!(matches!(
                            prove(&next, &fake, &mut other),
                            Err(Error::Loan {
                                reason: "unexplained compiler invalidation",
                                ..
                            })
                        ));
                    }
                    let mut missing = raw.clone();
                    missing.loan_invalidated_at.retain(|&x| x != fact);
                    let mut next =
                        Machine::for_path(tcx, &file, def, &program, &path.via, &rt).unwrap();
                    let mut other = next.trace().unwrap();
                    prove(&next, &missing, &mut other).unwrap();
                    assert_ne!(other.shared.references[&receipt].lost, r.lost);
                    assert_eq!(other.shared.ends, h.shared.ends);
                }
            }
        });
    }

    #[test]
    fn a_result_keeps_the_conflicts_of_each_original_borrow() {
        with_compiler("45/kept_slice", |tcx, file| {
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
    fn an_exclusive_ancestor_needs_the_first_read() {
        with_compiler("17/obstacles", |tcx, file| {
            for (function, name) in [
                ("before", "q"),
                ("after", "pen"),
                ("waiting", "pen"),
                ("place", "q"),
                ("change", "r"),
            ] {
                let def = tcx
                    .hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == function)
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
                    .find(|(_, r)| m.outline.vars[r.slot].name == name)
                    .unwrap();
                let Origin::Issue(k) = old.origin else {
                    panic!()
                };
                assert_eq!(old.ancestor.is_some(), function == "before");
                let issue = old.ancestor.unwrap_or(k);
                let event = match (function, old.lost) {
                    ("before", Some(Loss::Read(j)))
                    | ("after", Some(Loss::SharedBorrow(j)))
                    | ("waiting", Some(Loss::Reservation(j)))
                    | ("place", Some(Loss::Move(j))) => j,
                    ("change", Some(Loss::Update(j))) => j - 2,
                    _ => panic!("{function} {old:?}"),
                };
                let index = proof.issues[&issue].index;
                let at = m
                    .facts
                    .location_table
                    .as_ref()
                    .unwrap()
                    .start_index(m.path[m.points[event] - 1]);
                let n = input.loan_invalidated_at.len();
                input
                    .loan_invalidated_at
                    .retain(|&(p, l)| p != at || l.as_usize() != index);
                assert!(input.loan_invalidated_at.len() < n, "{function}");
                let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut changed = next.trace().unwrap();
                prove(&next, &input, &mut changed).unwrap();
                assert_eq!(h.events, changed.events);
                let obstruction = changed.shared.references[&id].lost;
                match function {
                    "waiting" => assert!(matches!(obstruction, Some(Loss::Activation(_)))),
                    "change" => assert_eq!(obstruction, Some(Loss::Replace(event + 2))),
                    _ => assert_eq!(obstruction, None, "{function}"),
                }
                assert_ne!(old.lost, obstruction, "{function}");
            }
        });
    }

    #[test]
    fn a_later_store_cannot_explain_a_missing_replacing_drop() {
        with_compiler("18/through", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "twice")
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            let proof = prove(&m, &input, &mut h).unwrap();
            let q = h
                .shared
                .references
                .values()
                .find(|r| m.outline.vars[r.slot].name == "q")
                .unwrap();
            let Origin::Issue(issue) = q.origin else {
                panic!()
            };
            let Some(Loss::Replace(drop)) = q.lost else {
                panic!()
            };
            assert!(matches!(h.events[drop].action, Action::DropThrough { .. }));
            assert!(matches!(h.events[drop + 1].action, Action::Store { .. }));
            let index = proof.issues[&issue].index;
            let point = |j: usize| {
                m.facts
                    .location_table
                    .as_ref()
                    .unwrap()
                    .start_index(m.path[m.points[j] - 1])
            };
            let end = point(drop);
            let store = point(drop + 1);
            assert_ne!(end, store);
            let at = |p| {
                input
                    .loan_invalidated_at
                    .iter()
                    .any(|&(x, l)| x == p && l.as_usize() == index)
            };
            assert!(at(end) && at(store));
            input
                .loan_invalidated_at
                .retain(|&(p, l)| p != end || l.as_usize() != index);
            let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut changed = next.trace().unwrap();
            assert!(matches!(
                prove(&next, &input, &mut changed),
                Err(Error::Loan {
                    reason: "missing conflict at replacing drop",
                    ..
                })
            ));
        });
    }

    #[test]
    fn two_accesses_at_one_point_need_both_entries() {
        with_compiler("17/updates", |tcx, file| {
            for (name, entries) in [("add_tax", 2), ("see_price", 1)] {
                let def = tcx
                    .hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap();
                let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                let proof = prove(&m, &input, &mut h).unwrap();
                let old = h.shared.references.values().next().unwrap();
                let Origin::Issue(issue) = old.origin else {
                    panic!()
                };
                let store = match (name, old.lost) {
                    ("add_tax", Some(Loss::Update(j))) | ("see_price", Some(Loss::Replace(j))) => j,
                    _ => panic!("{name} {old:?}"),
                };
                let index = proof.issues[&issue].index;
                // Floating point addition does not have an overflow pair.
                assert_eq!(m.points[store - 2], m.points[store]);
                let point = m
                    .facts
                    .location_table
                    .as_ref()
                    .unwrap()
                    .start_index(m.path[m.points[store] - 1]);
                let positions: Vec<_> = input
                    .loan_invalidated_at
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &(p, l))| (p == point && l.as_usize() == index).then_some(i))
                    .collect();
                assert_eq!(positions.len(), entries);
                let row = input.loan_invalidated_at[positions[0]];
                if entries == 2 {
                    input.loan_invalidated_at.remove(positions[0]);
                } else {
                    input.loan_invalidated_at.push(row);
                }
                // In both cases the index and the point are still there.
                assert!(input.loan_invalidated_at.contains(&row));
                let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut changed = next.trace().unwrap();
                assert!(matches!(
                    prove(&next, &input, &mut changed),
                    Err(Error::Loan {
                        reason: "unexplained compiler invalidation",
                        ..
                    })
                ));
            }
        });
    }

    #[test]
    fn a_base_can_close_without_invalidating_the_referent() {
        with_compiler("17/surviving", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "external")
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            let proof = prove(&m, &input, &mut h).unwrap();
            let q = h
                .shared
                .references
                .values()
                .find(|r| m.outline.vars[r.slot].name == "q")
                .unwrap();
            assert_eq!(q.lost, None);
            let Origin::Issue(issue) = q.origin else {
                panic!()
            };
            let index = proof.issues[&issue].index;
            let &(_, loan, _) = input
                .loan_issued_at
                .iter()
                .find(|(_, l, _)| l.as_usize() == index)
                .unwrap();
            let local = m.outline.vars.iter().find(|v| v.name == "r").unwrap().local;
            let loc = *m
                .path
                .iter()
                .find(|loc| {
                    m.facts.body[loc.block]
                        .statements
                        .get(loc.statement_index)
                        .is_some_and(|s| matches!(s.kind,StatementKind::StorageDead(l) if l==local))
                })
                .unwrap();
            let point = m.facts.location_table.as_ref().unwrap().start_index(loc);
            assert!(!input.loan_invalidated_at.contains(&(point, loan)));
            input.loan_invalidated_at.push((point, loan));
            let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut changed = next.trace().unwrap();
            assert!(matches!(
                prove(&next, &input, &mut changed),
                Err(Error::Loan {
                    reason: "wrong end of borrowed local",
                    ..
                })
            ));
        });
    }

    #[test]
    fn a_shared_reference_lasts_past_the_reservation_but_not_the_activation() {
        with_compiler("16/reservations", |tcx, file| {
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
        with_compiler("16/permissions", |tcx, file| {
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
