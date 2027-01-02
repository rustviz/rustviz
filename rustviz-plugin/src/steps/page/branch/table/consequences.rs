//! A claim about the state after a return, a reader before an
//! activation or a surviving address at a brace has its own domain.
//! Observe all arrivals at the operation, including those on which
//! there is no returning arrow or no loss of storage.
use super::*;
use crate::steps::words::{Coverage, Readers};
use history::{Demand, End, Holder, State};

// Keep each issue even though the words name each place once.
type StillBorrowed = BTreeMap<(history::Subject, bool), Vec<Id>>;

#[derive(Default)]
pub(super) struct Consequences {
    // Index a remaining borrow by the place it actually concerns.
    pub remaining: BTreeMap<(Date, Slot), On<StillBorrowed>>,
    pub next: BTreeMap<(Date, Slot), On<Option<Id>>>,
    // Holder at a two-phase reservation, with all its demands.
    pub readers: BTreeMap<(Date, Slot), On<Vec<Demand>>>,
    pub reservations: BTreeMap<Date, Readers>,
    pub leaving: BTreeMap<(Date, Slot), On<State>>,
    pub storage: BTreeMap<(Date, Slot), storage::Retirement>,
}

impl Consequences {
    // A name and a number of loans are independent predicates. A
    // copy can add a certain reader without adding a certain loan.
    fn before(&self, f: &Function, t: &Table<'_>, date: Date) -> Readers {
        use crate::steps::words::ReaderTarget;
        let rows = &t.columns[date].visits;
        let all = rows.ways;
        // A reader can hold a field of the reserved place. Or
        // the loan which it keeps may cover a larger place.
        // Keep both names until we know which prose applies.
        let mut projected = false;
        let mut facts = BTreeMap::<(String, String), Ways>::new();
        let each = rows.map(|row, local| {
            let h = t.history(row);
            let Local::Event(id) = *local else {
                unreachable!("no reservation")
            };
            let ds = h.shared.at_reservation.get(&id)?;
            projected |= h.shared.loans[&id].field.is_some();
            let mut targets = Vec::new();
            let mut holders = Vec::new();
            let mut loans = BTreeSet::new();
            let mut lifetime = false;
            for d in ds {
                let receipt = match d.by {
                    Holder::Named { receipt, .. } => receipt,
                    Holder::Lifetime {
                        receipt: Some(r), ..
                    } => {
                        lifetime = true;
                        r
                    }
                    _ => unreachable!("unnamed reader"),
                };
                let r = &h.shared.references[&receipt];
                let part = narrower(h, d.issue, d.by);
                let indirect = part
                    || r.origin != history::Origin::Issue(d.issue)
                    || matches!(d.by, Holder::Lifetime { .. });
                projected |= part || h.shared.loans[&d.issue].field.is_some();
                let who = &f.bindings[r.slot].label;
                let place = loan_name(f, h, d.issue);
                *facts.entry((place.clone(), who.clone())).or_default() |= row.bit();
                targets.push(ReaderTarget { place, indirect });
                holders.push(who.clone());
                loans.insert(d.issue);
            }
            Some(Readers::Places {
                holders,
                targets,
                loans: loans.len(),
                lifetime,
            })
        });
        if projected {
            if let Some(same) = each.unanimous(|_, d| d.clone()) {
                return same;
            }
            return Readers::Varying {
                terms: facts
                    .into_iter()
                    .map(|((place, name), on)| (Coverage { arrivals: all, on }, place, name))
                    .collect(),
            };
        }

        let mut lifetime = false;
        let mut charges = BTreeMap::<_, BTreeSet<Id>>::new();
        let readers = self.readers.range((date, 0)..=(date, Slot::MAX));
        let classes = conjoin(readers.map(|(&(_, slot), active)| {
            for (r, demands) in active.iter() {
                for d in demands {
                    lifetime |= matches!(d.by, Holder::Lifetime { .. });
                    charges.entry(r).or_default().insert(d.issue);
                }
            }
            ((), active.ways, f.bindings[slot].label.clone())
        }));
        let mut groups = classes
            .into_iter()
            .map(|g| {
                (
                    Coverage {
                        arrivals: all,
                        on: g.support,
                    },
                    g.names,
                )
            })
            .collect::<Vec<_>>();
        if matches!(groups.as_slice(), [(c, _)] if c.on == all) {
            let loans = charges.values().next().unwrap().len();
            if charges.values().all(|ds| ds.len() == loans) {
                return Readers::Present {
                    holders: groups.pop().unwrap().1,
                    lifetime,
                    loans,
                };
            }
        }
        Readers::Across { groups }
    }

    pub fn collect(f: &Function, t: &Table<'_>) -> Result<Self> {
        let mut q = Self::default();
        // Include rows which pay *nothing* at this date.
        let mut ask = vec![BTreeMap::new(); t.arrivals.len()];
        for (&date, ends) in &t.payments.ends {
            let owners = ends
                .iter()
                .map(|end| t.groups.place(end.owner).slot)
                .collect::<BTreeSet<_>>();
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
            let key = |k: Id| h.shared.loans[&k].owner;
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
                    if let Some(issues) = active.get(&slot).filter(|ids| !ids.is_empty()) {
                        let mut subjects = StillBorrowed::new();
                        for &k in issues {
                            let Action::Borrow { access, .. } = h.events[k].action else {
                                bail!("missing surviving issue")
                            };
                            subjects
                                .entry((h.shared.loans[&k].place(), access.through))
                                .or_default()
                                .push(k);
                        }
                        q.remaining
                            .entry((*date, slot))
                            .or_default()
                            .put(r, subjects)?;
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
            for (&id, across) in h.shared.at_retirement.range(a.first..) {
                let Action::Retire { slot } = h.events[id].action else {
                    bail!("no retirement")
                };
                let at = *t.structure.closing.get(&slot).context("no closing name")?;
                let issues = retired.remove(&(at, slot, id)).unwrap_or_default();
                q.storage
                    .entry((at, slot))
                    .or_default()
                    .observe(h, f, r, id, issues, across)?;
            }
            ensure!(retired.is_empty(), "unaccounted retirement");
        }
        // Only a payment calls for a storage explanation. Once
        // called for, it must account for all other arrivals too.
        q.storage.retain(|_, r| r.runs.ways != 0);
        for at in q.readers.keys().map(|&(d, _)| d).collect::<BTreeSet<_>>() {
            let before = q.before(f, t, at);
            q.reservations.insert(at, before);
        }
        Ok(q)
    }
}
