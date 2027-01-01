//! An end belongs to an arriving issue, while use of a named
//! carrier is a question about *all* continuations. Do this before
//! equating the answers to one proposed edit on different arrivals.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Sites = BTreeMap<usize, super::super::Site>;
type Needs = BTreeMap<Id, BTreeMap<(Slot, Id), Sites>>;

// Group by the sequence of arms taken *before* this test. At such
// a prefix, all local event numbers through dispatch agree. Distinct
// arrivals at the same written test need not have the same receipts.
pub(super) fn resolve(paths: &mut Paths<History>) -> Check<()> {
    let mut tests = BTreeMap::<Vec<usize>, Needs>::new();
    let mut uses = BTreeMap::<usize, BTreeSet<Slot>>::new();
    for p in paths.iter() {
        let h = &p.value;
        let mut prefix = Vec::new();
        for t in &h.turns {
            let need = tests.entry(prefix.clone()).or_default();
            prefix.push(t.arm);
            for event in &h.events[t.start..] {
                let (Read {
                    source, receipt, ..
                }
                | Borrow {
                    source, receipt, ..
                }
                | Mention {
                    source,
                    receipt: Some(receipt),
                    ..
                }) = event.action
                else {
                    continue;
                };
                if receipt >= t.start {
                    continue;
                }
                if let Some(Reference {
                    origin: Origin::Issue(issue),
                    ..
                }) = h.shared.references.get(&receipt)
                {
                    need.entry(*issue)
                        .or_default()
                        .entry((source.slot, receipt))
                        .or_default()
                        .insert(source.token.start, source.token);
                }
            }
        }
        for g in &h.gaps {
            for d in g.slots.iter().flat_map(|a| &a.demands) {
                if let Holder::Named { slot, .. } = d.by {
                    uses.entry(g.first).or_default().insert(slot);
                }
            }
        }
    }

    for h in paths.values_mut() {
        let mut prefix = Vec::new();
        // A later dispatch with remaining demands supersedes an
        // earlier one. A later actual use wins over either. In
        // particular the chosen arm can lead to a second split.
        for (turn, t) in h.turns.iter().enumerate() {
            let need = &tests[&prefix];
            prefix.push(t.arm);
            for end in &mut h.shared.ends {
                let Some(holders) = need.get(&end.issue) else {
                    continue;
                };
                if end.last().is_some_and(|u| u.after >= t.start) {
                    continue;
                }
                end.point = End::Entry {
                    turn,
                    departed: holders
                        .iter()
                        .map(|(&(slot, receipt), sites)| Departed {
                            slot,
                            receipt,
                            uses: sites.values().copied().collect(),
                        })
                        .collect(),
                };
            }
        }
        h.shared.ends.sort_by_key(|e| (e.at(&h.turns), e.issue));

        // At a common editable break, any later use suffices for
        // *this* arrival's carrier. A saved operand instead has one
        // enclosing call on every continuation. Preserve its identity.
        for g in &mut h.gaps {
            let Some(named) = uses.get(&g.first) else {
                continue;
            };
            let mut needed = BTreeMap::<Slot, Vec<Demand>>::new();
            for &slot in named {
                let i = g.active.binary_search(&slot).map_err(|_| Error::Carrier)?;
                let State::Full(receipt) = g.slots[i].state else {
                    return Err(Error::Carrier);
                };
                let Some(Reference {
                    origin: Origin::Issue(issue),
                    ..
                }) = h.shared.references.get(&receipt)
                else {
                    return Err(Error::Carrier);
                };
                let owner = h.shared.loans[issue].owner;
                needed.entry(owner).or_default().push(Demand {
                    issue: *issue,
                    by: Holder::Named { slot, receipt },
                });
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                let mut all = needed.remove(&slot).unwrap_or_default();
                all.extend(
                    a.demands
                        .iter()
                        .copied()
                        .filter(|d| matches!(d.by, Holder::Argument { .. })),
                );
                a.demands = all;
            }
            if !needed.is_empty() {
                return Err(Error::Carrier);
            }
        }
    }
    Ok(())
}
