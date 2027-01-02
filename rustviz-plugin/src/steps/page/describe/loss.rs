//! One explanation per installed reference on this visit. A conflict
//! can occur on another column. The later access supplies the place,
//! the change of shape and its date, even for questions after a join.
use super::*;
use crate::steps::words::{Act, Relative};
use history::Loss;

#[derive(Clone)]
pub(in crate::steps::page) struct Obstruction {
    pub dot: Fact,
    pub source: Place,
    pub through: bool,
    pub cause: Change,
    pub site: Site,
    pub line: usize,
}

// At activation Rust checks the written place. The address
// supplied to the call was already saved by its reservation.
pub(in crate::steps::page) fn activation(h: &History, slot: Slot, call: Id) -> (Fact, Site, bool) {
    let mut check = None;
    for (&issue, waiting) in &h.shared.arguments {
        let Borrow { source, access, .. } = h.events[issue].action else {
            continue;
        };
        if waiting.call != call || source.slot != slot || access.kind != BorrowKind::Reserved {
            continue;
        }
        if let Some(n) = h.shared.ends.iter().position(|end| {
            end.issue == issue
                && matches!(end.last().map(|u|u.by), Some(Holder::Argument{call:c,..}) if c==call)
        }) {
            return (Fact::Release(n), source.token, access.through);
        }
        // A return on the former base would be false. Give
        // the start of the call itself the date instead.
        let Call { path, .. } = h.events[call].action else {
            unreachable!("missing activation")
        };
        check = Some((
            Fact::At(path.start, path.end, history::Op::Complete),
            source.token,
            access.through,
        ));
    }
    check.expect("reservation for the activating call")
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
            site: self.site.start,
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
        let Borrow { source, .. } = h.events[issue].action else {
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
                let end = last_byte(f.bindings[s].scope);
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
                let (when, receiver, through) = activation(h, source.slot, call);
                let Call { path: site, .. } = h.events[call].action else {
                    unreachable!()
                };
                let row = demand(f, h, call - 1).end;
                let cause = if through && f.bindings[source.slot].mutable {
                    Change::Checked(path(file, site, f))
                } else {
                    let start = if through || !h.turns.is_empty() {
                        receiver.first.min(site.first)
                    } else {
                        site.first
                    };
                    Change::Activation((start < row).then(|| path(file, site, f)))
                };
                (when, through, cause, site, row)
            }
        };
        Self {
            dot,
            source,
            through,
            cause,
            site,
            line,
        }
    }
}

// One obligation per installed value. A blocked product can
// also be a pointer, e.g. a reference copied out of a list.
pub(in crate::steps::page) fn obstruction(h: &History, receipt: Id) -> Option<history::Barrier> {
    if let Some(&b) = h.shared.blocked.get(&receipt) {
        return matches!(h.shared.enclosed[&receipt].by, Holder::Named { .. }).then_some(b);
    }
    let r = h.shared.references.get(&receipt)?;
    Some(history::Barrier {
        issue: r.obstacle()?,
        cause: r.lost?,
        bridge: None,
    })
}

pub(in crate::steps::page) fn obstructions(
    h: &History,
) -> impl Iterator<Item = (Id, history::Barrier)> + '_ {
    h.shared
        .references
        .keys()
        .chain(
            h.shared
                .blocked
                .keys()
                .filter(|k| !h.shared.references.contains_key(*k)),
        )
        .filter_map(|&id| Some((id, obstruction(h, id)?)))
}

pub(super) fn losses(file: &File, f: &Function, h: &History) -> BTreeMap<Id, Obstruction> {
    obstructions(h)
        .map(|(id, b)| {
            let mut loss = Obstruction::new(file, f, h, b.issue, b.cause);
            if let Some(at) = b.bridge {
                loss.dot = Fact::Event(at);
            }
            (id, loss)
        })
        .collect()
}
