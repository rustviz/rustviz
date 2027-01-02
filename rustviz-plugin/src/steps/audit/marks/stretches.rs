//! Date the operations from measured dots and transfers. A
//! permission sentence cannot satisfy a question in this file.
use super::super::captions::Sentence;
use super::*;
use crate::steps::history::{Action, Mode};
use crate::steps::words::{BorrowKind, Stretch};

pub(super) fn spelling(f: &Function, slot: Slot) -> Result<Sentence> {
    let b = f
        .bindings
        .get(slot)
        .context("anonymous column hidden by a name")?;
    Ok(Sentence::at(
        Fact::Spelling(slot),
        Claim::OtherBinding(b.spelling.clone()),
        b.token,
    ))
}

pub(super) struct Inside<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    c: &'a Contract,
    slot: Slot,
    revisions: BTreeMap<Px, Id>,
    loans: Vec<(Px, Px, Id)>,
    reservations: BTreeMap<Id, (Px, Sentence)>,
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
        // Replay *all* transitions, even when a move and a new
        // receipt on the same variable share a dot. Read the last
        // in evaluation order at any given height.
        for (i, event) in h.events.iter().enumerate() {
            let owner = match event.action {
                Action::Enter { slot } | Action::Empty { slot } => slot,
                Action::Borrow { source, .. } if h.shared.returned == Some(i) => source.slot,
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
            if h.shared.loans[&end.issue].owner == slot {
                let (from, to) = geo.loan(slot, i, end)?;
                loans.push((from, to, end.issue));
            }
        }
        let mut reservations = BTreeMap::new();
        for (issue, _, at) in h.activations().filter(|&(_, s, _)| s == slot) {
            let Action::Borrow { source, access, .. } = h.events[issue].action else {
                bail!("missing reservation")
            };
            let (call, path) = &c.calls[&(at + 1)];
            let claim = Claim::Between(
                col.label.clone(),
                Stretch::Reserved {
                    through: access.through,
                    call: call.clone(),
                    continues: true,
                },
            );
            let word =
                Sentence::at(Fact::Between(slot, issue), claim, source.token).to(Some(*path));
            reservations.insert(issue, (geo.event_height(at)?, word));
        }
        Ok(Self {
            reservations,
            h,
            f,
            c,
            slot,
            revisions,
            loans,
        })
    }

    pub(super) fn spelling(&self) -> Result<Sentence> {
        spelling(self.f, self.slot)
    }

    // Reconstruct the rights expressed by a connector before
    // applying lexical selection. This is independent of the
    // state left by the preceding dot. Do it before shortening
    // a return to a scope sentence or folding alternative visits.
    pub(super) fn fact(
        &self,
        grid: &Grid,
        a: Px,
        b: Px,
        invalid: Option<&BTreeMap<Px, Px>>,
    ) -> Result<(Sentence, Access)> {
        let mut sentence = self.occupant(grid, a, b, invalid)?;
        let Claim::Between(_, what) = &sentence.claim else {
            bail!("missing account of the occupant")
        };
        let f = self.f;
        let s = self.slot;
        let access = match what {
            Stretch::Full(_) | Stretch::Receiving(_) | Stretch::Parameter(_) => {
                if f.bindings
                    .get(s)
                    .context("missing binding for the value")?
                    .mutable
                {
                    Access::ReadWrite
                } else {
                    Access::Read
                }
            }
            Stretch::Empty | Stretch::Moved { .. } | Stretch::Conflict(_) | Stretch::Building => {
                Access::None
            }
            Stretch::ForCaller { mutable: true } => Access::None,
            Stretch::ForCaller { mutable: false } => Access::Read,
            Stretch::Borrow { access, .. } if access.kind == BorrowKind::Mutable => Access::None,
            Stretch::Borrow { .. } | Stretch::Reserved { .. } | Stretch::Temporary(_) => {
                Access::Read
            }
            Stretch::Subject { .. } | Stretch::Waiting { .. } | Stretch::WaitingToStore { .. } => {
                Access::Waiting
            }
            Stretch::Returning => bail!("undated return"),
        };
        if let Some(binding) = f.bindings.get(s) {
            if f.body.return_end().is_some_and(|row| grid.last(row) <= a)
                && binding.scope == f.body.block
            {
                let close = self.c.columns[s].changes.last().context("missing close")?;
                ensure!(close.words[0].fact == Fact::End(s), "wrong closing brace");
                sentence = Sentence::at(
                    Fact::Departure(s),
                    Claim::Between(binding.label.clone(), Stretch::Returning),
                    binding.token,
                )
                .to(Some(close.words[0].sites[0]));
            }
        }
        Ok((sentence, access))
    }

    fn occupant(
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
            if let Some((at, w)) = self.reservations.get(&issue) {
                if b <= *at {
                    return Ok(w.clone());
                }
                ensure!(a >= *at, "activation in the middle of a line");
            }
            c.loans_inside
                .get(&issue)
                .cloned()
                .context("unexplained loan")
        };
        let Some(binding) = f.bindings.get(s) else {
            if loan.is_some() {
                return borrowed();
            }
            if let Some(head) = col.title.first() {
                let waiting = match &head.claim {
                    Claim::ResultColumn { name, keyword, .. } => Some(Stretch::Waiting {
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
            let i = drop.order;
            let owed = match h.events[i].action {
                Action::Drop {
                    cause: history::Cause::Discard,
                    ..
                } => true,
                Action::EndTemporary { dropped, .. } => dropped,
                _ => bail!("wrong temporary"),
            };
            ensure!(
                drop.destruction == owed.then_some(i),
                "wrong destruction at temporary end"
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
            Action::Borrow { source, access, .. } => {
                let mutable = f.result.is_mutable_reference();
                ensure!(
                    h.shared.returned == Some(id)
                        && access.through
                        && access.kind
                            == if mutable {
                                BorrowKind::Mutable
                            } else {
                                BorrowKind::Shared
                            },
                    "wrong reborrow for caller"
                );
                word(id, Stretch::ForCaller { mutable }, source.token)
            }
            Action::Empty { .. } => word(id, Stretch::Empty, token),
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
                        moves: crate::steps::words::Movement::local(source.token.first),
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
