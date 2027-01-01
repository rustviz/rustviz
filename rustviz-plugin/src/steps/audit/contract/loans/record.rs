//! Recover the holes by their transfers and the constraints by
//! outstanding issue. The line assertion checks each offered edit
//! separately, on the appropriate child.
use super::*;
use crate::steps::words::{Borrowing, HeldPlace, RecordLine};

impl Loans<'_> {
    pub(super) fn record(
        &self,
        c: &Contract,
        slot: Slot,
        name: String,
        a: &history::Answer,
        due: &BTreeSet<Id>,
        ends: &BTreeMap<Id, &history::LoanEnd>,
        links: &mut Vec<Site>,
    ) -> Result<Line> {
        let (f, h) = (self.f, self.h);
        let b = &f.bindings[slot];
        let mut missing = vec![];
        let mut readable = vec![];
        let mut movable = vec![];
        let mut refill = vec![];
        // A full parent can be unavailable because one of
        // its fields is borrowed mutably. Name only usable siblings.
        if matches!(a.state, State::Partial(_))
            || (!a.fields.is_empty() && a.hidden_by.is_none() && !a.read)
        {
            let (State::Partial(installed) | State::Full(installed)) = a.state else {
                bail!("no parent for a live loan")
            };
            for (index, member) in b.members.iter().enumerate() {
                let child = a.fields.get(index).context("missing answer for child")?;
                let field = format!("{}.{}", b.label, member.name);
                // members() checked the exact supplier of every
                // read. At this break require that supplier to be in
                // the present owner and at this declaration position.
                let supplied = |id: Id| {
                    id == installed
                        || (id > installed
                            && matches!(&h.events[id].action,
                        Action::WriteField{target,field,..} if target.slot==slot && field.index==index))
                };
                match child.state {
                    State::Moved(k) => {
                        let Action::Read {
                            source,
                            field: Some(selection),
                            receipt,
                            mode: Mode::Move,
                        } = &h.events[k].action
                        else {
                            bail!("not a field move")
                        };
                        ensure!(
                            source.slot == slot && selection.index == index && supplied(*receipt),
                            "hole on a different field"
                        );
                        links.extend([source.token, selection.token]);
                        missing.push((field.clone(), h.events[k].row));
                        if child.assign {
                            refill.push(field);
                        }
                    }
                    State::Full(k) if supplied(k) => {
                        if child.read {
                            readable.push(field.clone());
                        }
                        if child.take == Some(true) {
                            movable.push(field);
                        }
                    }
                    _ => bail!("no field receipt"),
                }
            }
            ensure!(
                matches!(a.state, State::Partial(_)) == !missing.is_empty(),
                "wrong field balance"
            );
        }
        let mut loans = vec![];
        for &issue in due {
            let Action::Borrow {
                source,
                field,
                access,
                ..
            } = &h.events[issue].action
            else {
                bail!("missing loan")
            };
            ensure!(
                source.slot == slot && (!access.through || matches!(b.ty, Kind::Mutable(_))),
                "loan of another object"
            );
            links.push(source.token);
            let place = match field {
                Some(field) => {
                    links.push(field.token);
                    let m = b.members.get(field.index).context("no borrowed member")?;
                    ensure!(
                        field.definition == m.definition,
                        "different borrowed member"
                    );
                    format!("{}.{}", b.label, m.name)
                }
                None => b.label.clone(),
            };
            let mut calls = BTreeSet::new();
            let mut holders = vec![];
            let mut indirect = false;
            let mut last = None;
            for d in a.demands.iter().filter(|d| d.issue == issue) {
                let end = h.through_use.get(&d.by).context("undated loan")?;
                last = last.max(Some(*end));
                if access.kind == BorrowKind::Shared && self.indirect_reader(d)? {
                    indirect = true;
                }
                let label = match d.by {
                    Holder::Named { slot, receipt } => {
                        let r = &h.shared.references[&receipt];
                        let Origin::Issue(k) = r.origin else {
                            bail!("missing holder origin")
                        };
                        ensure!(r.slot == slot && self.keeps(k, issue), "missing holder");
                        let v = &f.bindings[slot];
                        links.push(v.token);
                        if access.kind == BorrowKind::Mutable
                            && (k != issue || !matches!(v.ty, Kind::Mutable(_)))
                        {
                            indirect = true;
                        }
                        v.label.clone()
                    }
                    Holder::Argument { operand, call } => {
                        let inputs = h.held.get(&(call, issue)).context("missing argument")?;
                        let site = inputs
                            .iter()
                            .find(|p| p.0 == operand)
                            .context("wrong argument")?
                            .1;
                        let (label, path) = &c.calls[&call];
                        links.extend([site, *path]);
                        if access.kind == BorrowKind::Mutable
                            && (operand != issue
                                || h.shared.forwarded.get(&operand).is_some_and(|items| {
                                    items.iter().any(|p| p.kind == BorrowKind::Shared)
                                }))
                        {
                            indirect = true;
                        }
                        if !calls.insert(call) {
                            continue;
                        }
                        label.clone()
                    }
                    _ => bail!("storage as holder of a record"),
                };
                holders.push(label);
            }
            let end = match ends[&issue].by {
                Holder::Storage { last, .. } => last,
                _ => ends[&issue].after,
            };
            ensure!(last == Some(end), "wrong last use on a field");
            links.push(self.last_token(end)?);
            loans.push(HeldPlace {
                place,
                holders,
                access: Borrowing {
                    kind: access.kind,
                    through: field.is_none() && access.through,
                },
                indirect,
                until: h.events[end].row,
            });
        }
        Ok(Line::Record(Box::new(RecordLine {
            name,
            missing,
            readable,
            movable,
            refill,
            loans,
            hidden: a
                .hidden_by
                .map(|x| (b.spelling.clone(), f.bindings[x].label.clone())),
        })))
    }
}

