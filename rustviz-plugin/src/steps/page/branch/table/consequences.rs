//! A claim about the state after a return, a reader before an
//! activation or a surviving address at a brace has its own domain.
//! Observe all arrivals at the operation, including those on which
//! there is no returning arrow or no loss of storage.
use super::*;
use crate::steps::words::Readers;
use history::{Demand, End, Holder, Origin, State};

#[derive(Default)]
pub(super) struct Consequences {
    // Index a remaining borrow by the place it actually concerns.
    pub remaining: BTreeMap<(Date, Slot, bool), On<Vec<Id>>>,
    pub next: BTreeMap<(Date, Slot), On<Option<Id>>>,
    // Holder at a two-phase reservation, with all its demands.
    pub readers: BTreeMap<(Date, Slot), On<Vec<Demand>>>,
    pub reservations: BTreeMap<Date, Readers>,
    pub leaving: BTreeMap<(Date, Slot), On<State>>,
    pub storage: BTreeMap<(Date, Slot), On<Survivors>>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Survivors {
    pub owner: Slot,
    pub issues: BTreeSet<Id>,
    // Carrier -> whether its value is used again on this row.
    // Retaining just the lifetime does not imply a later use.
    pub held: BTreeMap<Slot, bool>,
    pub pending: BTreeSet<Date>,
}

impl Survivors {
    fn after(t: &Table<'_>, r: Row, at: Id, issues: BTreeSet<Id>) -> Result<Self> {
        use Action::*;
        let h = t.history(r);
        let base = h
            .shared
            .lineage(*issues.first().context("no surviving obligation")?)
            .last()
            .unwrap();
        let mut held = BTreeMap::new();
        let mut note = |k: Id, value: bool| {
            if k >= at {
                return;
            }
            let Some(reference) = h.shared.references.get(&k) else {
                return;
            };
            if let Origin::Issue(head) = reference.origin {
                if h.shared.lineage(head).any(|i| issues.contains(&i)) {
                    *held.entry(reference.slot).or_insert(false) |= value;
                }
            }
        };
        for (&id, &turn) in h.shared.carried.range(..at) {
            if h.turns[turn].start > at {
                note(id, false);
            }
        }
        for e in &h.events[at + 1..] {
            match e.action {
                Read { receipt, .. }
                | Load { receipt, .. }
                | Borrow { receipt, .. }
                | DropThrough { receipt, .. }
                | Store { receipt, .. } => note(receipt, true),
                Mention {
                    receipt, former, ..
                } => {
                    if let Some(k) = receipt.or(former) {
                        note(k, false)
                    }
                }
                _ => {}
            }
        }
        let mut pending = BTreeSet::new();
        for (_, &arg) in h.shared.arguments.range(..at) {
            if arg.call > at && h.shared.kept(arg).any(|i| issues.contains(&i)) {
                pending.insert(t.date(r, Local::Event(arg.call))?);
            }
        }
        Ok(Survivors {
            issues,
            owner: h.shared.loans[&base].owner,
            held,
            pending,
        })
    }
}

impl Consequences {
    // A name and a number of loans are independent predicates. A
    // copy can add a certain reader without adding a certain loan.
    fn before(&self, f: &Function, date: Date, all: Ways) -> Readers {
        let mut certain = vec![];
        let mut groups = BTreeMap::new();
        let mut possible = Vec::<Vec<String>>::new();
        let mut lifetime = false;
        let mut charges = BTreeMap::<_, BTreeSet<Id>>::new();
        for (&(_, slot), active) in self.readers.range((date, 0)..=(date, Slot::MAX)) {
            let name = f.bindings[slot].label.clone();
            if active.ways == all {
                certain.push(name);
            } else {
                let i = *groups.entry(active.ways).or_insert_with(|| {
                    possible.push(vec![]);
                    possible.len() - 1
                });
                possible[i].push(name);
            }
            for (r, demands) in active.iter() {
                for d in demands {
                    lifetime |= matches!(d.by, Holder::Lifetime { .. });
                    charges.entry(r).or_default().insert(d.issue);
                }
            }
        }
        if possible.is_empty() {
            let loans = charges.values().next().unwrap().len();
            if charges.values().all(|ds| ds.len() == loans) {
                return Readers::Present {
                    holders: certain,
                    lifetime,
                    loans,
                };
            }
        }
        Readers::Across { certain, possible }
    }

