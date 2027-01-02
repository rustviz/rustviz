//! A reference can bring a first loss through the loop test.
//! The statement paying for it belongs to a preceding word. The
//! support for "already" concerns arrivals with that history.
use super::*;
use crate::steps::words::{BorrowKind, Change, Relative};
use history::Mode;

impl Table<'_> {
    pub(super) fn past(&self, row: Row, site: Site, change: &Change) -> (Ways, Relative) {
        let order = if self
            .history(row)
            .piece
            .as_ref()
            .and_then(|p| p.from)
            .is_some_and(|head| head.start <= site.start)
        {
            Relative::Earlier
        } else {
            Relative::Prelude
        };
        let paid = |h: &History, e: &history::Event| {
            use Action::*;
            match (&e.action, change) {
                (Borrow { source, access, .. }, kind) => {
                    source.token == site
                        && matches!(
                            (access.kind, kind),
                            (BorrowKind::Mutable, Change::Borrow)
                                | (
                                    BorrowKind::Shared,
                                    Change::SharedBorrow | Change::Formatting
                                )
                                | (BorrowKind::Reserved, Change::Reservation)
                        )
                }
                (
                    Read {
                        source,
                        mode: Mode::Move,
                        ..
                    },
                    Change::Move,
                )
                | (
                    Read {
                        source,
                        mode: Mode::Share | Mode::Copy | Mode::Discriminant,
                        ..
                    },
                    Change::Read,
                )
                | (
                    Load {
                        source,
                        implicit: false,
                        ..
                    },
                    Change::Read,
                )
                | (
                    Write { target: source, .. } | Store { target: source, .. },
                    Change::Assignment | Change::Update,
                ) => source.token == site,
                (Complete { call }, Change::Activation(_)) => {
                    matches!(h.events[*call].action, Call { path, .. } if path == site)
                }
                _ => false,
            }
        };
        let visits = self
            .rows()
            .filter(|(_, a)| {
                if *change == Change::End {
                    a.history
                        .piece
                        .as_ref()
                        .is_some_and(|p| p.earlier.iter().any(|e| e.token == site))
                } else {
                    a.history.events[..a.first]
                        .iter()
                        .any(|e| paid(a.history, e))
                }
            })
            .fold(0, |ways, (r, _)| ways | r.bit());
        (visits, order)
    }
}
