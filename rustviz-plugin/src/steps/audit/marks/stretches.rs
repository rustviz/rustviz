//! Date the operations from measured dots and transfers. A
//! permission sentence cannot satisfy a question in this file.
use super::super::captions::Sentence;
use super::*;
use crate::steps::history::{Action, Mode};
use crate::steps::words::{BorrowKind, Stretch};

pub(super) struct Inside<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    c: &'a Contract,
    slot: Slot,
    revisions: BTreeMap<Px, Id>,
    loans: Vec<(Px, Px, Id)>,
}

impl<'a> Inside<'a> {
    pub(super) fn read(
        f: &'a Function,
        h: &'a Facts<'a>,
        c: &'a Contract,
        geo: &Geometry,
        slot: Slot,
    ) -> Result<Self> {
        let mut revisions = BTreeMap::new();
        let subject = c.places.place(slot);
        let covers = |place: history::Subject| {
            if place.slot != subject.slot {
                return false;
            }
            let (Some(i), Some(j)) = (subject.field, place.field) else {
                return true;
            };
            let fields = &f.bindings[subject.slot].members;
            fields[i]
                .path
                .iter()
                .zip(&fields[j].path)
                .all(|(a, b)| a == b)
        };
        // Replay *all* transitions, even when a move and a new
        // receipt on the same variable share a dot. Read the last
        // in evaluation order at any given height.
        for (i, event) in h.events.iter().enumerate() {
            let place = match &event.action {
                Action::Enter { slot } | Action::Empty { slot } => history::Subject::root(*slot),
                Action::Read {
                    source,
                    field,
                    mode: Mode::Move,
                    ..
                } => source.subject(field.as_ref()),
                Action::Write { target, .. } => history::Subject::root(target.slot),
                Action::WriteField { target, field, .. } => target.subject(Some(field)),
                _ => continue,
            };
            if covers(place) {
                revisions.insert(geo.time(i)?, i);
            }
        }
        // Some assignments can carry the waiting result in an
        // otherwise empty column. Its own supply is a new stop.
        let col = &c.columns[slot];
        if !col.result() {
            for change in &col.changes {
                if change.after == Some(Access::Waiting) {
                    ensure!(
                        matches!(h.events[change.order].action, Action::Save { .. }),
                        "unexplained result"
                    );
                    revisions.insert(geo.time(change.order)?, change.order);
                }
            }
        }
        let mut loans = Vec::new();
        for (i, end) in h.shared.ends.iter().enumerate() {
            let place = h.shared.loans[&end.issue].place();
            if covers(place) {
                let (from, to) = geo.loan(c.places.column(place), i, end)?;
                loans.push((from, to, end.issue));
            }
        }
        Ok(Self {
            h,
            f,
            c,
            slot,
            revisions,
            loans,
        })
    }

