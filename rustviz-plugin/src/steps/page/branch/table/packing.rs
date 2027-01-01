//! A compressed position is licensed by the whole of its domain.
//! Keep the original dates and footprints. Unpacking a gesture
//! never has to guess when a particular fact became true.
use super::*;
use delivery::Use;
use history::{Access, BorrowKind, Element, Holder, Input, Origin};
use marks::{Port, Shape};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Direct {
    pub argument: Date,
    pub final_input: Date,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Attach {
    // Caption on the same argument or consequence on its last dot.
    Input(Date),
    // Forwarded result on the immediately following result.
    Result(Date),
    // Whole on the last contribution.
    Product(Date),
}

#[derive(Default)]
pub(super) struct Packing {
    pub signs: BTreeMap<Date, Attach>,
    pub returns: BTreeMap<(Date, usize), Direct>,
    pub departures: BTreeMap<Date, Vec<Vec<Slot>>>,
    pub stem: Option<Date>,
}

impl Table<'_> {
    fn attach(&self, at: Date) -> Option<Attach> {
        let shape = self.marks.ordinary.get(&at)?;
        self.together(at, |r, h, local| {
            let Local::Event(i) = local else { return None };
            match *shape {
                Shape::At(Port::Function(j)) if at == j => self.sign(r, at, i),
                Shape::At(Port::Binding(_)) if self.delivery.fresh.contains_key(&at) => {
                    let Action::Build { ref fields, .. } = h.events[i].action else {
                        return None;
                    };
                    let (index, field) = fields
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(_, f)| !f.written_constant())?;
                    let (last, on) = match field.element {
                        Element::Produced(k) => {
                            (self.date(r, Local::Event(k)).ok()?, h.events[k].row)
                        }
                        Element::Constant { row, .. } => {
                            (self.date(r, Local::Element(i, index)).ok()?, row)
                        }
                    };
                    (h.events[i].row == on && self.crossing(last) == self.crossing(at))
                        .then_some(Attach::Product(last))
                }
                _ => None,
            }
        })
    }

    // Can a result sign stand on its last argument or the
    // sign for the call immediately consuming this result?
    fn sign(&self, r: Row, at: Date, i: Id) -> Option<Attach> {
        let h = self.history(r);
        let use_of = &self.delivery.consumers[r.0];
        if !matches!(use_of[i], Use::Call(_) | Use::Selected(_)) {
            return None;
        }
        let row = h.events[i].row;
        if i > self.arrivals[r.0].first {
            let prev = self.date(r, Local::Event(i - 1)).ok()?;
            if self.crossing(prev) == self.crossing(at)
                && h.events[i - 1].row == row
                && !self.payments.ends.contains_key(&prev)
                && h.departures().all(|c| c.cut != i)
                && matches!(self.marks.ordinary.get(&prev), Some(Shape::Transfer {
                    from: Port::Binding(_), to: Port::Function(to), ..
                }) if *to == at)
            {
                return Some(Attach::Input(prev));
            }
        }
        let Use::Call(next) = use_of[i] else {
            return None;
        };
        if next != i + 1
            || h.events[next].row != row
            || h.departures().any(|c| c.cut == next)
            || matches!(use_of[next], Use::Build(..))
        {
            return None;
        }
        let dest = self.date(r, Local::Event(next)).ok()?;
        let function = match self.marks.ordinary.get(&dest)? {
            Shape::Transfer {
                from: Port::Function(f),
                ..
            }
            | Shape::At(Port::Function(f)) => *f,
            _ => return None,
        };
        (self.crossing(dest) == self.crossing(at) && function == dest)
            .then_some(Attach::Result(dest))
    }

    fn joined(&self, at: Date, debt: &payments::Expiry) -> Option<Direct> {
        let rows = self.crossing(at);
        if debt.debts.ways != rows {
            return None;
        }
        debt.debts.unanimous(|r, &id| self.same_inputs(r, rows, id))
    }

    fn same_inputs(&self, r: Row, rows: Ways, id: Id) -> Option<Direct> {
        let h = self.history(r);
        let end = &h.shared.ends[id];
        let first = end.issue;
        if first < self.arrivals[r.0].first {
            return None;
        }
        let u = end.last()?;
        let Holder::Argument { operand, call } = u.by else {
            return None;
        };
        let Action::Borrow { access, .. } = h.events[first].action else {
            return None;
        };
        if operand != first
            || u.after <= first
            || (access.kind != BorrowKind::Shared && first + 1 != u.after)
        {
            return None;
        }
        let between = first + 1..=u.after;
        if h.gaps.iter().any(|g| between.contains(&g.cut))
            || h.closes.iter().any(|c| between.contains(&c.cut))
        {
            return None;
        }
        let date = |k| self.date(r, Local::Event(k)).ok();
        let call = date(call)?;
        let row = h.events[u.after].row;
        for k in first..u.after {
            let d = date(k)?;
            let Shape::Transfer {
                from: Port::Binding(_),
                to: Port::Function(j),
                moved: false,
            } = *self.marks.ordinary.get(&d)?
            else {
                return None;
            };
            if self.crossing(d) != rows
                || self.payments.ends.contains_key(&d)
                || h.events[k].row != row
                || j != call
            {
                return None;
            }
        }
        Some(Direct {
            argument: date(first)?,
            final_input: date(u.after - 1)?,
        })
    }

    // Keep the familiar two tips for the single-argument lesson.
    // Both ends must be at one call, on different owners.
    fn stem(&self) -> Option<Date> {
        if self.arrivals.len() != 2 || self.payments.ends.len() != 1 {
            return None;
        }
        let (&date, debts) = self.payments.ends.first_key_value()?;
        let [a, b] = debts.as_slice() else {
            return None;
        };
        if a.owner == b.owner || a.arrows | b.arrows != 3 || a.arrows & b.arrows != 0 {
            return None;
        }
        self.together(date, |r, h, _| {
            let [turn] = &h.turns[..] else { return None };
            let [e] = &h.shared.ends[..] else { return None };
            if self.arrivals[r.0].first != 0 || h.shared.references.len() != 1 {
                return None;
            }
            let Holder::Argument { operand, call } = e.last()?.by else {
                return None;
            };
            let Action::Borrow { source, access, .. } = h.events[e.issue].action else {
                return None;
            };
            let Action::Read {
                source: holder,
                receipt,
                ..
            } = h.events[operand].action
            else {
                return None;
            };
            let Action::Call { path, ref args, .. } = h.events[call].action else {
                return None;
            };
            (args.as_slice() == [Input::From(operand)]
                && access == Access::SHARED
                && source.slot < holder.slot
                && (turn.start..turn.end).contains(&e.issue)
                && e.issue < receipt
                && turn.end <= operand
                && h.shared.references.get(&receipt)?.origin == Origin::Issue(e.issue))
            .then_some((holder, path))
        })
        .map(|_| date)
    }
}

