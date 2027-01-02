//! A reference can bring a first loss through the loop test.
//! The statement paying for it belongs to a preceding word. The
//! support for "already" concerns arrivals with that history.
use super::*;
use crate::steps::words::Change;

impl Table<'_> {
    pub(super) fn past(&self, site: Site, change: &Change) -> Ways {
        let found = |e: &history::Event| {
            use Action::*;
            match (&e.action, change) {
                (
                    Borrow { source, .. },
                    Change::Borrow
                    | Change::SharedBorrow
                    | Change::Formatting
                    | Change::Reservation,
                )
                | (Read { source, .. }, Change::Move | Change::Read)
                | (Load { source, .. }, Change::Read)
                | (
                    Write { target: source, .. } | Store { target: source, .. },
                    Change::Assignment | Change::Update,
                ) => source.token == site,
                (Call { path, .. }, Change::Activation(_)) => *path == site,
                _ => false,
            }
        };
        self.rows()
            .filter(|(_, a)| {
                if *change == Change::End {
                    a.history
                        .piece
                        .as_ref()
                        .is_some_and(|p| p.earlier.iter().any(|e| e.token == site))
                } else {
                    a.history.events[..a.first].iter().any(found)
                }
            })
            .fold(0, |ways, (r, _)| ways | r.bit())
    }
}