    pub(super) fn fact(
        &self,
        grid: &Grid,
        a: Px,
        b: Px,
        invalid: Option<&BTreeMap<Px, Px>>,
    ) -> Result<Sentence> {
        let (h, f, c) = (self.h, self.f, self.c);
        let s = self.slot;
        let col = &c.columns[s];
        let word = |id, what, at| {
            Sentence::at(
                Fact::Between(s, id),
                Claim::Between(col.label.clone(), what),
                at,
            )
        };
        let mut loan = None;
        for &(start, end, issue) in &self.loans {
            if start == end || end <= a || b <= start {
                continue;
            }
            ensure!(
                start <= a && b <= end,
                "loan changes part way through a stroke"
            );
            let Action::Borrow { access, .. } = h.events[issue].action else {
                bail!("missing loan")
            };
            let candidate = (!matches!(access.kind, BorrowKind::Shared), issue);
            loan = Some(loan.map_or(candidate, |other| candidate.max(other)));
        }
        // A temporary can itself be borrowed until the call.
        let borrowed = || -> Result<Sentence> {
            let (_, issue) = loan.context("missing loan")?;
            c.loans_inside
                .get(&issue)
                .cloned()
                .context("unexplained loan")
        };
        let subject = c.places.place(s);
        let root = subject.slot;
        let Some(binding) = f.bindings.get(root) else {
            if loan.is_some() {
                return borrowed();
            }
            if let Some(head) = col.title.first() {
                let waiting = match &head.claim {
                    Claim::ResultColumn { name, keyword, .. }
                    | Claim::FieldColumn { name, keyword } => Some(Stretch::Waiting {
                        name: name.clone(),
                        keyword,
                    }),
                    Claim::StoreColumn { pointer, keyword } => Some(Stretch::WaitingToStore {
                        pointer: pointer.clone(),
                        keyword,
                    }),
                    Claim::TestColumn { call, keyword } => Some(Stretch::Subject {
                        call: call.clone(),
                        keyword,
                    }),
                    _ => None,
                };
                if let Some(role) = waiting {
                    let mut sentence = head.clone();
                    sentence.claim = Claim::Between(col.label.clone(), role);
                    return Ok(sentence);
                }
            }
            let drop = col.changes.last().context("empty temporary")?;
            let i = drop.destruction.context("temporary without drop")?;
            ensure!(
                matches!(
                    h.events[i].action,
                    Action::Drop {
                        cause: history::Cause::Discard,
                        ..
                    }
                ),
                "wrong temporary"
            );
            let token = drop.words[0].sites[0];
            return Ok(word(i, Stretch::Temporary(token.last), token));
        };
        let token = binding.token;
        let before_b = self.revisions.range(..b).next_back().map(|(&y, &i)| (y, i));
        ensure!(
            before_b.is_none_or(|(y, _)| y <= a),
            "value changed under one explanation"
        );
        if f.body.return_end().is_some_and(|row| grid.last(row) <= a)
            && binding.scope == f.body.block
        {
            let close = c.columns[root].changes.last().context("missing close")?;
            ensure!(
                close.words[0].fact == Fact::End(root),
                "wrong closing brace"
            );
            return Ok(Sentence::at(
                Fact::Departure(root),
                Claim::Between(binding.label.clone(), Stretch::Returning),
                token,
            )
            .to(Some(close.words[0].sites[0])));
        }
        if invalid
            .and_then(|spans| spans.range(..=a).next_back())
            .is_some_and(|(_, &next)| a < next)
        {
            return c
                .conflicts
                .get(&before_b.context("loss before receipt")?.1)
                .cloned()
                .context("no conflict at this height");
        }
        if loan.is_some() {
            return borrowed();
        }
        let enclosing = |id, what| {
            Sentence::at(
                Fact::Between(s, id),
                Claim::Between(binding.label.clone(), what),
                token,
            )
        };
        let Some((_, id)) = before_b else {
            // Only a fresh, directly built aggregate has a column
            // before its first installation.
            let (&build, _) = c
                .fresh
                .iter()
                .find(|(_, (_, p))| p.slot == root)
                .context("no value or pending construction")?;
            let Action::Build { ref shape, .. } = h.events[build].action else {
                bail!("no construction")
            };
            return Ok(enclosing(build, Stretch::Building).to(Some(shape.head)));
        };
        let e = &h.events[id];
        let full = || Stretch::Full(col.kind.clone());
        let fact = match e.action {
            Action::Enter { .. } if a < grid.first(f.body.block.first) => {
                enclosing(id, Stretch::Parameter(binding.ty.clone()))
            }
            Action::Enter { .. } => word(id, full(), token),
            Action::Empty { .. } => enclosing(id, Stretch::Empty),
            Action::Save { .. } => {
                let next = col
                    .changes
                    .windows(2)
                    .find(|pair| pair[0].order == id && pair[0].after == Some(Access::Waiting))
                    .context("result has no installation")?;
                let mut install = next[1].words[0].clone();
                let Claim::Install { name, keyword, .. } = install.claim else {
                    bail!("wrong result destination")
                };
                install.claim =
                    Claim::Between(binding.label.clone(), Stretch::Waiting { name, keyword });
                install
            }
            Action::Write { target, .. } | Action::WriteField { target, .. } => {
                let last = h
                    .closes
                    .iter()
                    .flat_map(|c| &c.statements)
                    .filter(|item| (item.start..item.end).contains(&target.token.start))
                    .max_by_key(|item| item.start)
                    .context("assignment outside an item")?
                    .last;
                let complete = match &e.action {
                    Action::WriteField { .. } => {
                        let children = &h.parts.remaining[&id];
                        match subject.field {
                            Some(index) => children.iter().any(|p| p.index == index),
                            None => children.len() == binding.members.len(),
                        }
                    }
                    _ => true,
                };
                let fact = if !complete {
                    Stretch::Partial
                } else if a < grid.first(last) {
                    Stretch::Receiving(col.kind.clone())
                } else {
                    full()
                };
                word(id, fact, token)
                    .to(Some(target.token))
                    .to(e.action.destination_field().map(|s| s.token))
            }
            Action::Read {
                source,
                ref field,
                mode: Mode::Move,
                ..
            } => {
                let key = field
                    .as_ref()
                    .map(|s| s.token)
                    .or(source.receiver.filter(|_| source.arrival.is_some()));
                let ancestor = field.as_ref().is_some_and(|fm| {
                    subject
                        .field
                        .is_none_or(|index| binding.members[index].path.len() < fm.path.len())
                });
                if ancestor {
                    word(id, Stretch::Partial, token)
                        .to(Some(source.token))
                        .to(key)
                } else {
                    let call = match c.transfers.get(&id).map(|t| t.to) {
                        Some(Subject::Call(i)) => Some(&c.calls[&i]),
                        _ => None,
                    };
                    let what = Stretch::Moved {
                        moves: crate::steps::words::Movement::local(source.date().first),
                        call: call.map(|(n, _)| n.clone()),
                    };
                    let (_, moved, _) = c.operand(source, field.as_ref());
                    Sentence::at(Fact::Between(s, id), Claim::Between(moved, what), token)
                        .to(Some(source.token))
                        .to(key)
                        .to(call.map(|&(_, site)| site))
                }
            }
            _ => bail!("not a change of value"),
        };
        Ok(fact)
    }
}