impl Packing {
    pub fn select(t: &Table<'_>) -> Result<Self> {
        let mut p = Self {
            stem: t.stem(),
            ..Self::default()
        };
        for &date in t.marks.ordinary.keys() {
            if let Some(place) = t.attach(date) {
                p.signs.insert(date, place);
            }
        }
        for (&date, ends) in &t.payments.ends {
            for (rank, end) in ends.iter().enumerate() {
                if let Some(direct) = t.joined(date, end) {
                    ensure!(
                        t.crossing(date) == t.crossing(direct.argument),
                        "direct payment across a choice"
                    );
                    p.returns.insert((date, rank), direct);
                }
            }
        }
        for (&date, departing) in &t.marks.closes {
            let mut tracks = vec![];
            let mut group = vec![];
            let mut paid = false;
            for &slot in departing {
                let kills = t.consequences.storage.contains_key(&(date, slot));
                let drop = t.payments.destroyed.contains_key(&(date, slot));
                if kills || (paid && drop) {
                    if !group.is_empty() {
                        tracks.push(std::mem::take(&mut group));
                    }
                    paid = false;
                }
                if kills {
                    tracks.push(vec![slot]);
                } else {
                    group.push(slot);
                    paid |= drop;
                }
            }
            if !group.is_empty() {
                tracks.push(group);
            }
            p.departures.insert(date, tracks);
        }
        Ok(p)
    }
}