    pub fn collect(f: &Function, t: &Table<'_>) -> Result<Self> {
        let mut q = Self::default();
        // Include rows which pay *nothing* at this date.
        let mut ask = vec![BTreeMap::new(); t.arrivals.len()];
        for (&date, ends) in &t.payments.ends {
            let owners = ends.iter().map(|end| end.owner).collect::<BTreeSet<_>>();
            for (row, &local) in t.columns[date].visits.iter() {
                let h = t.history(row);
                let at = match local {
                    Local::Event(i) => (i, usize::MAX),
                    Local::Entrance(i) => (h.turns[i].start, h.turns[i].fork.test.end),
                    _ => bail!("no operation for an end"),
                };
                ensure!(
                    ask[row.0].insert(at, (date, owners.clone())).is_none(),
                    "ambiguous end date"
                );
            }
        }
        for (r, a) in t.rows() {
            let h = a.history;
            let mut active = BTreeMap::<_, BTreeSet<_>>::new();
            let mut begin = h.shared.loans.keys().copied().peekable();
            let mut finish = h.shared.ends.iter().peekable();
            let key = |k: Id| {
                let Action::Borrow { source, access, .. } = h.events[k].action else {
                    unreachable!()
                };
                (source.slot, access.through)
            };
            for (&at, (date, slots)) in &ask[r.0] {
                while let Some(i) = begin.next_if(|&i| (i, usize::MAX) <= at) {
                    active.entry(key(i)).or_default().insert(i);
                }
                while let Some(e) = finish.next_if(|e| e.at(&h.turns) <= at) {
                    ensure!(
                        active.entry(key(e.issue)).or_default().remove(&e.issue),
                        "end before issue"
                    );
                }
                for &slot in slots {
                    for through in [false, true] {
                        if let Some(issues) =
                            active.get(&(slot, through)).filter(|ids| !ids.is_empty())
                        {
                            q.remaining
                                .entry((*date, slot, through))
                                .or_default()
                                .put(r, issues.iter().copied().collect())?;
                        }
                    }
                }
            }
            for (&id, ds) in h.shared.at_reservation.range(a.first..) {
                let at = t.date(r, Local::Event(id))?;
                let mut by = BTreeMap::<_, Vec<_>>::new();
                for &d in ds {
                    let holder = match d.by {
                        Holder::Named { slot, .. }
                        | Holder::Lifetime {
                            slot,
                            receipt: Some(_),
                            argument: None,
                        } => slot,
                        _ => bail!("missing reader of a reservation"),
                    };
                    by.entry(holder).or_default().push(d);
                }
                for (slot, demands) in by {
                    q.readers.entry((at, slot)).or_default().put(r, demands)?;
                }
            }
            for (&s, &at) in &t.structure.closing {
                if t.crossing(at) & r.bit() != 0 {
                    q.leaving.entry((at, s)).or_default().put(r, h.exit[s])?;
                }
            }
            let mut writes = h.shared.references.iter().rev().peekable();
            let mut next = BTreeMap::new();
            let mut following = BTreeMap::new();
            let mut retired = BTreeMap::<_, BTreeSet<_>>::new();
            for e in h.shared.ends.iter().rev() {
                let at = e.at(&h.turns);
                if at.0 < a.first {
                    break;
                }
                while let Some((&id, b)) = writes.next_if(|&(&id, _)| (id, usize::MAX) > at) {
                    if matches!(h.events[id].action, Action::Write { .. }) {
                        next.insert(b.slot, id);
                    }
                }
                let mut later = |date, slot| {
                    following.insert((date, slot), next.get(&slot).copied());
                };
                match &e.point {
                    End::Entry { turn, departed } => {
                        let date = t.date(r, Local::Entrance(*turn))?;
                        for p in departed {
                            later(date, p.slot);
                        }
                    }
                    End::Use(u) => match u.by {
                        Holder::Named { slot, .. }
                        | Holder::Lifetime {
                            slot,
                            argument: None,
                            ..
                        } => later(t.date(r, Local::Event(u.after))?, slot),
                        Holder::Storage { slot, .. } => {
                            let date = *t
                                .structure
                                .closing
                                .get(&slot)
                                .context("no closing name for storage end")?;
                            retired
                                .entry((date, slot, u.after))
                                .or_default()
                                .insert(e.issue);
                        }
                        _ => {}
                    },
                }
            }
            for (key, write) in following {
                q.next.entry(key).or_default().put(r, write)?;
            }
            for ((at, s, id), issues) in retired {
                q.storage
                    .entry((at, s))
                    .or_default()
                    .put(r, Survivors::after(t, r, id, issues)?)?;
            }
        }
        for at in q.readers.keys().map(|&(d, _)| d).collect::<BTreeSet<_>>() {
            let before = q.before(f, at, t.crossing(at));
            q.reservations.insert(at, before);
        }
        Ok(q)
    }
}
