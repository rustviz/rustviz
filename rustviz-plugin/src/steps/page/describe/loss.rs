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
                let Call { path: site, .. } = h.events[call].action else {
                    unreachable!()
                };
                let row = h.events[after].row;
                // For a direct call, name the method when the
                // activation is later than the method token itself.
                let start = if through || !h.turns.is_empty() {
                    receiver.min(site.first)
                } else {
                    site.first
                };
                let name = (start < row).then(|| path(file, site, f));
                (
                    Fact::Release(end),
                    through,
                    Change::Activation(name),
                    site,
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

pub(super) fn losses(file: &File, f: &Function, h: &History) -> Vec<Option<Obstruction>> {
    // The membership rule permits only one installation per reference.
    let mut slots = vec![None; f.bindings.len()];
    for r in h.shared.references.values() {
        if let Some(loss) = r.lost {
            slots[r.slot] = Some(Obstruction::new(
                file,
                f,
                h,
                r.obstacle().expect("a conflict on a local loan"),
                loss,
            ));
        }
    }
    slots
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
