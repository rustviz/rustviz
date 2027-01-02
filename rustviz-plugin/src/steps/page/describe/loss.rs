//! One explanation per installed reference on this visit. A conflict
//! can occur on another column. The later access supplies the place,
//! the change of shape and its date, even for questions after a join.
use super::*;
use crate::steps::words::{Act, BorrowedPlace, Relative};
use history::Loss;

#[derive(Clone)]
pub(in crate::steps::page) struct Obstruction {
    pub dot: Fact,
    pub source: Place,
    pub borrowed: BorrowedPlace,
    pub through: bool,
    pub cause: Change,
    pub site: Site,
    pub line: usize,
}

impl Obstruction {
    pub(in crate::steps::page) fn act(
        &self,
        f: &Function,
        visits: branch::Ways,
        order: Relative,
    ) -> Act {
        let owner = &f.bindings[self.source.slot];
        Act {
            owner: owner.label.clone(),
            declaration: owner.token.start,
            through: self.through,
            change: self.cause.clone(),
            site: self.site.bounds(),
            line: self.line,
            visits,
            order,
        }
    }

    pub(in crate::steps::page) fn new(
        file: &File,
        f: &Function,
        h: &History,
        issue: Id,
        loss: Loss,
    ) -> Self {
        let Borrow { source, access, .. } = h.events[issue].action else {
            unreachable!()
        };
        let mark = |i: Id, cause| {
            let site = argument(h, i);
            let through = match h.events[i].action {
                Borrow { access, .. } => access.through,
                Read { .. } => false,
                Load { .. } => true,
                _ => unreachable!("access invalidating a reference"),
            };
            // A grouped formatting mark names the end of the call.
            let row = h.events[i].row;
            let cause = if cause == Change::SharedBorrow && site.first < row {
                Change::Formatting
            } else {
                cause
            };
            (Fact::Event(i), through, cause, site, row)
        };
        let (dot, through, cause, site, line) = match loss {
            Loss::Move(i) => mark(i, Change::Move),
            Loss::Read(i) => mark(i, Change::Read),
            Loss::SharedBorrow(i) => mark(i, Change::SharedBorrow),
            Loss::Borrow(i) => mark(i, Change::Borrow),
            Loss::Reservation(i) => mark(i, Change::Reservation),
            Loss::Close(s) => {
                let end = h.ended_at(s, issue).expect("loss at an actual storage end");
                (Fact::End(s), false, Change::End, end, end.last)
            }
            Loss::Replace(i) | Loss::Update(i) => {
                // The first conflicting event can be the replacing
                // drop. An assembly can intervene but no other store.
                let (token, through) = h.events[i..]
                    .iter()
                    .find_map(|e| match e.action {
                        Write { target, .. } => Some((target.token, false)),
                        Store { target, .. } => Some((target.token, true)),
                        _ => None,
                    })
                    .expect("an installation");
                let verb = if matches!(loss, Loss::Update(_)) {
                    Change::Update
                } else {
                    Change::Assignment
                };
                // The name identifies the place. The receipt
                // and any replacing drop share the date of the act.
                (Fact::Event(i), through, verb, token, h.events[i].row)
            }
            Loss::Activation(call) => {
                // The reservation still permits an immutable loan.
                // The conflict is at the end of the argument list.
                let (at, after, receiver, through) = if call < h.first() {
                    // The activation is a cause carried into this
                    // word. It has no new release in this table.
                    let (at, via) = h
                        .shared
                        .arguments
                        .iter()
                        .find_map(|(&id, w)| {
                            let Borrow {
                                source: other,
                                access,
                                ..
                            } = h.events[id].action
                            else {
                                return None;
                            };
                            (w.call == call
                                && access.kind == BorrowKind::Reserved
                                && other.slot == source.slot)
                                .then_some((other.token.first, access.through))
                        })
                        .expect("reservation on an earlier visit");
                    let complete = call - 1;
                    debug_assert!(
                        matches!(h.events[complete].action, Complete { call: c } if c == call)
                    );
                    (Fact::Event(call), complete, at, via)
                } else {
                    h.shared
                        .ends
                        .iter()
                        .enumerate()
                        .find_map(|(id, e)| {
                            let last = e.last()?;
                            let Holder::Argument { call: c, .. } = last.by else {
                                return None;
                            };
                            let Borrow {
                                access,
                                source: other,
                                ..
                            } = h.events[e.issue].action
                            else {
                                unreachable!()
                            };
                            (call == c
                                && access.kind == BorrowKind::Reserved
                                && other.slot == source.slot)
                                .then_some((
                                    Fact::Release(id),
                                    last.after,
                                    other.token.first,
                                    access.through,
                                ))
                        })
                        .expect("a reservation has one end")
                };
                let Call { path: site, .. } = h.events[call].action else {
                    unreachable!()
                };
                let row = demand(f, h, after).end;
                // For a direct call, name the method when the
                // activation is later than the method token itself.
                let start = if through || !h.turns.is_empty() {
                    receiver.min(site.first)
                } else {
                    site.first
                };
                let name = (start < row).then(|| path(file, site, f));
                (at, through, Change::Activation(name), site, row)
            }
        };
        Self {
            dot,
            source,
            borrowed: if access.through {
                BorrowedPlace::Referent
            } else {
                BorrowedPlace::Binding
            },
            through,
            cause,
            site,
            line,
        }
    }
}

pub(super) fn losses(file: &File, f: &Function, h: &History) -> BTreeMap<Id, Obstruction> {
    h.shared
        .references
        .iter()
        .filter_map(|(&receipt, r)| {
            let loss = r.lost?;
            let issue = r.obstacle().expect("a conflict on a local loan");
            Some((receipt, Obstruction::new(file, f, h, issue, loss)))
        })
        .collect()
}
