//! One explanation per installed reference on this visit. A conflict
//! can occur on another column. The later access supplies the place,
//! the change of shape and its date, even for questions after a join.
use super::*;
use history::Loss;

#[derive(Clone)]
pub(super) struct Obstruction {
    pub dot: Fact,
    pub source: Place,
    pub through: bool,
    pub cause: Change,
    pub site: Site,
    pub line: usize,
}

impl Obstruction {
    fn new(body: &Body, f: &Function, h: &History, issue: Id, loss: Loss) -> Self {
        let Borrow { source, .. } = h.events[issue].action else {
            unreachable!()
        };
        let mark = |i: Id, cause| {
            let site = argument(h, i);
            let (through, line) = match h.events[i].action {
                Borrow { access, .. } => (access.through, site.first),
                Read { .. } => (false, h.events[i].row),
                Load { .. } => (true, h.events[i].row),
                _ => unreachable!("access invalidating a reference"),
            };
            (Fact::Event(i), through, cause, site, line)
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
                let dot = match h.events[i].action {
                    Write {
                        target,
                        input: Input::From(k),
                    }
                    | Store {
                        target,
                        input: Input::From(k),
                        ..
                    } if !matches!(h.events[k].action, Save { .. })
                        && !indirect::separate(h, k, i, target) =>
                    {
                        Fact::Event(k)
                    }
                    _ => Fact::Event(i),
                };
                (dot, through, verb, token, token.first)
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
                            && other.slot == source.slot)
                            .then_some((id, last.after, other.token.first, access.through))
                    })
                    .expect("a reservation has one end");
                let (label, site) = &body.calls[&call];
                let row = h.events[after].row;
                // For a direct call, name the method when the
                // activation is later than the method token itself.
                let start = if through || !h.turns.is_empty() {
                    receiver.min(site.first)
                } else {
                    site.first
                };
                let name = (start < row).then(|| label.clone());
                (
                    Fact::Release(end),
                    through,
                    Change::Activation(name),
                    *site,
                    row,
                )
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

pub(super) fn losses(body: &Body, f: &Function, h: &History) -> Vec<BTreeMap<Id, Obstruction>> {
    // A new value in the same column has its own loss, if any.
    let mut slots = vec![BTreeMap::new(); f.bindings.len()];
    for (&receipt, r) in &h.shared.references {
        if let Some(loss) = r.lost {
            let issue = r.obstacle().expect("a conflict on a local loan");
            slots[r.slot].insert(receipt, Obstruction::new(body, f, h, issue, loss));
        }
    }
    for (&receipt, barrier) in &h.shared.blocked {
        if let Holder::Named { slot, .. } = h.shared.enclosed[&receipt].by {
            let mut obstruction = Obstruction::new(body, f, h, barrier.issue, barrier.cause);
            if let Some(id) = barrier.bridge {
                obstruction.dot = match h.events[id].action {
                    Write {
                        target,
                        input: Input::From(k),
                    }
                    | Store {
                        target,
                        input: Input::From(k),
                        ..
                    } if !matches!(h.events[k].action, Save { .. })
                        && !indirect::separate(h, k, id, target) =>
                    {
                        Fact::Event(k)
                    }
                    _ => Fact::Event(id),
                };
            }
            slots[slot].insert(receipt, obstruction);
        }
    }
    slots
}
