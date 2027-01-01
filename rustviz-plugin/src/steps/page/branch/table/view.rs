//! The local writer can ask about one arrival. It reads the
//! decisions about common marks here, including where a return
//! is paid and which other arrivals owe the same reason.
use super::super::describe::{construction::Mount, Destination};
use super::*;
use crate::steps::words::{BorrowedPlace, NextValue, Remaining};
use delivery::Use;
use stops::Place;

pub(in crate::steps::page) enum Item {
    Event(Id),
    Constant { build: Id, field: usize },
    Release { rank: usize, id: Id },
    Close(usize),
}

#[derive(Clone, Copy)]
pub(in crate::steps::page) struct View<'a> {
    pub(super) table: &'a Table<'a>,
    pub(super) row: Row,
}

impl<'a> View<'a> {
    fn date(self, k: Id) -> Date {
        self.table.dates[self.row.0][&Local::Event(k)]
    }

    fn event(self, at: Date) -> Id {
        let Some(&Local::Event(i)) = self.table.columns[at].visits.get(self.row) else {
            unreachable!()
        };
        i
    }

    pub fn history(self) -> &'a History {
        self.table.history(self.row)
    }

    pub fn names(self) -> &'a Labels {
        &self.table.labels
    }

    pub fn releases(self) -> &'a [Id] {
        &self.table.payments.ordered[self.row.0]
    }

    pub fn until(self) -> &'a BTreeMap<Id, Id> {
        &self.table.payments.until[self.row.0]
    }

    pub fn sending(self, id: Id) -> bool {
        let (at, n) = self.table.payments.placement[self.row.0][&id];
        self.table.payments.ends[&at][n].arrows & self.row.bit() != 0
    }

    pub fn direct(self, id: Id) -> Option<(Id, Id)> {
        let key = self.table.payments.placement[self.row.0].get(&id)?;
        let joined = self.table.packing.returns.get(key)?;
        Some((self.event(joined.argument), self.event(joined.final_input)))
    }

    pub fn readers(self, k: Id) -> Option<crate::steps::words::Readers> {
        let at = self.date(k);
        let q = &self.table.consequences;
        let active = q
            .readers
            .range((at, 0)..=(at, Slot::MAX))
            .any(|(_, o)| o.get(self.row).is_some());
        assert_eq!(
            active,
            self.history().shared.at_reservation.contains_key(&k),
            "different readers"
        );
        q.reservations.get(&at).cloned()
    }

    pub fn continues(self, call: Id) -> bool {
        self.table.packing.chains.contains(&self.date(call))
    }

    pub fn separate(self, id: Id) -> bool {
        self.table.delivery.apart.contains(&self.date(id))
    }

    /// Describe only the marks charged on this row, before contraction.
    /// A brace brings all the expiring names, including the storage
    /// charges deferred to them. Each release keeps its local rank.
    pub fn items(self) -> impl Iterator<Item = Item> + 'a {
        use stops::Stop::*;
        let t = self.table;
        let mut rank = 0;
        t.schedule.parts.iter().filter_map(move |&part| {
            let at = part.at();
            let &local = t.columns[at].visits.get(self.row)?;
            match part {
                Ordinary(_) => Some(match local {
                    Local::Event(k) | Local::Literal(k) => Item::Event(k),
                    Local::Element(build, field) => Item::Constant { build, field },
                    _ => unreachable!("ordinary mark at a boundary"),
                }),
                Departure(d, slot) => {
                    let Local::Close(k) = local else {
                        unreachable!()
                    };
                    (t.structure.closes[&d][0] == slot).then_some(Item::Close(k))
                }
                Payment(d, n) => {
                    let e = &t.payments.ends[&d][n];
                    let &id = e.debts.get(self.row)?;
                    debug_assert_eq!(self.releases()[rank], id);
                    let item = Item::Release { rank, id };
                    rank += 1;
                    (!matches!(e.reason, payments::Reason::Storage(_))).then_some(item)
                }
            }
        })
    }

    pub fn product_on_input(self, id: Id) -> bool {
        self.table.packing.products.contains_key(&self.date(id))
    }

    pub fn objects(self, id: Id) -> impl Iterator<Item = Slot> + 'a {
        self.table.delivery.objects[&self.date(id)].keys().copied()
    }

    pub fn destinations(self) -> Vec<Destination> {
        let labels = self.names();
        self.table.delivery.consumers[self.row.0]
            .iter()
            .map(|&use_of| match use_of {
                Use::Write(i, p) => Destination::Store(i, p),
                Use::Call(i) => Destination::Argument(i),
                Use::Selected(i) => Destination::ChosenArgument(i),
                Use::Build(i, n) => Destination::Field(i, n),
                Use::Save(s) => Destination::Saving(labels.places[&s.0]),
                Use::Test(s) => match labels.tested.get(&s.0) {
                    Some(&place) => Destination::Testing(place),
                    None => Destination::Test,
                },
                Use::Calculation => Destination::Calculation,
                Use::Caller => Destination::Caller,
                Use::Discard(i) => {
                    let (slot, statement) = labels.temps[&self.date(i)];
                    Destination::Temporary { slot, statement }
                }
                Use::Unused => Destination::Unused,
            })
            .collect()
    }

    pub fn mounts(self) -> BTreeMap<Id, Mount> {
        let mut builds = BTreeMap::new();
        for (id, e) in self.history().events.iter().enumerate() {
            if !matches!(e.action, Action::Build { .. }) {
                continue;
            }
            let d = self.date(id);
            let mount = match self.table.labels.products.get(&d) {
                Some(&n) => Mount::Number(n),
                None => {
                    let Use::Write(write, target) = self.table.delivery.consumers[self.row.0][id]
                    else {
                        unreachable!()
                    };
                    Mount::Fresh(write, target)
                }
            };
            builds.insert(id, mount);
        }
        builds
    }

    pub fn replacement(self, write: Id) -> Option<Id> {
        let place = match self.history().events[write].action {
            Action::Store { target, .. } => Place::Through(target.slot),
            Action::Write { target, .. } => Place::Binding(target.slot),
            _ => unreachable!(),
        };
        let at = self.table.stops.paid[self.row.0][&write];
        self.table
            .stops
            .drops
            .get(&(at, place))?
            .get(self.row)
            .copied()
    }

    pub fn exit(self, slot: Slot) -> Option<Id> {
        let &d = self.table.structure.closing.get(&slot)?;
        self.table
            .payments
            .destroyed
            .get(&(d, slot))?
            .get(self.row)
            .copied()
    }

    pub fn covered(self) -> impl Iterator<Item = Id> + 'a {
        self.table
            .stops
            .covered
            .values()
            .filter_map(move |o| o.get(self.row).copied())
    }

    // Storage and the names which survive it share one dot.
    // The number of actual expiries still belongs to this row.
    pub fn storage(
        self,
        f: &Function,
        slot: Slot,
        calls: &BTreeMap<Id, (String, Site)>,
    ) -> Option<super::super::Word> {
        use super::super::{Claim, Fact, Word};
        let d = self.table.structure.closing[&slot];
        let remains = self
            .table
            .consequences
            .storage
            .get(&(d, slot))?
            .get(self.row)?;
        let base = &f.bindings[remains.owner];
        let owner = (!base.ty.is_mutable_reference()).then(|| base.label.clone());
        let held = remains
            .held
            .keys()
            .map(|&s| f.bindings[s].label.clone())
            .collect();
        let waiting = remains
            .pending
            .iter()
            .map(|&date| calls[&self.event(date)].0.clone())
            .collect();
        let claim = Claim::Survives {
            possible: false,
            owners: vec![owner],
            lifetime: remains.held.values().any(|&used| !used),
            held,
            waiting,
        };
        let first = self.until()[remains.issues.first().unwrap()];
        let mut w = Word::new(
            Fact::Storage(first, remains.issues.len()),
            claim,
            base.token,
        );
        for &k in &remains.issues {
            let Action::Borrow { source, .. } = self.history().events[k].action else {
                unreachable!()
            };
            w = w.also(source.token);
        }
        for &s in remains.held.keys() {
            w = w.also(f.bindings[s].token);
        }
        for &date in &remains.pending {
            w = w.also(calls[&self.event(date)].1);
        }
        Some(w)
    }

    pub fn next(self, id: Id, slots: impl Iterator<Item = Slot>) -> (NextValue, Option<Site>) {
        let t = self.table;
        let (at, _) = t.payments.placement[self.row.0][&id];
        let mut site = None;
        let mut count = 0;
        for slot in slots {
            count += 1;
            let later = t.consequences.next[&(at, slot)].unanimous(|r, &next| {
                Some(next.map(|i| {
                    let Action::Write { target, .. } = t.history(r).events[i].action else {
                        unreachable!()
                    };
                    target.token
                }))
            });
            let Some(token) = later else {
                return (NextValue::Varies, None);
            };
            site = site.or(token);
        }
        match site {
            None => (NextValue::None, None),
            Some(token) if count == 1 => (NextValue::On(token.first), Some(token)),
            Some(_) => (NextValue::Varies, None),
        }
    }

    // A local return contributes a qualification only about
    // a restriction which is actually still present on this row.
    // Its certainty is always measured on the whole crossing.
    pub fn remaining(self, id: Id) -> Option<Remaining> {
        let t = self.table;
        let (at, n) = t.payments.placement[self.row.0][&id];
        let slot = t.payments.ends[&at][n].owner;
        let places = &t.consequences.remaining;
        let mut candidates = Vec::new();
        for (through, place) in [
            (false, BorrowedPlace::Binding),
            (true, BorrowedPlace::Referent),
        ] {
            let Some(issues) = places.get(&(at, slot, through)) else {
                continue;
            };
            let Some(ids) = issues.get(self.row) else {
                continue;
            };
            let earliest = ids.iter().map(|k| self.until()[k]).min().unwrap();
            candidates.push((
                earliest,
                Remaining {
                    place,
                    possible: issues.ways != t.crossing(at),
                },
            ));
        }
        candidates
            .into_iter()
            .min_by_key(|(n, _)| *n)
            .map(|(_, r)| r)
    }
}
