//! Incidence of destruction, loss and expiry. The name receiving
//! something, the old occupant and the loans using it can each
//! have a different domain.
use super::*;
use history::{Cause, End, Holder, Input, Loss};
use marks::Port;

#[derive(Default)]
pub(super) struct Payments {
    // A close has one position for each departing name. A
    // replacement necessarily has exactly one destination.
    pub destroyed: BTreeMap<(Date, Slot), On<Id>>,
    // More than one installation of the same reference may
    // cite the same obstacle. Keep every actual receipt.
    pub lost: BTreeMap<(Date, Slot), On<Vec<Id>>>,
    pub ordered: Vec<Vec<Id>>,
    pub placement: Vec<BTreeMap<Id, (Date, usize)>>,
    pub until: Vec<BTreeMap<Id, Id>>,
    pub ends: BTreeMap<Date, Vec<Expiry>>,
    pub active: BTreeMap<(Date, Slot), Ways>,
    pub starts: BTreeSet<Date>,
    pub obstacles: BTreeMap<(Row, Id), Date>,
}

pub(super) struct Expiry {
    pub owner: Port,
    pub debts: On<Id>,
    // Before packing any direct loans into a call.
    pub arrows: Ways,
    pub from: Option<Port>,
    pub reason: Reason,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reason {
    Last(Vec<Slot>),
    Call,
    Unused,
    Element,
    Assembly,
    Tested,
    Storage(Slot),
    Changed(Option<Slot>),
    Input,
}

// The ordering class fixes date, mode, owner and sender role.
// Distinguish facts which could still require different words.
// A continued restriction has a separate support, determined
// after *all* of these payments.
fn reason(h: &History, to: &[delivery::Use], e: &history::LoanEnd) -> Reason {
    let owner = h.shared.loans[&e.issue].owner;
    match &e.point {
        End::Entry { departed, .. } => Reason::Last(departed.iter().map(|d| d.slot).collect()),
        End::Use(u) => match u.by {
            Holder::Named { slot, .. }
            | Holder::Lifetime {
                slot,
                argument: None,
                ..
            } => Reason::Last(vec![slot]),
            Holder::Argument { call, .. }
                if matches!(to[call], delivery::Use::Unused)
                    && h.shared
                        .results
                        .get(&call)
                        .is_some_and(|loans| loans.contains(&e.issue)) =>
            {
                Reason::Unused
            }
            Holder::Argument { .. }
            | Holder::Lifetime {
                argument: Some(_), ..
            } => Reason::Call,
            Holder::Element { .. } => Reason::Element,
            Holder::Tested { .. } => Reason::Tested,
            Holder::Contribution { .. } => Reason::Assembly,
            Holder::Storage { slot, .. } => Reason::Storage(slot),
            Holder::Parameter { .. } => Reason::Input,
            Holder::Result => unreachable!("a return lifetime has no local payment"),
            Holder::Replaced { .. } => {
                Reason::Changed(h.events[e.issue + 1..u.after].iter().find_map(|event| {
                    match event.action {
                        Action::Write {
                            target,
                            input: Input::From(i),
                            ..
                        } if i == e.issue && target.slot != owner => Some(target.slot),
                        _ => None,
                    }
                }))
            }
        },
    }
}

impl Table<'_> {
    // A reason for an end can apply even where the particular
    // name or operand is no longer sending this address.
    fn sender(&self, r: Row, id: Id) -> Result<Option<Port>> {
        let h = self.history(r);
        let e = &h.shared.ends[id];
        Ok(match &e.point {
            End::Entry { departed, .. } => {
                let attached = departed
                    .iter()
                    .all(|d| d.receipt.is_some_and(|k| h.shared.carries(k, e.issue)));
                attached.then(|| Port::Binding(departed[0].slot))
            }
            End::Use(u) => match u.by {
                Holder::Named { slot, .. } => Some(Port::Binding(slot)),
                Holder::Tested { .. } => None,
                Holder::Contribution { build, .. } => {
                    Some(Port::Build(self.date(r, Local::Event(build))?))
                }
                // Every separate end paid by a call or a copy
                // through Index has an issuing sign. Packing may
                // still fold a direct end into the outward arrow.
                Holder::Element { call }
                    if !h
                        .shared
                        .required(&history::Origin::Result(call))
                        .any(|k| k == e.issue) =>
                {
                    None
                }
                Holder::Element { call } | Holder::Argument { call, .. } => {
                    Some(Port::Function(self.date(r, Local::Event(call))?))
                }
                Holder::Lifetime { .. }
                | Holder::Storage { .. }
                | Holder::Replaced { .. }
                | Holder::Result
                | Holder::Parameter { .. } => None,
            },
        })
    }

    // The action giving a loss is also the one to cite in a
    // hypothetical extension. In particular, use the date shared
    // by a replacing drop and its installation, even on visits
    // with no drop. A prefix can precede this part of a table.
    pub(super) fn conflict_date(&self, row: Row, loss: Loss, receipt: Id) -> Result<Option<Date>> {
        let a = self.arrivals[row.0];
        let id = match loss {
            Loss::Close(slot) => {
                let close = self
                    .structure
                    .closing
                    .get(&slot)
                    .copied()
                    .filter(|d| self.columns[*d].visits.get(row).is_some());
                ensure!(
                    close.is_some() || receipt < a.first,
                    "loss at a missing close"
                );
                return Ok(close);
            }
            Loss::Activation(call) => {
                if call < a.first {
                    return Ok(None);
                }
                let id = call.checked_sub(1).context("missing activation")?;
                ensure!(
                    matches!(a.history.events[id].action, Action::Complete {call:k} if k==call),
                    "wrong activation"
                );
                id
            }
            Loss::Read(k)
            | Loss::Borrow(k)
            | Loss::Move(k)
            | Loss::Replace(k)
            | Loss::SharedBorrow(k)
            | Loss::Update(k)
            | Loss::Reservation(k) => k,
        };
        if id < a.first {
            return Ok(None);
        }
        self.date(row, Local::Event(id)).map(Some)
    }

