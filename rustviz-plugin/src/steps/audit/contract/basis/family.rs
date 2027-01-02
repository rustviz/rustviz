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
    pub(super) fn later(&self, turns: &[Turn], peers: &[Basis<'_>], s: &Sources) -> Result<Later> {
        let mut later = Later::new();
        for (n, t) in turns.iter().enumerate().rev() {
            let cut = t.start;
            for peer in peers {
                if peer.part.entry != self.part.entry || peer.via.get(..n) != Some(&self.via[..n]) {
                    continue;
                }
                ensure!(
                    peer.events.get(..cut) == Some(&self.events[..cut])
                        && peer.positions.get(..cut) == Some(&self.positions[..cut])
                        && peer.positions.get(cut).is_none_or(|&p| p > t.fork.test.end),
                    "different operations on a common prefix"
                );
                for (receipt, need) in peer.future(peers)?.range(..cut) {
                    let edge = later.entry(*receipt).or_insert_with(|| Edge {
                        turn: n,
                        at: (cut, t.fork.test.end),
                        uses: BTreeMap::new(),
                    });
                    if edge.turn == n {
                        edge.uses
                            .extend(need.uses.iter().map(|&site| (site.bounds(), site)));
                    }
                }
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
                    if !reference(&self.f.bindings[source.slot].ty) {
                        continue;
                    }
                    let receipt = if let Some(id) = birth {
                        if id >= cut {
                            continue;
                        }
                        ensure!(
                            s.references.get(&id).is_some_and(|r| r.slot == source.slot),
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
    s: &Sources,
) -> Result<(Ancestors, BTreeSet<Slot>)> {
    let mut from = vec![BTreeSet::<Slot>::new(); s.changes.len()];
    for peer in peers {
        for e in peer.events {
            let Action::Write {
                target,
                input: Input::From(k),
                ..
            } = e.action
            else {
                continue;
            };
            if !reference(&peer.f.bindings[target.slot].ty) {
                continue;
            }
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
                        for route in requires {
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
                    _ => bail!("no reference operand"),
                };
                ensure!(
                    reference(&peer.f.bindings[place.slot].ty),
                    "address from non-reference"
                );
                from[target.slot].insert(place.slot);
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
        if slot < f.parameters && matches!(f.bindings[slot].ty, Kind::Mutable(_)) {
            caller_bound.extend(seen);
        }
    }
    Ok((all, caller_bound))
}

pub(super) fn intersect(facts: &mut [Facts<'_>]) -> Result<()> {
    let mut at = BTreeMap::<_, Vec<_>>::new();
    for f in facts {
        for g in &mut f.gaps {
            at.entry((g.key(), None)).or_default().push(g);
        }
        for b in &mut f.boundaries {
            at.entry((b.gap.key(), Some(b.before)))
                .or_default()
                .push(&mut b.gap);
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

// A use beyond this edge can keep the last installation of a
// reference alive. Follow each name as far as the next definition
// on each successor. A second visit to the same entry for the same
// name adds precisely the same continuations.
pub(super) type Future = BTreeMap<Id, Departed>;

impl Basis<'_> {
    pub(super) fn future(&self, peers: &[Basis<'_>]) -> Result<Future> {
        use history::Action::*;
        let mut result = Future::new();
        let Some(target) = self.part.to else {
            return Ok(result);
        };
        for (slot, b) in self.f.bindings.iter().enumerate() {
            if !reference(&b.ty) || b.scope != self.f.body.block {
                continue;
            }
            let Some((birth, receipt)) =
                self.events
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(i, e)| match e.action {
                        Enter { slot: s }
                        | Write {
                            target: written::Place { slot: s, .. },
                            ..
                        } if s == slot => Some((i, Some(i))),
                        Empty { slot: s } if s == slot => Some((i, None)),
                        _ => None,
                    })
            else {
                continue;
            };
            let mut seen = BTreeSet::new();
            let mut pending = vec![target];
            let mut sites = BTreeMap::new();
            while let Some(entry) = pending.pop() {
                if !seen.insert(entry) {
                    continue;
                }
                'word: for peer in peers.iter().filter(|p| p.part.entry == entry) {
                    for e in &peer.events[peer.part.first..] {
                        match e.action {
                            Empty { slot: s }
                            | Enter { slot: s }
                            | Write {
                                target: written::Place { slot: s, .. },
                                ..
                            } if s == slot => continue 'word,
                            Read { source, .. }
                            | Borrow { source, .. }
                            | Load { source, .. }
                            | Mention { source, .. }
                            | Store { target: source, .. }
                            | DropThrough { target: source, .. }
                                if source.slot == slot =>
                            {
                                sites.insert(source.token.start, source.token);
                            }
                            _ => (),
                        }
                    }
                    pending.extend(peer.part.to);
                }
            }
            if !sites.is_empty() {
                result.insert(
                    birth,
                    Departed {
                        slot,
                        receipt,
                        uses: sites.into_values().collect(),
                    },
                );
            }
        }
        Ok(result)
    }

    pub(super) fn crossing(
        &self,
        ends: &mut Vec<LoanEnd>,
        keepers: &[chains::Need],
        turns: &[Turn],
        future: &Future,
        parent: Option<&Facts<'_>>,
    ) -> Result<BTreeMap<Id, Vec<Departed>>> {
        let mut crossing = BTreeMap::new();
        if self.f.iteration.is_none() {
            return Ok(crossing);
        }
        ends.retain(|e| {
            e.issue >= self.part.first
                || parent.is_some_and(|p| p.shared.suspended.contains_key(&e.issue))
        });
        let limit = self.events.len();
        ensure!(
            ends.iter().all(|e| e.at(turns).0 >= self.part.first),
            "earlier payment at this entry"
        );
        let paid = ends.partition_point(|e| e.at(turns) < operation(limit));
        for end in ends.split_off(paid) {
            ensure!(
                end.at(turns) == operation(limit) && self.part.to.is_some(),
                "end outside visit"
            );
            let mut debts = vec![];
            for n in keepers
                .iter()
                .filter(|n| n.demand.issue == end.issue && n.until == operation(limit))
            {
                let receipt = match n.demand.by {
                    Holder::Parameter { slot } => {
                        debts.push(Departed {
                            slot,
                            receipt: None,
                            uses: vec![],
                        });
                        continue;
                    }
                    Holder::Named { receipt, .. }
                    | Holder::Lifetime {
                        receipt: Some(receipt),
                        argument: None,
                        ..
                    } => receipt,
                    Holder::Lifetime {
                        slot,
                        receipt: None,
                        argument: None,
                    } => {
                        *future
                            .iter()
                            .find(|(_, d)| d.slot == slot)
                            .context("missing declaration")?
                            .0
                    }
                    _ => bail!("unnamed holder across test"),
                };
                debts.push(future.get(&receipt).context("no subsequent use")?.clone());
            }
            debts.sort_by_key(|d| (d.slot, d.receipt));
            ensure!(
                !debts.is_empty() && crossing.insert(end.issue, debts).is_none(),
                "missing or duplicate edge demand"
            );
        }
        Ok(crossing)
    }
}