impl Loans<'_> {
    pub(super) fn field_intervals(
        &self,
        c: &mut Contract,
        i: usize,
        slot: Slot,
        root: &history::Answer,
        due: &BTreeSet<Id>,
        ends: &BTreeMap<Id, &history::LoanEnd>,
    ) -> Result<()> {
        let (f, h) = (self.f, self.h);
        let b = &f.bindings[slot];
        let gap = &h.gaps[i];
        let Some(family) = c.places.families.get(&slot) else {
            return Ok(());
        };
        for &col in &family[1..] {
            let index = c.places.place(col).field.context("missing subject")?;
            let a = &root.fields[index];
            let title = &c.columns[col];
            let name = title.label.clone();
            let sample = c.places.first(col).context("missing mention")?;
            let (owner, field) = h.events[sample]
                .action
                .occurrence()
                .context("invalid mention")?;
            let mut links = vec![owner.token, field.token];
            let hidden = a.hidden_by.map(|x| {
                let other = &f.bindings[x];
                links.push(other.token);
                (b.spelling.clone(), other.label.clone())
            });
            let held: BTreeSet<_> = due
                .iter()
                .copied()
                .filter(|k| h.shared.loans[k].field.is_none_or(|x| x == index))
                .collect();
            ensure!(
                held == a.demands.iter().map(|d| d.issue).collect(),
                "wrong outstanding loans on child"
            );
            let blocked = held.iter().any(|&k| {
                matches!(h.events[k].action,Action::Borrow{access,..}
                if access.kind==BorrowKind::Mutable)
            });
            let lost = match a.state {
                State::Moved(k) => {
                    let Action::Read {
                        source,
                        field,
                        mode: Mode::Move,
                        ..
                    } = &h.events[k].action
                    else {
                        bail!("no transfer of child")
                    };
                    ensure!(
                        source.slot == slot && field.as_ref().is_none_or(|s| s.index == index),
                        "wrong departure"
                    );
                    links.push(source.token);
                    links.extend(field.iter().map(|s| s.token));
                    Some(h.events[k].row)
                }
                State::Full(_) | State::Empty => None,
                State::Partial(_) => bail!("nested field"),
            };
            let line = if !held.is_empty() {
                ensure!(matches!(a.state, State::Full(_)), "loan over a hole");
                self.record(c, slot, name, a, &held, ends, &mut links)?
            } else if matches!(root.state, State::Empty | State::Moved(_)) {
                ensure!(a.state == root.state, "child outliving parent");
                Line::MissingRoot {
                    owner: b.label.clone(),
                    field: name,
                    moved: lost,
                    hidden,
                }
            } else if a.invalid.is_some() {
                ensure!(
                    a.invalid == root.invalid && a.state == root.state,
                    "different pointer obstruction"
                );
                self.invalid(c, gap, a, name, hidden, &mut links)?
            } else if let Some((spelling, by)) = hidden {
                let value = match lost {
                    Some(k) => Hidden::Moved(k),
                    None => Hidden::Full,
                };
                Line::Shadow {
                    name,
                    value,
                    spelling,
                    by,
                }
            } else if let Some(line) = lost {
                Line::Lost { name, line }
            } else {
                Line::Full(name, title.kind.clone())
            };
            let claim = Claim::AtBreak(line, a.permissions(slot, f.parameters));
            let mut word = Sentence::at(Fact::Gap(i, col), claim, b.token);
            for site in links {
                word = word.to(Some(site));
            }
            let state = if a.invalid.is_some() || blocked || !matches!(a.state, State::Full(_)) {
                Access::None
            } else if a.hidden_by.is_some() {
                Access::Hidden
            } else if a.exclusive {
                Access::ReadWrite
            } else {
                Access::Read
            };
            c.columns[col].intervals.push(Interval {
                first: gap.first,
                last: gap.last,
                word,
                state,
            });
        }
        Ok(())
    }
}