    pub(super) fn collect_payments(&mut self, deliveries: &Deliveries) -> Result<()> {
        let sheets = order::sheets_for(
            self.arrivals.iter().map(|a| (a.history, a.first)),
            |i, _, e| {
                let local = match e.point {
                    End::Entry { turn, .. } => Local::Entrance(turn),
                    End::Use(u) => Local::Event(u.after),
                };
                self.dates[i][&local]
            },
        )?;
        // Extend the local orders separately at each written
        // position. An earlier cost on just one arrival cannot
        // break a tie between unrelated releases at this one.
        let mut batches = BTreeMap::<Date, Vec<_>>::new();
        for (i, sheet) in sheets.iter().enumerate() {
            let row = Row(i);
            let a = self.arrivals[i];
            let h = a.history;
            let closing = |slot: Slot| -> Option<Local> {
                let d = *self.structure.closing.get(&slot)?;
                self.columns[d].visits.get(row).copied()
            };
            self.payments.until.push(
                h.shared
                    .ends
                    .iter()
                    .enumerate()
                    .map(|(id, e)| (e.issue, id))
                    .collect(),
            );
            self.payments.placement.push(BTreeMap::new());
            let mut next = BTreeMap::new();
            for (id, event) in h.events.iter().enumerate().skip(a.first).rev() {
                let (place, slot) = match event.action {
                    Action::Write { target, .. } => {
                        next.insert(target.slot, Local::Event(id));
                        continue;
                    }
                    Action::Drop {
                        cause: Cause::Replace(s),
                        ..
                    } => (*next.get(&s).context("missing installation")?, s),
                    Action::Drop {
                        cause: Cause::Exit(s),
                        ..
                    } => (closing(s).context("missing close")?, s),
                    _ => continue,
                };
                let date = self.date(row, place)?;
                self.dates[i].insert(Local::Event(id), date);
                self.payments
                    .destroyed
                    .entry((date, slot))
                    .or_default()
                    .put(row, id)?;
            }

            for &issue in h.shared.arguments.keys() {
                if let Some(id) = h.activation(issue).filter(|&id| id >= a.first) {
                    let at = self.date(row, Local::Event(id))?;
                    self.payments.starts.insert(at);
                    let slot = h.shared.loans[&issue].owner;
                    *self.payments.active.entry((at, slot)).or_default() |= row.bit();
                }
            }
            let mut losses = BTreeMap::<_, Vec<Id>>::new();
            for (receipt, b) in loss::obstructions(h) {
                let loss = b.bridge.map_or(b.cause, Loss::Replace);
                let Some(at) = self.conflict_date(row, loss, receipt)? else {
                    continue;
                };
                if let Loss::Activation(call) = loss {
                    let owner = h.shared.loans[&b.issue].owner;
                    if matches!(
                        loss::activation(h, owner, call).0,
                        super::super::Fact::At(_, _, crate::steps::history::Op::Complete)
                    ) {
                        self.payments.starts.insert(at);
                    }
                }
                self.payments.obstacles.insert((row, receipt), at);
                losses
                    .entry((at, h.shared.holder_slot(receipt)))
                    .or_default()
                    .push(receipt);
            }
            for (key, receipts) in losses {
                self.payments
                    .lost
                    .entry(key)
                    .or_default()
                    .put(row, receipts)?;
            }
            for group in sheet
                .ordered
                .chunk_by(|&i, &j| sheet.class(i).date == sheet.class(j).date)
            {
                let date = sheet.class(group[0]).date;
                let to = &deliveries.consumers[i];
                let ordered = group
                    .iter()
                    .map(|&id| ((sheet.class(id), reason(h, to, &h.shared.ends[id])), id))
                    .collect();
                batches.entry(date).or_default().push((row, ordered));
            }
        }
        for (date, words) in batches {
            for ((_, reason), debts) in align(words)? {
                let owner = debts
                    .unanimous(|r, &k| {
                        let h = self.history(r);
                        let issue = h.shared.ends[k].issue;
                        Some(match h.events[issue].action {
                            Action::Lend { .. } => {
                                Port::Temporary(self.date(r, Local::Event(issue)).ok()?)
                            }
                            _ => Port::Binding(h.shared.loans[&issue].owner),
                        })
                    })
                    .context("different owners at one payment")?;
                let mut arrows = 0;
                let mut from = None;
                for (r, &id) in debts.iter() {
                    let Some(sender) = self.sender(r, id)? else {
                        continue;
                    };
                    arrows |= r.bit();
                    ensure!(
                        *from.get_or_insert(sender) == sender,
                        "different senders of one return"
                    );
                }
                let group = self.payments.ends.entry(date).or_default();
                for (r, &id) in debts.iter() {
                    ensure!(
                        self.payments.placement[r.0]
                            .insert(id, (date, group.len()))
                            .is_none(),
                        "repeated payment"
                    );
                }
                group.push(Expiry {
                    owner,
                    debts,
                    arrows,
                    from,
                    reason,
                });
            }
        }
        self.payments.ordered = sheets.into_iter().map(|s| s.ordered).collect();
        Ok(())
    }
}
