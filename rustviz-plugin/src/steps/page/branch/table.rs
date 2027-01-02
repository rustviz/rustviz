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
mod prior;
mod questions;
mod schedule;
mod stops;
mod storage;
mod structure;
#[cfg(test)]
mod tests;
mod view;
mod visits;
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

type Date = usize;

struct Cell {
    position: Position,
    visits: On<Local>,
}

pub(in crate::steps::page) struct Table<'h> {
    arrivals: Vec<Arrival<'h>>,
    earlier: super::Earlier,
    destinations: Vec<Option<usize>>,
    columns: Vec<Cell>,
    // A named destruction belongs to the following write or close.
    // It shares that date even if another row has no such destruction.
    dates: Vec<BTreeMap<Local, Date>>,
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
        let mut table = Self {
            arrivals,
            earlier: super::Earlier::default(),
            destinations: vec![],
            columns,
            dates,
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
        let deliveries = Deliveries::trace(&table)?;
        table.collect_payments(&deliveries)?;
        table.questions = Questions::collect(f, &table)?;
        table.delivery = deliveries.place(file, f, &table)?;
        table.marks = Marks::collect(f, &table)?;
        table.consequences = Consequences::collect(f, &table)?;
        table.packing = Packing::select(&table, f)?;
        table.stops = Stops::collect(&table)?;
        table.schedule = Schedule::collect(&table)?;
        table.labels = Labels::collect(&table, file, f)?;
        Ok(table)
    }

    fn date(&self, row: Row, local: Local) -> Result<Date> {
        self.dates[row.0]
            .get(&local)
            .copied()
            .with_context(|| format!("unpaid occurrence {local:?} on visit {}", row.0))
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

    fn continuing(&self, mut ways: Ways, from: usize, until: usize) -> Ways {
        for (r, dates) in self.dates.iter().enumerate() {
            if dates
                .get(&Local::Break)
                .is_some_and(|d| (from..until).contains(d))
            {
                ways &= !Row(r).bit();
            }
        }
        ways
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
    full: bool,
    empty: bool,
    losses: BTreeMap<(usize, usize), Site>,
    vacant: Ways,
    occurred: Ways,
}

impl States {
    fn add(&mut self, t: &Table<'_>, r: Row, state: State) -> Result<()> {
        match state {
            State::Full(_) => self.full = true,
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
                self.losses.insert(source.token.bounds(), source.token);
                self.vacant |= r.bit();
                self.occurred |= if k < t.arrivals[r.0].first {
                    r.bit()
                } else {
                    t.crossing(t.date(r, Local::Event(k))?)
                };
            }
        }
        Ok(())
    }

    fn moves(&self, arrivals: Ways) -> Option<Movement> {
        if self.losses.is_empty() {
            return None;
        }
        let mut lines: Vec<_> = self.losses.values().map(|s| s.first).collect();
        lines.dedup();
        Some(Movement {
            earlier: false,
            lines,
            occurred: Coverage {
                arrivals,
                on: self.occurred & arrivals,
            },
            vacant: self.vacant,
        })
    }
}
