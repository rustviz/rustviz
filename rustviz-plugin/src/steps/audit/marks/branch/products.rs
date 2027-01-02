//! Count the occasions on which each terminal member is still
//! present or must be destroyed. Read a shorter name only if its
//! expansion preserves both order and exact support.
use super::*;
use crate::steps::words::{Exit, Fields};
use history::{Action, Cause, State};

struct Ledger<'a> {
    binding: &'a crate::steps::written::Binding,
    all: Ways,
    leaves: BTreeMap<usize, Ways>,
}

impl<'a> Ledger<'a> {
    fn new(f: &'a Function, root: Slot, all: Ways) -> Self {
        let binding = &f.bindings[root];
        let members = &binding.members;
        let mut leaves = BTreeMap::new();
        for (i, field) in members.iter().enumerate() {
            if members
                .get(i + 1)
                .is_none_or(|n| !n.path.starts_with(&field.path))
            {
                leaves.insert(i, 0);
            }
        }
        Self {
            binding,
            all,
            leaves,
        }
    }

    fn observe(&mut self, visit: usize, i: usize) {
        if let Some(count) = self.leaves.get_mut(&i) {
            *count |= 1 << visit;
        }
    }

    fn finish(self) -> Result<Fields> {
        let members = &self.binding.members;
        let mut names = vec![];
        let mut rest = self.leaves.iter().peekable();
        while let Some((&i, &on)) = rest.next() {
            if on == 0 {
                continue;
            }
            let path = &members[i].path;
            // Find the shortest prefix whose expansion has exactly
            // this mask, including every leaf with no payment.
            let chosen = members[..=i]
                .iter()
                .find(|p| {
                    path.starts_with(&p.path)
                        && self
                            .leaves
                            .iter()
                            .all(|(&j, &bits)| !members[j].path.starts_with(&p.path) || bits == on)
                })
                .context("unrepresentable field charge")?;
            names.push((format!("{}.{}", self.binding.label, chosen.name), on));
            while rest
                .next_if(|&(&j, _)| members[j].path.starts_with(&chosen.path))
                .is_some()
            {}
        }
        Ok(Fields {
            arrivals: self.all,
            names,
        })
    }
}

impl family::Dot {
    pub(super) fn costs(&self, f: &Function, visits: &[Visit<'_>], s: Slot) -> Result<Fields> {
        let root = visits[0].c.places.place(s).slot;
        let mut ledger = Ledger::new(f, root, self.ways);
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            let Some(d) = change.destruction else {
                continue;
            };
            let charged = visit
                .history
                .parts
                .drops
                .get(&d)
                .context("missing charged fields")?;
            for p in charged {
                ledger.observe(v, p.index);
            }
        }
        let list = ledger.finish()?;
        let any = list.names.iter().fold(0, |bits, (_, on)| bits | on);
        ensure!(any == self.destroyed, "wrong set of paying visits");
        Ok(list)
    }

    pub(super) fn partial(&self, visits: &[Visit<'_>], s: Slot) -> bool {
        self.changes
            .iter()
            .any(|&(v, _)| matches!(visits[v].history.exit[s], State::Partial(_)))
    }

    pub(super) fn departure(&self, f: &Function, visits: &[Visit<'_>], s: Slot) -> Result<Exit> {
        let mut common = None;
        let mut same = true;
        let mut kept = Ledger::new(f, s, self.ways);
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let w = &visit.c.columns[s].changes[i].words[0];
            let Claim::Leaves(_, _, why) = &w.claim else {
                bail!("not an exit")
            };
            same &= *common.get_or_insert(why) == why;
            for (index, state) in visit.history.parts.exit[&s].iter().enumerate() {
                if matches!(state, State::Full(_)) {
                    kept.observe(v, index);
                }
            }
        }
        if same {
            let why = common.context("no departure")?;
            ensure!(matches!(why, Exit::Parts { .. }), "nonpartial exit");
            return Ok(why.clone());
        }
        let drop = self.destroyed != 0;
        let list = if drop {
            self.costs(f, visits, s)?
        } else {
            kept.finish()?
        };
        Ok(Exit::Fields { list, drop })
    }

    pub(super) fn balance(
        &self,
        f: &Function,
        visits: &[Visit<'_>],
        s: Slot,
        words: Vec<Option<Sentence>>,
    ) -> Result<Option<Sentence>> {
        let Some(first) = words.iter().flatten().next() else {
            return Ok(None);
        };
        if words.iter().all(|w| w.as_ref() == Some(first)) {
            return Ok(Some(first.clone()));
        }
        let root = visits[0].c.places.place(s).slot;
        let mut ledger = Ledger::new(f, root, self.ways);
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            let h = &visit.history;
            let (p, selected) = h.events[change.order]
                .action
                .field_change()
                .context("no date for balance")?;
            ensure!(
                p.slot == root && first.fact == Fact::RemainingAt(selected.token.start),
                "balance of another field"
            );
            for portion in &h.parts.remaining[&change.order] {
                ledger.observe(v, portion.index);
            }
        }
        let mut result = first.clone();
        result.claim = Claim::Balance(ledger.finish()?);
        Ok(Some(result))
    }

    // In addition to the word-by-word reading, establish the
    // occasion of each charge and the order of the two statements.
    pub(super) fn charges(
        &self,
        visits: &[Visit<'_>],
        s: Slot,
        end: bool,
        caption: &Caption,
    ) -> Result<()> {
        let mut charged = 0;
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let c = &visit.c;
            let root = c.places.place(s).slot;
            let h = &visit.history;
            let x = &c.columns[s].changes[i];
            let due = if end {
                ensure!(
                    root == s && x.after.is_none(),
                    "child has an independent exit"
                );
                let mut list = vec![];
                for (i, state) in h.parts.exit[&root].iter().enumerate() {
                    if let State::Full(receipt) = *state {
                        let members = &h.f.bindings[root].members;
                        if members[i].drops()
                            && members
                                .get(i + 1)
                                .is_none_or(|m| m.path.len() <= members[i].path.len())
                        {
                            list.push(history::Portion { index: i, receipt });
                        }
                    }
                }
                ensure!(
                    x.destruction.is_some() == !list.is_empty()
                        && x.destruction
                            .is_none_or(|d| h.parts.drops.get(&d) == Some(&list)),
                    "wrong field list at close"
                );
                Cause::Exit(root)
            } else {
                let e = &h.events[x.order].action;
                match e {
                    Action::Write { target, .. } if target.slot == root && root == s => {
                        Cause::Replace(root)
                    }
                    Action::WriteField { target, field, .. }
                        if target.slot == root
                            && c.places.column(target.subject(Some(field))) == s =>
                    {
                        Cause::Field {
                            slot: root,
                            index: field.index,
                        }
                    }
                    _ => bail!("wrong replacement of a field"),
                }
            };
            if let Some(d) = x.destruction {
                ensure!(
                    d < x.order
                        && matches!(h.events[d].action,Action::Drop {cause,..} if cause==due)
                        && h.parts.drops.get(&d).is_some_and(|list| !list.is_empty()),
                    "wrong occasion of a field drop"
                );
                charged |= 1 << v;
            }
        }
        let head = caption
            .items
            .first()
            .context("missing field statement")?
            .fact;
        ensure!(
            charged == self.destroyed
                && if end {
                    head == Fact::End(s)
                } else {
                    matches!(head, Fact::Prior(_)) && caption.items.len() > 1
                },
            "wrong order of field destruction"
        );
        Ok(())
    }
}
