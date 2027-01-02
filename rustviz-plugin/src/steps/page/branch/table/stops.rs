//! Keep the time of the operation separate from the visible
//! stop paying it. For instance, a supply can be in an arm and
//! its installation just beyond the join. A loss, a destruction
//! and the replacement itself can all belong to the same dot.
use super::*;
use history::{Cause, Input, Loss};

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
    fn collect_row(&mut self, t: &Table<'_>, r: Row, a: Arrival<'_>) -> Result<()> {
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
                | Store {
                    target, ref input, ..
                } => {
                    let supplied = if t.marks.ordinary.contains_key(&at) {
                        at
                    } else if let Some(&date) = t.dates[r.0].get(&Local::Literal(i)) {
                        date
                    } else {
                        let Input::From(k) = *input else {
                            bail!("missing supplier")
                        };
                        date(h.events[k].action.reference_element().unwrap_or(k))?
                    };
                    ensure!(
                        t.marks.ordinary.contains_key(&supplied),
                        "unpaid installation"
                    );
                    let p = Ordinary(supplied);
                    let place = if matches!(e.action, Store { .. }) {
                        through.insert(target.slot, p);
                        Place::Through(target.slot)
                    } else {
                        Place::Binding(target.slot)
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
                    cause: Cause::Replace(s),
                    ..
                } => {
                    let Local::Event(next) =
                        *t.columns[at].visits.get(r).context("missing write")?
                    else {
                        bail!("no following write")
                    };
                    let p = *stop.get(&next).context("unpaid replacement")?;
                    self.drops
                        .entry((p, Place::Binding(s)))
                        .or_default()
                        .put(r, i)?;
                    p
                }
                DropThrough { target, .. } => {
                    let p = *through
                        .get(&target.slot)
                        .context("missing store through pointer")?;
                    self.drops
                        .entry((p, Place::Through(target.slot)))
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
        for (id, b) in loss::obstructions(h) {
            let Some(&at) = t.payments.obstacles.get(&(r, id)) else {
                continue;
            };
            let slot = h.shared.holder_slot(id);
            let p = match b.bridge.map_or(b.cause, Loss::Replace) {
                Loss::Close(s) => Departure(at, s),
                Loss::Activation(call) => {
                    let owner = h.shared.loans[&b.issue].owner;
                    use super::super::Fact;
                    match loss::activation(h, owner, call).0 {
                        Fact::At(_, _, crate::steps::history::Op::Complete) => Ordinary(at),
                        Fact::Release(end) => {
                            let key = t.payments.placement[r.0][&end];
                            ensure!(key.0 == at, "wrong reservation end");
                            match t.packing.returns.get(&key) {
                                Some(d) => Ordinary(d.argument),
                                None => Payment(at, key.1),
                            }
                        }
                        _ => bail!("activation without a date"),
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
            let key = (p, slot);
            if self
                .installs
                .get(&(p, Place::Binding(slot)))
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

    pub fn collect(t: &Table<'_>) -> Result<Self> {
        let mut stops = Self::default();
        for (r, a) in t.rows() {
            stops.collect_row(t, r, a)?;
        }
        Ok(stops)
    }
}
