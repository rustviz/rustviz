//! Keep the time of the operation separate from the visible
//! stop paying it. For instance, a supply can be in an arm and
//! its installation just beyond the join. A loss, a destruction
//! and the replacement itself can all belong to the same dot.
use super::*;
use history::{BorrowKind, Cause, Holder, Input, Loss};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Stop {
    Ordinary(Date),
    Payment(Date, usize),
    Departure(Date, Slot),
}

// The pointer's column can receive a new reference or bear
// the star of a change to its referent. Only the former
// replaces the pointer's own receipt.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Place {
    Binding(Slot),
    Through(Slot),
}

#[derive(Default)]
pub(super) struct Stops {
    pub paid: Vec<BTreeMap<Id, Stop>>,
    // When an installation might first destroy an old value,
    // distinguish a move from a never-initialized destination.
    pub previous: BTreeMap<(Stop, Slot), On<Id>>,
    pub installs: BTreeMap<(Stop, Place), On<Id>>,
    pub drops: BTreeMap<(Stop, Place), On<Id>>,
    pub lost: BTreeMap<(Stop, Slot), On<Vec<Id>>>,
    // The loss is real even when there is no outgoing stroke of
    // that receipt. The receiving dot already gives its successor.
    pub covered: BTreeMap<(Stop, Slot), On<Id>>,
}

impl Stops {
    fn collect_row(&mut self, f: &Function, t: &Table<'_>, r: Row, a: Arrival<'_>) -> Result<()> {
        use Action::*;
        use Stop::*;
        let h = a.history;
        let date = |k| t.date(r, Local::Event(k));
        let mut stop = BTreeMap::new();
        let mut through = BTreeMap::new();
        for (i, e) in h.events.iter().enumerate().skip(a.first).rev() {
            let at = date(i)?;
            let now = match e.action {
                Write {
                    target, ref input, ..
                }
                | WriteField {
                    target, ref input, ..
                }
                | Store {
                    target, ref input, ..
                } => {
                    let col = t
                        .groups
                        .column(target.subject(e.action.destination_field()));
                    let supplied = if t.marks.ordinary.contains_key(&at) {
                        at
                    } else if let Some(&date) = t.dates[r.0].get(&Local::Literal(i)) {
                        date
                    } else {
                        let Input::From(k) = *input else {
                            bail!("missing supplier")
                        };
                        date(k)?
                    };
                    ensure!(
                        t.marks.ordinary.contains_key(&supplied),
                        "unpaid installation"
                    );
                    let p = Ordinary(supplied);
                    let place = if matches!(e.action, Store { .. }) {
                        through.insert(col, p);
                        Place::Through(col)
                    } else {
                        Place::Binding(col)
                    };
                    self.installs.entry((p, place)).or_default().put(r, i)?;
                    p
                }
                Drop {
                    cause: Cause::Exit(s),
                    ..
                } => {
                    let p = Departure(at, s);
                    self.drops
                        .entry((p, Place::Binding(s)))
                        .or_default()
                        .put(r, i)?;
                    p
                }
                Drop {
                    cause: Cause::Replace(s) | Cause::Field { slot: s, .. },
                    ..
                } => {
                    let Local::Event(next) =
                        *t.columns[at].visits.get(r).context("missing write")?
                    else {
                        bail!("no following write")
                    };
                    let p = *stop.get(&next).context("unpaid replacement")?;
                    let s = match e.action {
                        Drop {
                            cause: Cause::Field { index, .. },
                            ..
                        } => t.groups.column(history::Subject::member(s, index)),
                        _ => s,
                    };
                    self.drops
                        .entry((p, Place::Binding(s)))
                        .or_default()
                        .put(r, i)?;
                    p
                }
                DropThrough {
                    target, ref field, ..
                } => {
                    let col = t.groups.column(target.subject(field.as_ref()));
                    let p = *through.get(&col).context("missing store through pointer")?;
                    self.drops
                        .entry((p, Place::Through(col)))
                        .or_default()
                        .put(r, i)?;
                    p
                }
                _ if t.marks.ordinary.contains_key(&at) => Ordinary(at),
                _ => continue,
            };
            stop.insert(i, now);
        }
        let mut changes = BTreeMap::<_, Vec<_>>::new();
        for (&id, x) in &h.shared.references {
            if t.pointers.contains(&x.slot) {
                continue;
            }
            let Some(&at) = t.payments.obstacles.get(&(r, id)) else {
                continue;
            };
            let p = match x.lost.context("missing obstruction")? {
                Loss::Close(s) => Departure(at, s),
                Loss::Activation(call) => {
                    let issue = x.obstacle().context("missing reservation conflict")?;
                    let conflict = h.shared.loans[&issue].place();
                    let reservation = |e: &payments::Expiry| {
                        let Some(&k) = e.debts.get(r) else {
                            return false;
                        };
                        let end = &h.shared.ends[k];
                        let Some(u) = end.last() else { return false };
                        let Holder::Argument { call: owner, .. } = u.by else {
                            return false;
                        };
                        let Borrow { access, .. } = h.events[end.issue].action else {
                            return false;
                        };
                        h.shared.loans[&end.issue]
                            .place()
                            .overlaps(conflict, &f.bindings[conflict.slot].members)
                            && owner == call
                            && access.kind == BorrowKind::Reserved
                    };
                    let n = t.payments.ends[&at]
                        .iter()
                        .position(reservation)
                        .context("missing activation stop")?;
                    match t.packing.returns.get(&(at, n)) {
                        Some(d) => Ordinary(d.argument),
                        None => Payment(at, n),
                    }
                }
                Loss::Read(k)
                | Loss::Move(k)
                | Loss::Borrow(k)
                | Loss::SharedBorrow(k)
                | Loss::Replace(k)
                | Loss::Update(k)
                | Loss::Reservation(k) => *stop.get(&k).context("missing stop for a cost")?,
            };
            let key = (p, x.slot);
            if self
                .installs
                .get(&(p, Place::Binding(x.slot)))
                .and_then(|o| o.get(r))
                .is_some_and(|&new| id < new)
            {
                self.covered.entry(key).or_default().put(r, id)?;
            } else {
                changes.entry(key).or_default().push(id);
            }
        }
        for (key, receipts) in changes {
            self.lost.entry(key).or_default().put(r, receipts)?;
        }
        let mut earlier = BTreeMap::new();
        for (k, e) in h.events.iter().enumerate() {
            match e.action {
                Enter { slot } => {
                    earlier.insert(slot, k);
                }
                Write { target, .. } => {
                    if let Some(prior) = earlier.insert(target.slot, k) {
                        if k >= a.first {
                            self.previous
                                .entry((stop[&k], target.slot))
                                .or_default()
                                .put(r, prior)?;
                        }
                    }
                }
                _ => {}
            }
        }
        self.paid.push(stop);
        Ok(())
    }

    pub fn collect(f: &Function, t: &Table<'_>) -> Result<Self> {
        let mut stops = Self::default();
        for (r, a) in t.rows() {
            stops.collect_row(f, t, r, a)?;
        }
        Ok(stops)
    }
}
