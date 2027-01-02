//! Which occurrences belong together before any choice of tracks?
//!
//! Use the written operation as the domain. Use a separate sparse
//! column for every varying part, including a consequence of an
//! otherwise unvarying operation. A witness always belongs to one
//! row. Its local number has no meaning on any other row.
use super::{history, order, Action, File, Function, History, Id, Paths, Site, Slot, Ways};
use crate::steps::words::{Coverage, Movement};
use anyhow::{bail, ensure, Context, Result};
use history::State;
use std::collections::{BTreeMap, BTreeSet};

mod addressed;
mod consequences;
mod delivery;
mod gaps;
mod incidence;
mod labels;
mod marks;
mod packing;
mod paint;
mod payments;
mod position;
mod questions;
mod schedule;
mod stops;
mod storage;
mod structure;
#[cfg(test)]
mod tests;
mod view;
pub(in crate::steps::page) use addressed::Addressed;
use consequences::Consequences;
use delivery::Deliveries;
use incidence::{align, conjoin, On, Row};
pub(super) use labels::Labels;
use marks::Marks;
use packing::Packing;
use payments::Payments;
use position::{Local, Operation, Position};
use questions::Questions;
use schedule::Schedule;
use stops::Stops;
use structure::Structure;
pub(in crate::steps::page) use view::{Item, View};

/// A leaf of an entry. Prefix receipts are available as witnesses
/// but incur no new events. Control incidences between pieces are
/// supplied by their caller, never by extending a predecessor mask.
#[derive(Clone, Copy)]
pub(super) struct Arrival<'h> {
    pub entry: usize,
    pub history: &'h History,
    pub first: Id,
}

use super::describe::{loan_name, narrower};

type Date = usize;

struct Cell {
    position: Position,
    visits: On<Local>,
}

pub(in crate::steps::page) struct Table<'h> {
    arrivals: Vec<Arrival<'h>>,
    columns: Vec<Cell>,
    // A named destruction belongs to the following write or close.
    // It shares that date even if another row has no such destruction.
    dates: Vec<BTreeMap<Local, Date>>,
    pointers: BTreeSet<Slot>,
    addresses: Vec<BTreeMap<Id, Addressed>>,
    payments: Payments,
    questions: Questions<'h>,
    delivery: Deliveries,
    marks: Marks,
    consequences: Consequences,
    packing: Packing,
    structure: Structure,
    stops: Stops,
    schedule: Schedule,
    labels: Labels,
    groups: crate::steps::groups::Groups,
}

