//! A compressed position is licensed by the whole of its domain.
//! Keep the original dates and footprints. Unpacking a gesture
//! never has to guess when a particular fact became true.
use super::*;
use crate::steps::words::{CallInput, CallInputs};
use history::{Access, BorrowKind, Element, Holder, Input, Origin};
use marks::{Port, Shape};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Direct {
    pub argument: Date,
    pub final_input: Date,
}

#[derive(Default)]
pub(super) struct Packing {
    pub products: BTreeMap<Date, Date>,
    pub chains: BTreeSet<Date>,
    pub returns: BTreeMap<(Date, usize), Direct>,
    pub arguments: BTreeMap<(Date, usize), CallInputs>,
    pub inputs: BTreeMap<Date, CallInput>,
    // Multiple visible returns with the same owner and mode
    // at one position need the line of the issuing borrow.
    pub identify: BTreeSet<(Date, usize)>,
    pub departures: BTreeMap<Date, Vec<Vec<Slot>>>,
    pub stem: Option<Date>,
}

// Keep the complete operand list for evaluation and lifetimes.
// Only the names on the page count from the opening parenthesis.
fn written_input(f: &Function, path: Site, count: usize, index: usize) -> CallInput {
    if !f.dot_calls.contains(&path.start) {
        return CallInput::Number(index + 1);
    }
    match index {
        0 => CallInput::Receiver,
        _ if count == 2 => CallInput::OnlyArgument,
        _ => CallInput::Number(index),
    }
}

