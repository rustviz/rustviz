//! The borrower can be a private pointer for an already exclusive
//! operand. Identify it by the temporary which the Call consumes.
use super::{bad, position, Check, Walk};
use crate::steps::history::{Action, BorrowKind, History, Holder};
use rustc_borrowck::consumers::TwoPhaseActivation;
use rustc_middle::mir::{self, Location};
use std::collections::BTreeMap;

impl Walk<'_, '_> {
    pub(super) fn activations(&mut self, h: &History) -> Check<()> {
        let set = &self.facts.borrow_set;
        let mut expected = BTreeMap::<usize, Location>::new();
        for (&local, &holder) in &self.saved {
            let Holder::Argument { operand, call } = holder else {
                return Err(bad(0, "call argument"));
            };
            let mut reservation = match h.events[operand].action {
                Action::Borrow { access, .. } if access.kind == BorrowKind::Reserved => {
                    Some(self.evidence.issues[&operand].index)
                }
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
                let step = self.points[call] - 1;
                let activate = self.path[step];
                let Some((_, data)) = set.location_map().get_index(index) else {
                    return Err(bad(step, "missing reservation"));
                };
                if data.assigned_place().as_local() != Some(local)
                    || self.carriers[&local].trail.last() != Some(&index)
                    || self.carriers[&local].first > step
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
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("16/change", |tcx| {
        let file = File::select(tcx, None).unwrap();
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