impl<'h> Table<'h> {
    pub(in crate::steps::page) fn view(&self, row: usize) -> View<'_> {
        View {
            table: self,
            row: Row(row),
        }
    }

    pub(in crate::steps::page) fn ordinary(
        file: &File,
        f: &Function,
        paths: &'h Paths<History>,
    ) -> Result<Self> {
        let arrivals = paths
            .iter()
            .map(|p| Arrival {
                entry: 0,
                history: &p.value,
                first: 0,
            })
            .collect();
        let t = Self::new(file, f, arrivals)?;
        t.structure.single_piece(&t)?;
        Ok(t)
    }

    pub(super) fn new(file: &File, f: &Function, arrivals: Vec<Arrival<'h>>) -> Result<Self> {
        ensure!(
            !arrivals.is_empty() && arrivals.len() <= Ways::BITS as usize,
            "wrong row count"
        );
        let mut words = vec![];
        for (v, &a) in arrivals.iter().enumerate() {
            ensure!(
                a.first <= a.history.events.len(),
                "bad starting event for entry {}",
                a.entry
            );
            words.push((Row(v), a.positions(file)?));
        }
        let mut columns = vec![];
        let mut dates = vec![BTreeMap::new(); arrivals.len()];
        for (position, visits) in align(words)? {
            let date = columns.len();
            for (r, &local) in visits.iter() {
                ensure!(
                    dates[r.0].insert(local, date).is_none(),
                    "two positions for one occurrence"
                );
            }
            columns.push(Cell { position, visits });
        }
        let groups = crate::steps::groups::Groups::across(
            f,
            arrivals.iter().map(|a| {
                let h = a.history;
                (h.events.as_slice(), h.gaps.as_slice(), &h.parts)
            }),
        );
        let mut table = Self {
            groups,
            arrivals,
            columns,
            dates,
            pointers: f
                .bindings
                .iter()
                .enumerate()
                .filter_map(|(s, b)| b.test_address().then_some(s))
                .collect(),
            addresses: vec![],
            payments: Payments::default(),
            questions: Questions::default(),
            delivery: Deliveries::default(),
            marks: Marks::default(),
            consequences: Consequences::default(),
            packing: Packing::default(),
            structure: Structure::default(),
            stops: Stops::default(),
            schedule: Schedule::default(),
            labels: Labels::default(),
        };
        table.structure = Structure::collect(&table)?;
        let deliveries = Deliveries::trace(f, &table)?;
        table.addresses = table
            .rows()
            .map(|(r, _)| addressed::charges(f, &table, r, &deliveries.consumers[r.0]))
            .collect::<Result<_>>()?;
        table.collect_payments(&deliveries)?;
        table.questions = Questions::collect(f, &table)?;
        table.delivery = deliveries.place(file, f, &table)?;
        table.marks = Marks::collect(f, &table)?;
        table.consequences = Consequences::collect(f, &table)?;
        table.packing = Packing::select(&table, f)?;
        table.stops = Stops::collect(f, &table)?;
        table.schedule = Schedule::collect(&table)?;
        table.labels = Labels::collect(&table, file, f)?;
        Ok(table)
    }

    fn date(&self, row: Row, local: Local) -> Result<Date> {
        self.dates[row.0]
            .get(&local)
            .copied()
            .context("unpaid occurrence")
    }

    fn rows(&self) -> impl Iterator<Item = (Row, Arrival<'h>)> + '_ {
        self.arrivals
            .iter()
            .copied()
            .enumerate()
            .map(|(v, a)| (Row(v), a))
    }

    /// Only this operation's own rows count. A single objection is
    /// enough to show it or to prevent contraction on a shared track.
    fn crossing(&self, at: Date) -> Ways {
        self.columns[at].visits.ways
    }

    fn history(&self, row: Row) -> &'h History {
        self.arrivals[row.0].history
    }

    fn together<K: Eq>(
        &self,
        at: Date,
        mut proposal: impl FnMut(Row, &History, Local) -> Option<K>,
    ) -> Option<K> {
        self.columns[at]
            .visits
            .unanimous(|r, &k| proposal(r, self.history(r), k))
    }
}

// Explanations are about the last unsupplied loss on each visit.
// An earlier move followed by a refill has no place in this set.
#[derive(Default)]
struct States {
    partial: Ways,
    full: bool,
    empty: bool,
    losses: BTreeMap<(usize, usize), crate::steps::written::Place>,
    vacant: Ways,
    occurred: Ways,
}

impl States {
    fn add(&mut self, t: &Table<'_>, r: Row, state: State) -> Result<()> {
        match state {
            State::Full(_) => self.full = true,
            State::Partial(_) => self.partial |= r.bit(),
            State::Empty => self.empty = true,
            State::Moved(k) => {
                let Action::Read {
                    source,
                    mode: history::Mode::Move,
                    ..
                } = t.history(r).events[k].action
                else {
                    unreachable!()
                };
                self.losses.insert(source.occurrence().bounds(), source);
                self.vacant |= r.bit();
                self.occurred |= t.crossing(t.date(r, Local::Event(k))?);
            }
        }
        Ok(())
    }

    fn links(&self, mut word: crate::steps::page::model::Word) -> crate::steps::page::model::Word {
        for loss in self.losses.values() {
            word = word.also(loss.token);
            if loss.arrival.is_some() {
                word = word.also(loss.occurrence())
            }
        }
        word
    }

    fn moves(&self, arrivals: Ways) -> Option<Movement> {
        if self.losses.is_empty() {
            return None;
        }
        let mut lines: Vec<_> = self.losses.values().map(|s| s.date().first).collect();
        lines.dedup();
        Some(Movement {
            lines,
            occurred: Coverage {
                arrivals,
                on: self.occurred & arrivals,
            },
            vacant: self.vacant,
        })
    }
}
