//! A family of exits can have different nonempty drop lists, or
//! a field move can leave different balances on its arrivals. Use
//! the coarsest list of paths within the destination with
//! pointwise agreement below each.
use super::*;
use crate::steps::words::{Disposals, Fields};
use history::Family as _;

impl Page<'_, '_> {
    // Keep the whole fallback distinct from a projected payment.
    // Combine equal lists in visit order, then declaration order.
    // “May” has two possible causes here. A visit can skip the
    // destruction, or the private test can still have an empty case.
    pub(super) fn variants(
        &self,
        root: Slot,
        ds: &On<Dot>,
        exit: bool,
    ) -> Result<Option<Disposals>> {
        let Some(b) = self.f.bindings.get(root).filter(|b| b.owned().sum()) else {
            return Ok(None);
        };
        let mut bills = Disposals::default();
        let mut used = false;
        for (r, d) in ds.iter() {
            let h = self.table.history(r);
            let mut row = |names: Vec<String>| {
                if names.is_empty() {
                    bills.empty |= r.bit();
                } else if let Some((_, ways)) = bills.lists.iter_mut().find(|(v, _)| v == &names) {
                    *ways |= r.bit();
                } else {
                    bills.lists.push((names, r.bit()))
                }
            };
            let id = match d.drop.map(|k| &h.events[k].action) {
                Some(Action::Drop { value, .. }) => Some(*value),
                None if exit => match h.exit[root] {
                    State::Full(k) | State::Partial(k) => Some(k),
                    _ => None,
                },
                None => None,
                _ => bail!("wrong variant drop"),
            };
            let whole = || vec![format!("the whole value of {}", b.label)];
            if let Some(cost) = id.and_then(|k| h.parts.ladders.get(&k)) {
                used = true;
                for p in cost.0.values() {
                    match p {
                        history::Payment::Whole => row(whole()),
                        history::Payment::Fields(items) => row(items
                            .iter()
                            .map(|&j| crate::steps::words::part(&b.label, &b.members[j].name))
                            .collect()),
                    }
                }
            } else if exit && matches!(h.exit[root], State::Partial(_)) {
                used = true;
                row(h.parts.exit[&root]
                    .iter()
                    .enumerate()
                    .filter_map(|(i, state)| {
                        (matches!(state, State::Full(_)) && b.members.unit(None, i))
                            .then(|| crate::steps::words::part(&b.label, &b.members[i].name))
                    })
                    .collect());
            } else if let Claim::ReplacedParts(fields) = &d.words[0].claim {
                used = true;
                row(fields.clone());
            } else if d.drop.is_some() {
                row(whole())
            } else {
                row(vec![]);
            }
        }
        Ok(used.then_some(bills))
    }

    fn fields(
        &self,
        root: Slot,
        target: Option<usize>,
        arrivals: Ways,
        visits: impl IntoIterator<Item = (Row, Vec<usize>)>,
    ) -> Result<Fields> {
        let binding = &self.f.bindings[root];
        let tree = &binding.members;
        let within = tree.subtree(target);
        let mut supports = vec![Some(0u64); tree.len()];
        for (row, members) in visits {
            for i in members {
                ensure!(within.contains(&i), "payment outside replaced place");
                if tree.leaf(i) {
                    *supports[i].as_mut().unwrap() |= row.bit();
                }
            }
        }
        // An internal node can stand for its children exactly
        // when every leaf in that subtree has the same incidence.
        for i in (0..tree.len()).rev() {
            // Even if it has only one child, the parent of the
            // written place lives on through this replacement.
            if !within.contains(&i) || tree[i].transfer.is_none() {
                supports[i] = None;
            } else if !tree.leaf(i) {
                let mask = supports[i + 1];
                supports[i] = mask.filter(|m| {
                    tree.subtree(Some(i))
                        .skip(1)
                        .all(|child| supports[child] == Some(*m))
                });
            }
        }
        let mut names = vec![];
        for (i, &mask) in supports.iter().enumerate() {
            let Some(on) = mask else { continue };
            if on == 0 || tree.parent_of(i).is_some_and(|p| supports[p].is_some()) {
                continue;
            }
            ensure!(on & !arrivals == 0, "field outside action");
            names.push((crate::steps::words::part(&binding.label, &tree[i].name), on));
        }
        Ok(Fields { arrivals, names })
    }

