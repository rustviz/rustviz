//! An end belongs to an arriving issue, while use of a named
//! carrier is a question about *all* continuations. Do this before
//! equating the answers to one proposed edit on different arrivals.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Sites = BTreeMap<usize, super::super::Site>;
type Needs = BTreeMap<Id, BTreeMap<(Slot, Id), Sites>>;

/// A transfer of a named address is a constraint on the whole body.
/// This is independent of the actual object selected on one visit.
/// Keep the edge even on a visit supplying a parameter or a literal.
#[derive(Default)]
struct Transfers(BTreeMap<Slot, BTreeSet<Slot>>);

impl Transfers {
    fn collect(paths: &Paths<History>) -> Check<Self> {
        let mut graph = Self::default();
        for path in paths.iter() {
            let h = &path.value;
            for (&receipt, r) in &h.shared.references {
                let Write {
                    input: Input::From(k),
                    ..
                } = h.events[receipt].action
                else {
                    continue;
                };
                for operand in h.shared.contributors(k) {
                    let from = match h.events[operand].action {
                        Read { source, .. } => source.slot,
                        Borrow { source, access, .. } if access.through => source.slot,
                        Borrow { .. } => continue,
                        _ => return Err(Error::Carrier),
                    };
                    graph.0.entry(from).or_default().insert(r.slot);
                }
            }
        }
        Ok(graph)
    }

    // The IDs in this closure belong exclusively to h. Alternative
    // assignments can make cycles, even with no loop in the function.
    fn reaching(&self, shared: &Shared) -> BTreeMap<Slot, BTreeSet<Id>> {
        let mut pending: Vec<_> = shared
            .references
            .values()
            .flat_map(|r| {
                shared
                    .obligations(r.origin)
                    .into_iter()
                    .map(move |i| (r.slot, i))
            })
            .collect();
        let mut reached = BTreeMap::<Slot, BTreeSet<Id>>::new();
        while let Some((slot, i)) = pending.pop() {
            if reached.entry(slot).or_default().insert(i) {
                if let Some(next) = self.0.get(&slot) {
                    pending.extend(next.iter().map(|&dest| (dest, i)));
                }
            }
        }
        reached
    }
}

