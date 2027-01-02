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
    uses: BTreeMap<(usize, usize), Site>,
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
                    let (source, birth) = match e.action {
                        Action::Read {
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
                            ..
                        }
                        | Action::Borrow {
                            source, receipt, ..
                        } => (source, Some(receipt)),
                        Action::Mention {
                            source,
                            receipt,
                            former,
                            ..
                        } => (source, receipt.or(former)),
                        _ => continue,
                    };
                    if !self.f.bindings[source.slot].ty.has_lifetimes() {
                        continue;
                    }
                    let receipt = if let Some(id) = birth {
                        if id >= cut {
                            continue;
                        }
                        ensure!(
                            s.references.get(&id).is_some_and(|r| r.slot == source.slot)
                                || positions.get(&id).is_some_and(
                                    |p| matches!(p.by,Holder::Named{slot,..} if slot==source.slot)
                                )
                                || s.changes[source.slot].contains(&(id, State::Full(id))),
                            "wrong incoming reference"
                        );
                        id
                    } else {
                        let Some(&(id, State::Empty)) = s.changes[source.slot].first() else {
                            continue;
                        };
                        if id >= cut {
                            continue;
                        }
                        ensure!(
                            !s.changes[source.slot]
                                .iter()
                                .any(|&(k, state)| k < cut && state != State::Empty),
                            "uninstalled mention after installation"
                        );
                        id
                    };
                    let edge = later.entry(receipt).or_insert_with(|| Edge {
                        turn: n,
                        at: (cut, t.fork.test.end),
                        uses: BTreeMap::new(),
                    });
                    if edge.turn == n {
                        edge.uses.insert(source.token.bounds(), source.token);
                    }
                }
            }
        }
        Ok(later)
    }
}

impl Edge {
    pub(super) fn departure(&self, slot: Slot, receipt: Option<Id>) -> Departed {
        Departed {
            slot,
            receipt,
            uses: self.uses.values().copied().collect(),
        }
    }
}

// For each local read the edges in the opposite direction to
// value flow. A written transfer in another arm still constrains
// the lifetime, regardless of the value carried on that arm.
pub(super) type Ancestors = Vec<BTreeSet<Id>>;

pub(super) fn ancestors(
    f: &Function,
    peers: &[Basis<'_>],
    s: &mut Sources,
) -> Result<(Ancestors, BTreeSet<Slot>)> {
    let mut to_result = BTreeSet::new();
    let mut from = vec![BTreeSet::<Slot>::new(); s.changes.len()];
    for peer in peers {
        for (id, e) in peer.events.iter().enumerate() {
            let (target, k) = match e.action {
                Action::Write {
                    target,
                    input: Input::From(k),
                    ..
                } if reference(&f.bindings[target.slot].ty)
                    && elements::copy(peer.f, peer.events, id)?.is_none() =>
                {
                    (Some(target.slot), k)
                }
                Action::Return {
                    input: Input::From(k),
                } if reference(&f.result) => (None, k),
                _ => continue,
            };
            // The statement account records the direct argument
            // positions. Walk them back to local reads, including
            // any intermediate, unnamed results.
            let mut pending = vec![k];
            let mut seen = BTreeSet::new();
            while let Some(id) = pending.pop() {
                if !seen.insert(id) {
                    continue;
                }
                let place = match &peer
                    .events
                    .get(id)
                    .context("missing reference input")?
                    .action
                {
                    Action::Call { args, requires, .. } => {
                        for route in history::RequiredInput::direct(requires) {
                            if let Input::From(v) = *args
                                .get(route.position)
                                .context("missing selected input")?
                                .address(peer.events)
                            {
                                ensure!(v < id, "address from a later operation");
                                pending.push(v);
                            }
                        }
                        continue;
                    }
                    Action::Read { source, .. } => source,
                    Action::Borrow { source, access, .. } if access.through => source,
                    Action::Borrow { .. } => continue,
                    // A copied field's origins are the inner positions
                    // of the element, not the reference to the list.
                    Action::Compute { .. }
                        if elements::copy(peer.f, peer.events, id)?.is_some() =>
                    {
                        continue
                    }
                    _ => bail!("no reference operand"),
                };
                ensure!(
                    reference(&peer.f.bindings[place.slot].ty),
                    "address from non-reference"
                );
                if let Some(slot) = target {
                    from[slot].insert(place.slot);
                } else {
                    to_result.insert(place.slot);
                }
            }
        }
    }
    // Replacing a value does not retract its contribution to
    // the declaration's lifetime constraints.
    let mut installed = vec![BTreeSet::<Id>::new(); from.len()];
    for r in s.references.values() {
        installed[r.slot].extend(s.obligations(r));
    }
    let mut all = vec![BTreeSet::new(); from.len()];
    let mut caller_bound = BTreeSet::new();
    for (slot, due) in all.iter_mut().enumerate() {
        let mut stack = vec![slot];
        let mut seen = BTreeSet::new();
        while let Some(n) = stack.pop() {
            if seen.insert(n) {
                due.extend(&installed[n]);
                stack.extend(from[n].iter().copied());
            }
        }
        if to_result.contains(&slot) {
            s.returned.extend(due.iter().copied());
        }
        if to_result.contains(&slot) || slot < f.parameters && reference(&f.bindings[slot].ty) {
            caller_bound.extend(
                seen.into_iter()
                    .filter(|&n| matches!(f.bindings[n].ty, Kind::Mutable(_))),
            );
        }
    }
    Ok((all, caller_bound))
}

pub(super) fn intersect(facts: &mut [Facts<'_>]) -> Result<()> {
    let mut at = BTreeMap::<_, Vec<_>>::new();
    for f in facts {
        for g in &mut f.gaps {
            at.entry(g.key()).or_default().push(g);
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