    pub(super) fn destroyed(&self, root: Slot, ds: &On<Dot>) -> Result<Fields> {
        use history::Cause;

        let mut target = None;
        let mut rows = vec![];
        for (r, d) in ds.iter() {
            if let Some(id) = d.drop {
                let Action::Drop { cause, .. } = self.table.history(r).events[id].action else {
                    bail!("missing product destruction")
                };
                let at = match cause {
                    Cause::Field { slot, index } if root == slot => Some(index),
                    Cause::Exit(s) | Cause::Replace(s) if root == s => None,
                    _ => bail!("wrong product destruction"),
                };
                ensure!(*target.get_or_insert(at) == at, "different places replaced");
                let portions = self
                    .table
                    .history(r)
                    .parts
                    .drops
                    .get(&id)
                    .context("missing destruction of an owned product")?;
                // Charge an entire subtree for naming only. A
                // destructor can stand at an internal node. Its
                // descendants must never get separate names here.
                let tree = &self.f.bindings[root].members;
                rows.push((
                    r,
                    portions
                        .iter()
                        .flat_map(|p| tree.subtree(Some(p.index)))
                        .collect(),
                ));
            }
        }
        self.fields(root, target.context("no product payment")?, ds.ways, rows)
    }

    pub(super) fn at_exit(&self, root: Slot, ds: &On<Dot>, destroyed: Ways) -> Result<Exit> {
        if let Some(why) = ds.unanimous(|_, d| match &d.words[0].claim {
            Claim::Leaves(_, _, why @ Exit::Parts { .. }) => Some(why.clone()),
            _ => None,
        }) {
            return Ok(why);
        }
        let drop = destroyed != 0;
        let list = if drop {
            self.destroyed(root, ds)?
        } else {
            self.fields(
                root,
                None,
                ds.ways,
                ds.iter().map(|(r, _)| {
                    let states = &self.table.history(r).parts.exit[&root];
                    (
                        r,
                        states
                            .iter()
                            .enumerate()
                            .filter_map(|(i, s)| matches!(s, State::Full(_)).then_some(i))
                            .collect(),
                    )
                }),
            )?
        };
        Ok(Exit::Fields { list, drop })
    }

    pub(super) fn balance(&self, ds: &On<Dot>) -> Result<Option<Word>> {
        let mut common = None;
        let mut shared = true;
        let mut public = None;
        for (_, dot) in ds.iter() {
            let w = dot
                .words
                .last()
                .filter(|w| matches!(w.fact, Fact::RemainingAt(_)));
            if let Some(w) = w {
                public.get_or_insert(w);
            }
            shared &= *common.get_or_insert(w) == w;
        }
        let Some(word) = public else { return Ok(None) };
        if shared {
            return Ok(Some(word.clone()));
        }
        // A refill can complete the record on only some paths.
        // Even a visit with no local restoration clause contributes
        // its actual contents after the same field write.
        let mut root = None;
        let mut rows = vec![];
        for (r, dot) in ds.iter() {
            let h = self.table.history(r);
            let id = dot.witnesses[0]
                .1
                .iter()
                .find_map(|f| match f {
                    Fact::Remaining(i) => Some(*i),
                    _ => None,
                })
                .or(dot.install)
                .context("missing balance date")?;
            let (p, field) = h.events[id]
                .action
                .field_change()
                .context("missing change of a field")?;
            ensure!(
                *root.get_or_insert(p.slot) == p.slot
                    && word.fact == Fact::RemainingAt(field.token.start),
                "different field changes"
            );
            rows.push((r, h.parts.remaining[&id].iter().map(|p| p.index).collect()));
        }
        let mut word = word.clone();
        word.claim = Claim::Balance(self.fields(root.unwrap(), None, ds.ways, rows)?);
        Ok(Some(word))
    }
}
