//! Count the occasions on which each terminal member is still
//! present or must be destroyed. Read a shorter name only if its
//! expansion preserves both order and exact support.
use super::*;
use crate::steps::words::{Disposals, Exit, Fields};
use history::{Action, Cause, State};
use history::{Family as _, Payment};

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

    fn finish(self, target: &[usize]) -> Result<Fields> {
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
                    p.transfer.is_some()
                        && p.path.starts_with(target)
                        && path.starts_with(&p.path)
                        && self
                            .leaves
                            .iter()
                            .all(|(&j, &bits)| !members[j].path.starts_with(&p.path) || bits == on)
                })
                .context("unrepresentable field charge")?;
            names.push((
                crate::steps::audit::part(&self.binding.label, &chosen.name),
                on,
            ));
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
    // Each eligible private answer must occur in exactly one list
    // or in the empty class. Keep the latter independently of the
    // written ways with no destruction.
    pub(super) fn variants(
        &self,
        visits: &[Visit<'_>],
        s: Slot,
        end: bool,
    ) -> Result<Option<Disposals>> {
        let mut lists = Vec::<(Vec<String>, u64)>::new();
        let mut index = BTreeMap::new();
        let mut empty = 0;
        let mut any = 0;
        let mut refined = false;
        for &(v, i) in &self.changes {
            let h = &visits[v].history;
            let Some(b) = h.f.bindings.get(s).filter(|b| b.owned().sum()) else {
                return Ok(None);
            };
            let change = &visits[v].c.columns[s].changes[i];
            let mut rows = vec![];
            let mut closed = None;
            if let Some(k) = change.destruction {
                let Action::Drop { cause, value } = h.events[k].action else {
                    bail!("wrong enum action")
                };
                ensure!(
                    k < change.order
                        && cause
                            == if end {
                                Cause::Exit(s)
                            } else {
                                Cause::Replace(s)
                            },
                    "wrong enum destruction date"
                );
                closed = Some(value);
            }
            let receipt = if end {
                match h.exit[s] {
                    State::Partial(k) | State::Full(k) => Some(k),
                    _ => None,
                }
            } else {
                closed
            };
            let whole = || vec![format!("the whole value of {}", b.label)];
            let label = |j: usize| crate::steps::audit::part(&b.label, &b.members[j].name);
            if let Some(cost) = receipt.and_then(|k| h.parts.ladders.get(&k)) {
                refined = true;
                for p in cost.0.values() {
                    let names = match p {
                        Payment::Fields(bill) => bill.iter().copied().map(label).collect(),
                        Payment::Whole => whole(),
                    };
                    rows.push(names);
                }
            } else if end && matches!(h.exit[s], State::Partial(_)) {
                refined = true;
                let mut bill = vec![];
                for j in 0..b.members.len() {
                    if b.members.unit(None, j) && matches!(h.parts.exit[&s][j], State::Full(_)) {
                        bill.push(label(j));
                    }
                }
                rows.push(bill);
            } else if change.destruction.is_some() {
                if let Some(Claim::ReplacedParts(partial)) = change
                    .words
                    .iter()
                    .map(|w| &w.claim)
                    .find(|c| matches!(c, Claim::ReplacedParts(_)))
                {
                    refined = true;
                    rows.push(partial.clone());
                } else {
                    rows.push(whole());
                }
            } else {
                rows.push(vec![])
            }
            let bit = 1 << v;
            for names in rows {
                if names.is_empty() {
                    empty |= bit;
                } else {
                    any |= bit;
                    let j = *index.entry(names.clone()).or_insert_with(|| {
                        lists.push((names, 0));
                        lists.len() - 1
                    });
                    lists[j].1 |= bit;
                }
            }
        }
        ensure!(
            any == self.destroyed && any | empty == self.ways,
            "different private payment support"
        );
        Ok(refined.then_some(Disposals { lists, empty }))
    }

    pub(super) fn field_charges(
        &self,
        f: &Function,
        visits: &[Visit<'_>],
        s: Slot,
    ) -> Result<bool> {
        let mut seen = None;
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let k = visit.c.columns[s].changes[i].order;
            let field = visit
                .c
                .places
                .field_charges(f, &visit.history.events[k].action)
                .context("no replacement")?;
            ensure!(
                *seen.get_or_insert(field) == field,
                "different replacement accounts"
            );
        }
        seen.context("missing charges")
    }

    pub(super) fn costs(&self, f: &Function, visits: &[Visit<'_>], s: Slot) -> Result<Fields> {
        let root = visits[0].c.places.place(s).slot;
        let mut ledger = Ledger::new(f, root, self.ways);
        let mut target = None;
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            // Read the written destination even on the arrivals
            // on which no old contents require a drop.
            let at: &[usize] = if change.after.is_none() {
                &[]
            } else {
                match &visit.history.events[change.order].action {
                    Action::WriteField { field, .. } => &f.bindings[root].members[field.index].path,
                    Action::Write { .. } => &[],
                    _ => bail!("wrong product write"),
                }
            };
            ensure!(
                *target.get_or_insert(at) == at,
                "different replacement paths"
            );
            let Some(d) = change.destruction else {
                continue;
            };
            let charged = visit
                .history
                .parts
                .drops
                .get(&d)
                .context("missing charged fields")?;
            // Expand a paid prefix to compare names. The verified
            // field list still contains the destructor just once.
            let members = &f.bindings[root].members;
            for p in charged {
                for (&j, support) in ledger.leaves.range_mut(p.index..) {
                    if !members[j].path.starts_with(&members[p.index].path) {
                        break;
                    }
                    ensure!(*support & (1 << v) == 0, "overlapping payments");
                    *support |= 1 << v;
                }
            }
        }
        let list = ledger.finish(target.context("no product visit")?)?;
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
            kept.finish(&[])?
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
        result.claim = Claim::Balance(ledger.finish(&[])?);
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
                        if members.unit(None, i) {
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
