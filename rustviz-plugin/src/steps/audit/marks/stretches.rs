//! Date the operations from measured dots and transfers. A
//! permission sentence cannot satisfy a question in this file.
use super::super::captions::Sentence;
use super::*;
use crate::steps::history::{Action, Mode};
use crate::steps::words::{BorrowKind, Stretch};

pub(super) struct Inside<'a> {
    body: &'a Member<'a>,
    slot: Slot,
    revisions: BTreeMap<Px, Id>,
    loans: Vec<(Px, Px, Id)>,
}

impl<'a> Inside<'a> {
    pub(super) fn read(body: &'a Member<'a>, geo: &Geometry, slot: Slot) -> Result<Self> {
        let mut revisions = BTreeMap::new();
        // Replay *all* transitions, even when a move and a new
        // receipt on the same variable share a dot. Read the last
        // in evaluation order at any given height.
        for (i, event) in body.visits[0].events.iter().enumerate() {
            let owner = match event.action {
                Action::Enter { slot } | Action::Empty { slot } => slot,
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => source.slot,
                Action::Write { target, .. } => target.slot,
                _ => continue,
            };
            if owner == slot {
                revisions.insert(geo.time(i)?, i);
            }
        }
        let mut loans = Vec::new();
        for (i, end) in body.visits[0].shared.ends.iter().enumerate() {
            if body.visits[0].shared.loans[&end.issue].owner == slot {
                let (from, to) = geo.loan(slot, i, end)?;
                loans.push((from, to, end.issue));
            }
        }
        Ok(Self {
            body,
            slot,
            revisions,
            loans,
        })
    }

    pub(super) fn fact(&self, grid: &Grid, a: Px, b: Px, invalid: Option<Px>) -> Result<Sentence> {
        let (h, f, c) = (&self.body.visits[0], self.body.f, &self.body.contracts[0]);
        let s = self.slot;
        let col = &c.columns[s];
        let word = |id, what, at| {
            Sentence::at(
                Fact::Between(s, id),
                Claim::Between(col.label.clone(), what),
                at,
            )
        };
        let Some(binding) = f.bindings.get(s) else {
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
            let close = col.changes.last().context("missing close")?;
            ensure!(close.words[0].fact == Fact::End(s), "wrong closing brace");
            return Ok(Sentence::at(
                Fact::Departure(s),
                Claim::Between(binding.label.clone(), Stretch::Returning),
                token,
            )
            .to(Some(close.words[0].sites[0])));
        }
        if invalid.is_some_and(|y| y <= a) {
            return c
                .conflicts
                .get(&before_b.context("loss before receipt")?.1)
                .cloned()
                .context("no conflict at this height");
        }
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
        if let Some((_, issue)) = loan {
            return c
                .loans_inside
                .get(&issue)
                .cloned()
                .context("unexplained loan");
        }
        let Some((_, id)) = before_b else {
            // Only a fresh, directly built aggregate has a column
            // before its first installation.
            let (&build, _) = c
                .fresh
                .iter()
                .find(|(_, (_, p))| p.slot == s)
                .context("no value or pending construction")?;
            let Action::Build { ref shape, .. } = h.events[build].action else {
                bail!("no construction")
            };
            return Ok(word(build, Stretch::Building, token).to(Some(shape.head)));
        };
        let e = &h.events[id];
        let full = || Stretch::Full(binding.ty.clone());
        let fact = match e.action {
            Action::Enter { .. } if a < grid.first(f.body.block.first) => {
                word(id, Stretch::Parameter(binding.ty.clone()), token)
            }
            Action::Enter { .. } => word(id, full(), token),
            Action::Empty { .. } => word(id, Stretch::Empty, token),
            Action::Write { target, .. } => {
                let last = h
                    .closes
                    .iter()
                    .flat_map(|c| &c.statements)
                    .filter(|item| (item.start..item.end).contains(&target.token.start))
                    .max_by_key(|item| item.start)
                    .context("assignment outside an item")?
                    .last;
                let fact = if a < grid.first(last) {
                    Stretch::Receiving(binding.ty.clone())
                } else {
                    full()
                };
                word(id, fact, token).to(Some(target.token))
            }
            Action::Read {
                source,
                mode: Mode::Move,
                ..
            } => {
                let call = match c.transfers.get(&id).map(|t| t.to) {
                    Some(Subject::Call(i)) => Some(&c.calls[&i]),
                    _ => None,
                };
                word(
                    id,
                    Stretch::Moved {
                        line: e.row,
                        call: call.map(|(name, _)| name.clone()),
                    },
                    token,
                )
                .to(Some(source.token))
                .to(call.map(|&(_, site)| site))
            }
            _ => bail!("not a change of value"),
        };
        Ok(fact)
    }
}
