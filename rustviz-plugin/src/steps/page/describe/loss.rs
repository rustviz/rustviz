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
    occurrence: Site,
    issued_part: Option<Site>,
    receiver: Option<Site>,
    field: Option<Site>,
}

impl Obstruction {
    // A conflict cites two accesses, each with its own selector.
    // For activation the method itself dates the loss and the
    // receiver identifies the place.
    pub(in crate::steps::page) fn links(&self, f: &Function) -> Vec<Site> {
        let mut links = vec![f.bindings[self.source.slot].token, self.source.token];
        links.extend(self.issued_part);
        links.push(self.receiver.unwrap_or(self.site));
        links.extend(self.field);
        if self.receiver.is_some() {
            links.push(self.site);
        }
        links
    }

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
            site: self.occurrence.start,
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
        let mut field = None;
        let mut base = None;
        let mut binding = None;
        let mut mark = |i: Id, verb: fn(Option<String>) -> Change| {
            let selected = h.events[i].action.selection().map(|(_, s)| s);
            binding = h.events[i].action.receiver();
            field = selected.map(|s| s.token).or(binding);
            let cause = verb(selected.map(|s| s.spelling.clone()));
            let site = argument(h, i);
            let through = match h.events[i].action {
                Borrow { access, .. } => access.through,
                Read { .. } => false,
                Load { .. } => true,
                _ => unreachable!("access invalidating a reference"),
            };
            // A grouped formatting mark names the end of the call.
            let row = h.events[i].row;
            let cause = if matches!(cause, Change::SharedBorrow(_))
                && binding.is_none()
                && site.first < row
            {
                Change::Formatting(selected.map(|s| s.spelling.clone()))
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
                let end = f.bindings[s].last;
                (Fact::End(s), false, Change::End, end, end.last)
            }
            Loss::Replace(i) | Loss::Update(i) => {
                // The first conflicting event can be the replacing
                // drop. An assembly can intervene but no other store.
                let (token, through, selected) = h.events[i..]
                    .iter()
                    .find_map(|e| match e.action {
                        Write { target, .. } | WriteField { target, .. } => {
                            Some((target.token, false, e.action.destination_field()))
                        }
                        Store { target, .. } => {
                            Some((target.token, true, e.action.destination_field()))
                        }
                        _ => None,
                    })
                    .expect("an installation");
                let verb = if matches!(loss, Loss::Update(_)) {
                    Change::Update
                } else {
                    Change::Assignment
                };
                field = selected.map(|s| s.token);
                let verb = verb(selected.map(|s| s.spelling.clone()));
                // The name identifies the place. The receipt
                // and any replacing drop share the date of the act.
                (Fact::Event(i), through, verb, token, h.events[i].row)
            }
            Loss::Activation(call) => {
                // The reservation still permits an immutable loan.
                // The conflict is at the end of the argument list.
                let (end, after, receiver, through) = h
                    .shared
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
                            && other.slot == source.slot
                            && h.shared.loans[&e.issue].place().overlaps(
                                h.shared.loans[&issue].place(),
                                &f.bindings[source.slot].members,
                            ))
                        .then_some((
                            id,
                            last.after,
                            other.token.first,
                            access.through,
                        ))
                    })
                    .expect("a reservation has one end");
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
                let selected = h.events[h.shared.ends[end].issue].action.selection();
                field = selected.map(|(_, s)| s.token);
                base = selected.map(|(p, _)| p.token);
                (
                    Fact::Release(end),
                    through,
                    Change::Activation {
                        call: name,
                        field: selected.map(|(_, s)| s.spelling.clone()),
                    },
                    site,
                    row,
                )
            }
        };
        Self {
            occurrence: binding.unwrap_or(site),
            issued_part: h.events[issue]
                .action
                .selection()
                .map(|(_, s)| s.token)
                .or(source.receiver),
            receiver: base,
            dot,
            field,
            source,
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
