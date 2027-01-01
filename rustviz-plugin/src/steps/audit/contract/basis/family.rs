//! Two different quantifiers. The life of a particular pointer
//! includes uses reachable from this arrival at a test. Permission
//! for a proposed statement must hold on every visit to its break.
use super::*;
use chains::Sources;
use history::{Departed, Turn};

// An entry with cut i is after operation i-1 and before operation i.
// Test ends order successive choices even when all their arms are empty.
pub(super) type When = (Id, usize);
pub(super) fn operation(id: Id) -> When {
    (id, usize::MAX)
}

pub(super) struct Edge {
    pub turn: usize,
    pub at: When,
    uses: BTreeMap<usize, Site>,
    slot: Slot,
    issues: BTreeSet<Id>,
}

pub(super) type Later = BTreeMap<Id, Edge>;

impl Basis<'_> {
    // Extend each incoming named carrier to the LAST dispatch at
    // which it has a possible use. The eventual use on this very
    // word, if any, competes with that cut in chains::coverage.
    pub(super) fn later(
        &self,
        turns: &[Turn],
        peers: &[Basis<'_>],
        s: &Sources,
        positions: &BTreeMap<Id, history::Held>,
    ) -> Result<Later> {
        let mut later = Later::new();
        for (n, t) in turns.iter().enumerate().rev() {
            let cut = t.start;
            for peer in peers {
                if peer.via.get(..n) != Some(&self.via[..n]) {
                    continue;
                }
                ensure!(
                    peer.events.get(..cut) == Some(&self.events[..cut])
                        && peer.positions.get(..cut) == Some(&self.positions[..cut])
                        && peer.positions.get(cut).is_none_or(|&p| p > t.fork.test.end),
                    "different operations on a common prefix"
                );
                for e in &peer.events[cut..] {
                    let (Action::Read {
                        source, receipt, ..
                    }
                    | Action::Load {
                        source, receipt, ..
                    }
                    | Action::Store {
                        target: source,
                        receipt,
                        ..
                    }
                    | Action::DropThrough {
                        target: source,
                        receipt,
                    }
                    | Action::Mention {
                        source,
                        former: Some(receipt),
                        ..
                    }
                    | Action::Mention {
                        source,
                        receipt: Some(receipt),
                        ..
                    }
                    | Action::Borrow {
                        source, receipt, ..
                    }) = e.action
                    else {
                        continue;
                    };
                    if receipt >= cut {
                        continue;
                    }
                    let mut issues = BTreeSet::new();
                    if let Some(r) = s.references.get(&receipt) {
                        ensure!(
                            r.slot == source.slot && self.f.bindings[r.slot].ty.is_reference(),
                            "wrong incoming carrier"
                        );
                        issues.extend(s.required(&r.origin)?);
                    }
                    if let Some(held) = positions.get(&receipt) {
                        ensure!(
                            held.by
                                == Holder::Named {
                                    slot: source.slot,
                                    receipt
                                },
                            "wrong incoming contents"
                        );
                        issues.extend(held.issues.iter().copied().filter(|&k| k < cut));
                    }
                    if issues.is_empty() {
                        continue;
                    }
                    let edge = later.entry(receipt).or_insert_with(|| Edge {
                        turn: n,
                        at: (cut, t.fork.test.end),
                        uses: BTreeMap::new(),
                        slot: source.slot,
                        issues,
                    });
                    if edge.turn == n {
                        edge.uses.insert(source.token.start, source.token);
                    }
                }
            }
        }
        Ok(later)
    }
}

impl Edge {
    pub(super) fn departure(&self, slot: Slot, receipt: Id) -> Departed {
        Departed {
            slot,
            receipt,
            uses: self.uses.values().copied().collect(),
        }
    }
}

// All named carriers at this last endpoint cease together. Resolve
// names separately before reducing to one end per issue. A holder
// can disappear even when a copy of the pointer is still needed.
pub(super) fn entries(later: &Later) -> Result<BTreeMap<(Id, usize), Vec<Departed>>> {
    let mut departing = BTreeMap::<(Id, usize), Vec<Departed>>::new();
    for (&receipt, edge) in later {
        for &issue in &edge.issues {
            departing
                .entry((issue, edge.turn))
                .or_default()
                .push(edge.departure(edge.slot, receipt));
        }
    }
    for names in departing.values_mut() {
        names.sort_by_key(|r| (r.slot, r.receipt));
    }
    Ok(departing)
}

pub(super) fn intersect(facts: &mut [Facts<'_>]) -> Result<()> {
    let mut at = BTreeMap::<_, Vec<_>>::new();
    for f in facts {
        for g in &mut f.gaps {
            at.entry(g.first).or_default().push(g);
        }
    }
    for group in at.values_mut() {
        let first = &group[0];
        ensure!(
            group
                .iter()
                .all(|g| g.active == first.active && g.last == first.last),
            "different columns at one break"
        );
        for k in 0..first.active.len() {
            let every = |p: fn(&Answer) -> bool| group.iter().all(|g| p(&g.slots[k]));
            let read = every(|a| a.read);
            let exclusive = every(|a| a.exclusive);
            let assign = every(|a| a.assign);
            let take = every(|a| a.take == Some(true));
            let through = Through {
                read: every(|a| a.through.is_some_and(|v| v.read)),
                write: every(|a| a.through.is_some_and(|v| v.write)),
            };
            for g in group.iter_mut() {
                let a = &mut g.slots[k];
                a.read = read;
                a.exclusive = exclusive;
                a.assign = assign;
                a.take = a.take.map(|_| take);
                a.through = a.through.map(|_| through);
            }
        }
    }
    Ok(())
}
