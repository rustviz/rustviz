//! The borrower can be a private pointer for an already exclusive
//! operand. Identify it by the temporary which the Call consumes.
use super::{bad, position, Check, Walk};
use crate::steps::history::{Action, BorrowKind, Demand, History, Holder};
use rustc_borrowck::consumers::{BorrowSet, TwoPhaseActivation};
use rustc_middle::mir::{self, Location};
use std::collections::{BTreeMap, BTreeSet};

// Check at the activating instruction, before its primary effect.
// An activation in the right place is insufficient if even one of
// the older loans of the place still reaches that instruction.
fn activate(
    set: &BorrowSet<'_>,
    loc: Location,
    i: usize,
    live: &BTreeSet<usize>,
    restricts: impl Fn(usize) -> bool,
) -> Check<()> {
    let Some(activations) = set.activation_map().get(&loc) else {
        return Ok(());
    };
    let base = |k| {
        set.location_map()
            .get_index(k)
            .map(|(_, loan)| loan.borrowed_place())
            .ok_or(bad(i, "missing active loan"))
    };
    for index in activations {
        let index = index.as_usize();
        // The private operand reaches activation. A shallow
        // write to the pointer can have killed the restriction on
        // its old value. rustc still checks the same written place
        // against every other loan at this call.
        if live.contains(&index) != restricts(index) {
            return Err(bad(i, "activation after expiry"));
        }
        let place = base(index)?;
        for &k in live {
            if k != index && base(k)? == place {
                return Err(bad(i, "other loan at activation"));
            }
        }
    }
    Ok(())
}

impl Walk<'_, '_> {
    // Observe the actual Borrows set just before each effect. At a
    // reservation count carriers as well as distinct older issues.
    // At activation even the last of those issues must have gone.
    pub(super) fn phases(&self, h: &mut History, i: usize, live: &BTreeSet<usize>) -> Check<()> {
        let loc = self.path[i];
        let set = &self.facts.borrow_set;
        let loans = set.location_map();
        activate(set, loc, i, live, |k| self.alive(k, i))?;
        let Some((index, _, loan)) = loans.get_full(&loc) else {
            return Ok(());
        };
        if !self.evidence.activations.contains_key(&index) {
            return Ok(());
        }
        let mut earlier = BTreeSet::new();
        for &k in live {
            let (_, other) = loans.get_index(k).ok_or(bad(i, "missing active loan"))?;
            if other.borrowed_place() == loan.borrowed_place() {
                if !matches!(other.kind(), mir::BorrowKind::Shared) {
                    return Err(bad(i, "exclusive loan at reservation"));
                }
                earlier.insert(k);
            }
        }
        if earlier.is_empty() {
            return Ok(());
        }
        // Every private reservation here borrows through a fresh
        // temporary. Only a public one can have earlier readers.
        let id = *self
            .issued
            .get(&index)
            .ok_or(bad(i, "shared use of a private base"))?;
        let mut observed = BTreeSet::new();
        let mut names = vec![];
        for (&local, indices) in &self.origins {
            if !self.live.needed(local, loc) {
                continue;
            }
            for &k in indices.intersection(&earlier) {
                let slot = self
                    .outline
                    .named(local)
                    .ok_or(bad(i, "anonymous reader at reservation"))?;
                let issue = *self.issued.get(&k).ok_or(bad(i, "private reader"))?;
                let by = self.named_holder(slot, k, i);
                names.push(Demand { issue, by });
                observed.insert(k);
            }
        }
        for p in self.lifetimes.iter().filter(|p| p.live(i)) {
            for &index in &self.interior[&p.local] {
                if !earlier.contains(&index) {
                    continue;
                }
                let slot = self
                    .outline
                    .named(p.local)
                    .ok_or(bad(i, "anonymous earlier reader"))?;
                let receipt = p.receipt.ok_or(bad(i, "no reader receipt"))?;
                let issue = *self
                    .issued
                    .get(&index)
                    .ok_or(bad(i, "private earlier reader"))?;
                names.push(Demand {
                    issue,
                    by: Holder::Named { slot, receipt },
                });
                observed.insert(index);
            }
        }
        names.sort_by_key(|d| (d.by, std::cmp::Reverse(d.issue)));
        names.dedup();
        if observed != earlier || h.shared.at_reservation.insert(id, names).is_some() {
            return Err(bad(i, "shared loan census"));
        }
        Ok(())
    }