// Group by the sequence of arms taken *before* this test. At such
// a prefix, all local event numbers through dispatch agree. Distinct
// arrivals at the same written test need not have the same receipts.
pub(super) fn resolve(paths: &mut Paths<History>) -> Check<()> {
    if paths.iter().all(|p| p.value.turns.is_empty()) {
        return Ok(());
    }
    let transfers = Transfers::collect(paths)?;
    let mut tests = BTreeMap::<Vec<usize>, Needs>::new();
    let mut uses = BTreeMap::<usize, BTreeSet<Slot>>::new();
    for p in paths.iter() {
        let h = &p.value;
        let supplied = transfers.reaching(&h.shared);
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
                | Load {
                    source, receipt, ..
                }
                | Store {
                    target: source,
                    receipt,
                    ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                }
                | Mention {
                    source,
                    former: Some(receipt),
                    ..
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
                let direct = supplied.get(&source.slot).into_iter().flatten();
                let contents = h
                    .shared
                    .enclosed
                    .get(&receipt)
                    .into_iter()
                    .flat_map(|held| &held.issues)
                    .filter(|&&issue| issue < t.start);
                for &link in direct.chain(contents) {
                    need.entry(link)
                        .or_default()
                        .entry((source.slot, receipt))
                        .or_default()
                        .insert(source.token.start, source.token);
                }
            }
        }
        for g in &h.gaps {
            for d in g.slots.iter().flat_map(|a| &a.demands) {
                if let Holder::Named { slot, receipt } = d.by {
                    if h.shared.references.contains_key(&receipt) {
                        uses.entry(g.first).or_default().insert(slot);
                    }
                }
            }
        }
    }

    for h in paths.values_mut() {
        let supplied = transfers.reaching(&h.shared);
        let mut prefix = Vec::new();
        let retired: BTreeMap<_, _> = h
            .events
            .iter()
            .enumerate()
            .filter_map(|(k, e)| {
                if let Retire { slot } = e.action {
                    Some((slot, k))
                } else {
                    None
                }
            })
            .collect();
        // A later dispatch with remaining demands supersedes an
        // earlier one. A later actual use wins over either. In
        // particular the chosen arm can lead to a second split.
        for (turn, t) in h.turns.iter().enumerate() {
            let need = &tests[&prefix];
            prefix.push(t.arm);
            for &(_, receipt) in need.values().flat_map(|g| g.keys()) {
                h.shared.carried.insert(receipt, turn);
            }
            for end in &mut h.shared.ends {
                let Some(holders) = need.get(&end.issue) else {
                    continue;
                };
                if end.demand(&h.turns) >= (t.start, t.fork.test.end) {
                    continue;
                }
                // The base's local storage can already have closed
                // before the last decision about a derived holder.
                let owner = h.shared.loans[&end.issue].owner;
                if let Some(&at) = retired.get(&owner).filter(|&&k| k < t.start) {
                    *end = LoanEnd::used(
                        end.issue,
                        at,
                        Holder::Storage {
                            slot: owner,
                            last: Requirement::Entrance { turn },
                        },
                    );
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
            let mut needed = BTreeMap::<Slot, Vec<Demand>>::new();
            for (&receipt, &turn) in &h.shared.carried {
                let Some(held) = h.shared.enclosed.get(&receipt) else {
                    continue;
                };
                let t = &h.turns[turn];
                if receipt >= g.cut || (g.cut, g.first) > (t.start, t.fork.test.last) {
                    continue;
                }
                for &issue in &held.issues {
                    let owner = h.shared.loans[&issue].owner;
                    if issue < g.cut
                        && g.active.binary_search(&owner).is_ok()
                        && h.shared
                            .ends
                            .iter()
                            .any(|end| end.issue == issue && end.at(&h.turns).0 >= g.cut)
                    {
                        needed
                            .entry(owner)
                            .or_default()
                            .push(Demand { issue, by: held.by });
                    }
                }
            }
            for &slot in uses.get(&g.first).into_iter().flatten() {
                let i = g.active.binary_search(&slot).map_err(|_| Error::Carrier)?;
                let receipt = match g.slots[i].state {
                    State::Full(k) => k,
                    State::Moved(k) => {
                        let Read {
                            receipt,
                            mode: Mode::Move,
                            ..
                        } = h.events[k].action
                        else {
                            return Err(Error::Carrier);
                        };
                        receipt
                    }
                    State::Empty => return Err(Error::Carrier),
                };
                if h.shared
                    .references
                    .get(&receipt)
                    .is_none_or(|r| r.slot != slot)
                {
                    return Err(Error::Carrier);
                }
                for &issue in supplied.get(&slot).into_iter().flatten() {
                    let owner = h.shared.loans[&issue].owner;
                    if g.active.binary_search(&owner).is_ok() {
                        needed.entry(owner).or_default().push(Demand {
                            issue,
                            by: Holder::Named { slot, receipt },
                        });
                    }
                }
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                let mut all = needed.remove(&slot).unwrap_or_default();
                all.extend(a.demands.iter().copied().filter(|d| {
                    match d.by {
                        Holder::Named { receipt, .. } => h
                            .shared
                            .enclosed
                            .get(&receipt)
                            .is_some_and(|v| v.issues.contains(&d.issue)),
                        _ => true,
                    }
                }));
                all.sort_by_key(|d| (d.by, d.issue));
                all.dedup();
                a.demands = all;
            }
            if !needed.is_empty() {
                return Err(Error::Carrier);
            }
        }
    }
    Ok(())
}

#[test]
fn global_transfers_preserve_both_directions_even_when_only_one_value_has_a_loan() {
    // Both p→q and q→p are written. On this visit p is installed
    // from an input and q has two public issues on its actual path.
    let mut shared = Shared::default();
    let plain = Origin::Parameter(1);
    shared.references.insert(2, Reference::new(2, plain));
    let later = Origin::Issue(6);
    shared.loans.insert(
        4,
        Loan {
            owner: 0,
            receipt: 0,
            parent: None,
        },
    );
    shared
        .references
        .insert(5, Reference::new(5, Origin::Issue(4)));
    shared.loans.insert(
        6,
        Loan {
            owner: 5,
            receipt: 5,
            parent: Some(4),
        },
    );
    shared.references.insert(7, Reference::new(3, later));
    let arcs = Transfers(BTreeMap::from([
        (2, BTreeSet::from([3, 8])),
        (3, BTreeSet::from([2])),
        (9, BTreeSet::from([2])),
    ]));
    let reaching = arcs.reaching(&shared);
    let both = BTreeSet::from([4, 6]);
    assert_eq!(reaching[&2], both);
    assert_eq!(reaching[&3], both);
    assert_eq!(reaching[&8], both);
    assert_eq!(reaching[&5], BTreeSet::from([4]));
    assert!(!reaching.contains_key(&9));
    assert!(shared.obligations(plain).is_empty());
    assert_eq!(shared.obligations(later), both);
}
