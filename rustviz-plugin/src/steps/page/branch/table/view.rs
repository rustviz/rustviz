//! The local writer can ask about one arrival. It reads the
//! decisions about common marks here, including where a return
//! is paid and which other arrivals owe the same reason.
use super::super::describe::{construction::Mount, Destination};
use super::*;
use crate::steps::words::{Alternative, BorrowedPlace, Coverage, NextValue, Remaining};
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

    // A declaration is entered on exactly the visits owing its
    // lexical close, even when it never receives a value.
    pub fn declared_on(self, slot: Slot) -> Ways {
        self.table.structure.closing[&slot].ways
    }

    pub fn movement(self, id: Id, line: usize) -> Movement {
        let on = if id < self.history().first() {
            self.row.bit()
        } else {
            self.table.crossing(self.date(id))
        };
        Movement {
            earlier: false,
            lines: vec![line],
            occurred: Coverage { arrivals: on, on },
            vacant: on,
        }
    }

    pub fn conflict_visits(
        self,
        receipt: Id,
        site: Site,
        change: &crate::steps::words::Change,
    ) -> (Ways, crate::steps::words::Relative) {
        use crate::steps::words::Relative;
        if self.history().shared.references[&receipt]
            .lost
            .is_some_and(|loss| self.history().earlier_loss(loss, receipt))
        {
            (self.table.past(site, change), Relative::Earlier)
        } else {
            (
                self.table
                    .crossing(self.table.payments.obstacles[&(self.row, receipt)]),
                Relative::Before,
            )
        }
    }

    pub fn names(self) -> &'a Labels {
        &self.table.labels
    }

    pub fn unused(self) -> &'a BTreeMap<Id, super::super::Fact> {
        &self.table.marks.unused[self.row.0]
    }

    pub fn releases(self) -> &'a [Id] {
        &self.table.payments.ordered[self.row.0]
    }

    pub fn until(self) -> &'a BTreeMap<Id, Id> {
        &self.table.payments.until[self.row.0]
    }

    fn expiry(self, id: Id) -> &'a payments::Expiry {
        let (at, n) = self.table.payments.placement[self.row.0][&id];
        &self.table.payments.ends[&at][n]
    }

    pub fn sending(self, id: Id) -> bool {
        self.expiry(id).arrows & self.row.bit() != 0
    }

    pub fn discarded_result(self, id: Id) -> bool {
        matches!(self.expiry(id).reason, payments::Reason::Unused)
    }

    pub fn borrow_input(self, issue: Id) -> Option<crate::steps::words::CallInput> {
        self.table.packing.inputs.get(&self.date(issue)).copied()
    }

    pub fn arguments(self, id: Id) -> Option<crate::steps::words::CallInputs> {
        let key = &self.table.payments.placement[self.row.0][&id];
        self.table.packing.arguments.get(key).cloned()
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
        self.table.delivery.apart.contains_key(&self.date(id))
    }

    pub fn leaves_block(self, id: Id) -> bool {
        self.table.delivery.apart.get(&self.date(id)) == Some(&delivery::Apart::Block)
    }

    pub fn mark_row(self, file: &File, id: Id) -> usize {
        let h = self.history();
        match h.events[id].action {
            Action::Call { .. } | Action::Build { .. } => {
                self.table.delivery.product_row(self.row, h, id)
            }
            _ => delivery::receipt_row(file, h, id),
        }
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

    pub fn objects(self, id: Id) -> impl Iterator<Item = (Slot, Option<Site>)> + 'a {
        self.table.delivery.objects[&self.date(id)]
            .iter()
            .map(|(&(slot, _), address)| (slot, address.call))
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
                Use::Save(s) => Destination::Saving(labels.places[&(s.0, s.1)]),
                Use::Test(s) => match labels.tested.get(&(s.0, s.1)) {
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
        for (id, e) in self
            .history()
            .events
            .iter()
            .enumerate()
            .skip(self.history().first())
        {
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
        let d = self.table.structure.departure(self.row, slot)?;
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
    pub fn storage(self, f: &Function, slot: Slot) -> Option<super::super::Word> {
        let at = self.table.structure.departure(self.row, slot)?;
        let runs = self.table.consequences.storage.get(&(at, slot))?;
        let mut words = runs.words(self.table, f, slot, at, Some(self.row));
        assert!(words.len() <= 1);
        words.pop()
    }

    /// Take the innermost choice with a competing use. A later
    /// appearance on this arm alone doesn't warrant a qualifier.
    pub fn qualifier(
        self,
        id: Id,
        line: usize,
        slots: impl Iterator<Item = Slot>,
    ) -> Option<Alternative> {
        let t = self.table;
        let (at, _) = t.payments.placement[self.row.0][&id];
        let mut leg = t.columns[at].position.leg?;
        let later = slots.fold(0, |v, s| v | t.labels.later(s, line));
        loop {
            let fork = &t.structure.forks[&leg.0];
            let others = t.crossing(fork.split) & !t.crossing(fork.entrances[leg.1]);
            if others & later != 0 {
                let Some(&Local::Split(i)) = t.columns[fork.split].visits.get(self.row) else {
                    unreachable!("split of a containing choice")
                };
                return Some(match self.history().turns[i].fork.arms[0].label {
                    history::Label::Case { .. } => Alternative::Arm,
                    _ => Alternative::Branch,
                });
            }
            leg = t.columns[fork.split].position.leg?;
        }
    }

    pub fn next(
        self,
        file: &File,
        id: Id,
        slots: impl Iterator<Item = Slot>,
    ) -> (NextValue, Vec<Site>) {
        let t = self.table;
        let (at, _) = t.payments.placement[self.row.0][&id];
        let mut site = None;
        let mut count = 0;
        for slot in slots {
            count += 1;
            let later = t.consequences.next[&(at, slot)].unanimous(|r, &next| {
                Some(next.map(|i| {
                    let e = &t.history(r).events[i];
                    let Action::Write { target, rhs, .. } = e.action else {
                        unreachable!()
                    };
                    // The link names the target. The promise concerns
                    // the installation, after the entire operand.
                    (target.token, rhs, e.row)
                }))
            });
            let Some(receipt) = later else {
                return (NextValue::Varies, vec![]);
            };
            site = site.or(receipt);
        }
        match site {
            None => (NextValue::None, vec![]),
            Some((token, rhs, row)) if count == 1 => {
                // Keep the target last, including when this list
                // will be repeated for another visit.
                let mut links = vec![];
                if row != token.last {
                    links.push(file.final_token(rhs));
                }
                links.push(token);
                (NextValue::On(row), links)
            }
            Some(_) => (NextValue::Varies, vec![]),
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
            let earliest = ids
                .iter()
                .map(|k| {
                    if self.history().shared.suspended.contains_key(k) {
                        usize::MAX
                    } else {
                        self.until()[k]
                    }
                })
                .min()
                .unwrap();
            candidates.push((
                earliest,
                Remaining {
                    place,
                    coverage: Coverage {
                        arrivals: t.crossing(at),
                        on: issues.ways,
                    },
                },
            ));
        }
        candidates
            .into_iter()
            .min_by_key(|(n, _)| *n)
            .map(|(_, r)| r)
    }
}
