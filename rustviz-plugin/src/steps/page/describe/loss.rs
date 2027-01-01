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

// At activation Rust checks the written place. The address
// supplied to the call was already saved by its reservation.
pub(in crate::steps::page) fn activation(h: &History, slot: Slot, call: Id) -> (Fact, Site, bool) {
    let mut check = None;
    for (n, end) in h.shared.ends.iter().enumerate() {
        let Borrow { source, access, .. } = h.events[end.issue].action else {
            continue;
        };
        if source.slot == slot
            && access.kind == BorrowKind::Reserved
            && h.shared.arguments[&end.issue].call == call
        {
            if matches!(end.last().unwrap().by, Holder::Argument { .. }) {
                return (Fact::Release(n), source.token, access.through);
            }
            // A return on the former base would be false. Give
            // the start of the call itself the date instead.
            check = Some((Fact::Event(call - 1), source.token, access.through));
        }
    }
    check.expect("reservation for the activating call")
}

impl Obstruction {
    fn new(file: &File, f: &Function, h: &History, issue: Id, loss: Loss) -> Self {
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
                (Fact::Event(i), through, verb, token, token.first)
            }
            Loss::Activation(call) => {
                let (when, receiver, through) = activation(h, source.slot, call);
                let Call { path: site, .. } = h.events[call].action else {
                    unreachable!()
                };
                let row = h.events[call - 1].row;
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

pub(super) fn losses(file: &File, f: &Function, h: &History) -> BTreeMap<Id, Obstruction> {
    let mut losses: BTreeMap<_, _> = h
        .shared
        .references
        .iter()
        .filter_map(|(&receipt, r)| {
            let loss = r.lost?;
            let issue = r.obstacle().expect("a conflict on a local loan");
            Some((receipt, Obstruction::new(file, f, h, issue, loss)))
        })
        .collect();
    for (&receipt, barrier) in &h.shared.blocked {
        if let history::Holder::Named { .. } = h.shared.enclosed[&receipt].by {
            let mut obstruction = Obstruction::new(file, f, h, barrier.issue, barrier.cause);
            if let Some(id) = barrier.bridge {
                obstruction.dot = Fact::Event(id);
            }
            losses.insert(receipt, obstruction);
        }
    }
    losses
}

pub(in crate::steps::page) fn extension(
    file: &File,
    f: &Function,
    h: &History,
    witness: &history::Interference,
    links: &mut Vec<Site>,
) -> crate::steps::words::Extension {
    let Borrow { source, access, .. } = h.events[witness.issue].action else {
        unreachable!()
    };
    let owner = &f.bindings[source.slot];
    links.extend([owner.token, source.token]);
    let conflict = witness.conflict.map(|(lost, _)| {
        let why = Obstruction::new(file, f, h, witness.issue, lost);
        links.push(why.site);
        (why.cause, why.line)
    });
    crate::steps::words::Extension {
        owner: owner.label.clone(),
        access,
        from: witness.from,
        conflict,
    }
}