    pub(super) fn activations(&mut self, h: &History) -> Check<()> {
        let set = &self.facts.borrow_set;
        let mut expected = BTreeMap::<usize, Location>::new();
        for (&local, saved) in &self.saved {
            let Some(holder) = saved.supplier(&h.events) else {
                continue;
            };
            let operand = match holder {
                Holder::Argument { operand, .. } | Holder::Contribution { operand, .. } => operand,
                _ => return Err(bad(0, "unsaved operand")),
            };
            let mut reservation = match h.events[operand].action {
                Action::Borrow { access, .. } if access.kind == BorrowKind::Reserved => {
                    Some(self.evidence.issues[&operand].index)
                }
                Action::Lend { access, .. } if access.kind == BorrowKind::Reserved => Some(
                    self.evidence
                        .issues
                        .get(&operand)
                        .unwrap_or_else(|| &self.evidence.lent[&operand])
                        .index,
                ),
                _ => None,
            };
            if let Some(links) = h.shared.forwarded.get(&operand) {
                let actual = self
                    .evidence
                    .forwarded
                    .get(&operand)
                    .ok_or(bad(0, "missing private issue"))?;
                if actual.len() != links.len() {
                    return Err(bad(0, "private chain"));
                }
                for (link, w) in links.iter().zip(actual) {
                    if link.kind == BorrowKind::Reserved && reservation.replace(w.index).is_some() {
                        return Err(bad(0, "two reservations for one argument"));
                    }
                }
            }
            if let Some(index) = reservation {
                // The operand walk identified the one instruction
                // which consumes this saved pointer, including the
                // array assembly before a vector's completion.
                let c = self
                    .carriers
                    .first(local)
                    .ok_or(bad(0, "reservation carrier"))?;
                let step = c.last.ok_or(bad(0, "unconsumed reservation"))?;
                let activate = self.path[step];
                let Some((_, data)) = set.location_map().get_index(index) else {
                    return Err(bad(step, "missing reservation"));
                };
                if data.assigned_place().as_local() != Some(local)
                    || self.carriers.at(local, step).and_then(|c| c.trail.last()) != Some(&index)
                    || expected.insert(index, activate).is_some()
                {
                    return Err(bad(step, "activation operand"));
                }
            }
        }
        // Do not collapse several activations at the same instruction.
        // Check both directions of BorrowSet's index, including the
        // absence of any activation on an immediate loan.
        for (index, loan) in set.location_map().values().enumerate() {
            if !self.reserved.contains(&index) {
                continue;
            }
            let activation = match loan.kind() {
                mir::BorrowKind::Mut {
                    kind: mir::MutBorrowKind::TwoPhaseBorrow,
                } => {
                    let &at = expected.get(&index).ok_or(bad(0, "missing activation"))?;
                    TwoPhaseActivation::ActivatedAt(at)
                }
                _ => TwoPhaseActivation::NotTwoPhase,
            };
            if loan.activation_location() != activation {
                return Err(bad(0, "activation location"));
            }
        }
        let mut actual = BTreeMap::new();
        for (&at, loans) in set.activation_map() {
            if loans.is_empty() {
                return Err(bad(0, "empty activation"));
            }
            for loan in loans {
                if actual.insert(loan.as_usize(), at).is_some() {
                    return Err(bad(0, "duplicate activation"));
                }
            }
        }
        // An activation belongs to a walk precisely when its reserve
        // belongs to that walk. Check both ends, including a stray
        // activation on a different arm or after the join.
        let visited: std::collections::BTreeSet<_> = self.path.iter().copied().collect();
        for (&index, at) in &actual {
            if index >= set.location_map().len()
                || self.reserved.contains(&index) != visited.contains(at)
            {
                return Err(bad(0, "activation outside the call's visit"));
            }
        }
        actual.retain(|index, _| self.reserved.contains(index));
        if actual != expected {
            return Err(bad(0, "activation inventory"));
        }
        self.evidence.activations = actual
            .into_iter()
            .map(|(index, at)| (index, position(at)))
            .collect();
        Ok(())
    }
}

#[test]
fn the_private_issue_and_the_edge_at_its_point_are_both_required() {
    use super::{prove, Error, Machine, PoloniusInput};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("16/change", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "distinct")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            change(&mut raw);
            prove(&m, &raw, &mut h)
        };
        let proof = inspect(&|_| {}).unwrap();
        assert_eq!(proof.activations.len(), 2);
        for forwarded in proof.forwarded.values() {
            let [w] = &forwarded[..] else { panic!() };
            let missing = inspect(&|raw| {
                raw.loan_issued_at
                    .retain(|(_, l, _)| l.as_usize() != w.index)
            });
            assert!(matches!(
                missing,
                Err(Error::Loan {
                    reason: "issue facts",
                    ..
                })
            ));
            let shifted = inspect(&|raw| {
                let &(via, _, at) = raw
                    .loan_issued_at
                    .iter()
                    .find(|(_, l, _)| l.as_usize() == w.index)
                    .unwrap();
                let other = raw.cfg_edge[0].0;
                assert_ne!(other, at);
                for (_, sub, point) in &mut raw.subset_base {
                    if *sub == via && *point == at {
                        *point = other;
                    }
                }
            });
            assert!(matches!(
                shifted,
                Err(Error::Loan {
                    reason: "reborrow constraints",
                    ..
                })
            ));
        }
    })
}

#[test]
fn an_old_reader_must_be_gone_at_activation_on_this_place() {
    use super::{Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("19/earlier", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "other")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let _ = m.trace().unwrap();
        let set = &m.facts.borrow_set;
        let (&loc, active) = set.activation_map().iter().next().unwrap();
        let k = m.path.iter().position(|&p| p == loc).unwrap();
        assert_eq!(active.len(), 1);
        let push = active[0].as_usize();
        let readers = set
            .location_map()
            .values()
            .enumerate()
            .filter(|(_, b)| matches!(b.kind(), mir::BorrowKind::Shared))
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        let [a, b] = readers[..] else { panic!() };
        activate(set, loc, k, &BTreeSet::from([push]), |_| true).unwrap();
        // Simulate a delayed end for b, then for a. Only a has
        // the same borrowed place as the reservation.
        activate(set, loc, k, &BTreeSet::from([b, push]), |_| true).unwrap();
        assert!(matches!(
            activate(set, loc, k, &BTreeSet::from([a, push]), |_| true),
            Err(Error::Loan {
                reason: "other loan at activation",
                ..
            })
        ));
        assert!(matches!(
            activate(set, loc, k, &BTreeSet::from([b]), |_| true),
            Err(Error::Loan {
                reason: "activation after expiry",
                ..
            })
        ));
    })
}