impl Table<'_> {
    // Give the issue its position only when the call repeats this
    // direct shared borrow on every visit paying that issue. Decide
    // before making copies for a column, an arrow and an arm's sign.
    fn borrow_input(&self, f: &Function, at: Date) -> Option<CallInput> {
        self.together(at, |_, h, local| {
            let Local::Event(operand) = local else {
                return None;
            };
            let Action::Borrow { source, access, ref field,.. } = h.events[operand].action else {
                return None;
            };
            if access.kind != BorrowKind::Shared {
                return None;
            }
            let call = h.shared.arguments.get(&operand)?.call;
            let Action::Call {
                path,
                ref args,
                format: None,
                ..
            } = h.events[call].action
            else {
                return None;
            };
            let mut same = args.iter().enumerate().filter_map(|(i, a)| {
                let Input::From(k) = *a.address(&h.events) else {
                    return None;
                };
                matches!(h.events[k].action, Action::Borrow {source:p,access:b,field:ref selected,..}
                    if p.subject(selected.as_ref()) == source.subject(field.as_ref()) && b == access)
                .then_some((written_input(f, path, args.len(), i), k))
            });
            let (first, k) = same.next()?;
            if k == operand {
                same.next().map(|_| first)
            } else {
                same.find_map(|(i, k)| (k == operand).then_some(i))
            }
        })
    }

    // Distinguish two returns to one place at this call.
    // Include every argument which carried the loan.
    fn arguments(&self, f: &Function, row: Row, id: Id) -> Option<CallInputs> {
        let h = self.history(row);
        let e = &h.shared.ends[id];
        let Holder::Argument { call, operand } = e.last()?.by else {
            return None;
        };
        let Action::Borrow { source, access, .. } = h.events[e.issue].action else {
            return None;
        };
        let Action::Call {
            path,
            ref args,
            ref format,
            ..
        } = h.events[call].action
        else {
            return None;
        };
        if args.len() < 2
            || access.kind != BorrowKind::Shared
            || (format.is_some() && operand == e.issue)
        {
            return None;
        }
        let mut positions = vec![];
        let mut names = vec![];
        let mut other = false;
        for (pos, input) in args.iter().enumerate() {
            let Input::From(k) = *input.address(&h.events) else {
                continue;
            };
            let Some(w) = h.shared.arguments.get(&k) else {
                continue;
            };
            // Two heads of one result can require the very same
            // predecessor. It still contributes a single position.
            let mut carries = false;
            for i in h.shared.kept(w) {
                if i == e.issue {
                    if carries {
                        continue;
                    }
                    carries = true;
                    if format.is_some() {
                        let Action::Borrow { source, .. } = h.events[k].action else {
                            return None;
                        };
                        let name = &f.bindings[source.slot].label;
                        if !names.contains(name) {
                            names.push(name.clone());
                        }
                    } else {
                        positions.push(written_input(f, path, args.len(), pos));
                    }
                } else if !other && (format.is_none() || i != k) {
                    let Some(&index) = self.payments.until[row.0].get(&i) else {
                        continue; // no local end for a loan returned to the caller
                    };
                    let end = &h.shared.ends[index];
                    other = matches!(end.last().map(|l| l.by),
                        Some(Holder::Argument { operand: arg, call: c }) if c == call && arg == k)
                        && matches!(h.events[i].action, Action::Borrow { source: p, access: a, .. }
                            if p.slot == source.slot && a == access);
                }
            }
        }
        if !other {
            return None;
        }
        if format.is_some() {
            Some(CallInputs::Formatted(names))
        } else {
            Some(CallInputs::Positions(positions))
        }
    }

    fn attach(&self, at: Date) -> Option<Date> {
        let shape = self.marks.ordinary.get(&at)?;
        self.together(at, |r, h, local| {
            let Local::Event(i) = local else { return None };
            match *shape {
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
                    (self.delivery.product_row(r, h, i) == on
                        && self.crossing(last) == self.crossing(at))
                    .then_some(last)
                }
                _ => None,
            }
        })
    }

    // A pair of arrows between calls can share their middle
    // sign only if the arrival and the uninterrupted grant
    // agree throughout the shared operation.
    fn chains(&self) -> BTreeSet<Date> {
        let mut inputs = BTreeMap::<Date, Vec<Date>>::new();
        for (&at, shape) in &self.marks.ordinary {
            if let Shape::Transfer {
                to: Port::Function(j),
                ..
            } = *shape
            {
                inputs.entry(j).or_default().push(at);
            }
        }
        let mut shares = BTreeSet::new();
        for (&middle, provided) in &inputs {
            let [earlier] = provided[..] else {
                continue;
            };
            if self.crossing(earlier) != self.crossing(middle)
                || self.payments.ends.contains_key(&earlier)
                || earlier + 1 != middle
            {
                continue;
            }
            let pair = |at| {
                matches!(self.marks.ordinary.get(&at),
                Some(Shape::Transfer { from: Port::Function(f), to: Port::Function(_), .. }) if *f==at)
            };
            if !pair(earlier) || !pair(middle) {
                continue;
            }
            let clear = self.together(middle, |r, h, k| {
                let Local::Event(current) = k else {
                    return None;
                };
                let &Local::Event(prev) = self.columns[earlier].visits.get(r)? else {
                    return None;
                };
                (prev + 1 == current && h.events[prev].row == h.events[current].row).then_some(())
            });
            if clear.is_some() {
                shares.insert(middle);
            }
        }
        shares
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
        // A field release carries a path and can stop other columns.
        // Keep each complete return beside its own group.
        if [a.owner, b.owner].iter().any(|&s| {
            self.groups
                .families
                .contains_key(&self.groups.place(s).slot)
        }) {
            return None;
        }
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
    pub fn select(t: &Table<'_>, f: &Function) -> Result<Self> {
        let mut p = Self {
            stem: t.stem(),
            chains: t.chains(),
            ..Self::default()
        };
        for &date in t.marks.ordinary.keys() {
            if let Some(input) = t.borrow_input(f, date) {
                p.inputs.insert(date, input);
            }
            if let Some(place) = t.attach(date) {
                p.products.insert(date, place);
            }
        }
        for (&date, ends) in &t.payments.ends {
            let mut groups = BTreeMap::<_, Vec<_>>::new();
            for (rank, end) in ends.iter().enumerate() {
                if let Some(direct) = t.joined(date, end) {
                    ensure!(
                        t.crossing(date) == t.crossing(direct.argument),
                        "direct payment across a choice"
                    );
                    p.returns.insert((date, rank), direct);
                } else if !matches!(end.reason, payments::Reason::Storage(_)) {
                    if let Some(pos) = end.debts.unanimous(|r, &id| t.arguments(f, r, id)) {
                        p.arguments.insert((date, rank), pos);
                    }
                    let mode = end
                        .debts
                        .unanimous(|r, &id| {
                            let h = t.history(r);
                            let Action::Borrow { access, .. } =
                                h.events[h.shared.ends[id].issue].action
                            else {
                                return None;
                            };
                            Some(access)
                        })
                        .context("different modes on one release")?;
                    groups.entry((end.owner, mode)).or_default().push(rank);
                }
            }
            for ranks in groups.values().filter(|g| g.len() > 1) {
                p.identify.extend(ranks.iter().map(|&n| (date, n)));
            }
        }
        for (&date, departing) in &t.structure.closes {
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
