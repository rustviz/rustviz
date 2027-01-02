//! Which occurrences belong together before any choice of tracks?
//!
//! Use the written operation as the domain. Use a separate sparse
//! column for every varying part, including a consequence of an
//! otherwise unvarying operation. A witness always belongs to one
//! row. Its local number has no meaning on any other row.
// The positions, their supports and the structure phase of
// steps/68-table (835f05ec6). Plan still arranges the transfers.
use super::{history, Action, File, Function, History, Id, Paths, Site, Slot, Ways};
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

mod incidence;
mod position;
mod sequence;
pub(super) use sequence::Sequence;
mod structure;
mod visits;
use incidence::{align, On, Row};
use position::{Local, Operation, Position};
use structure::Structure;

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
    columns: Vec<Cell>,
    // A named destruction belongs to the following write or close.
    // It shares that date even if another row has no such destruction.
    dates: Vec<BTreeMap<Local, Date>>,
    structure: Structure,
}

impl<'h> Table<'h> {
    pub(super) fn ordinary(file: &File, f: &Function, paths: &'h Paths<History>) -> Result<Self> {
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
            columns,
            dates,
            structure: Structure::default(),
        };
        table.structure = Structure::collect(&table)?;
        table.check_entries(f)?;
        table.destructions()?;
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

    // Rows that still have a continuation at a later position on
    // this same arm. A transfer inside a nested choice is ordered
    // before that choice's join, including when nothing was dropped.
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
