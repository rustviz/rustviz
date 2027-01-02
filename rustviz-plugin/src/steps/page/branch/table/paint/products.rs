//! A family of exits can have different nonempty drop lists, or
//! a field move can leave different balances on its arrivals. Use
//! the coarsest list of paths with pointwise agreement below each.
use super::*;
use crate::steps::words::Fields;
use history::Family as _;

impl Page<'_, '_> {
    fn fields(
        &self,
        root: Slot,
        arrivals: Ways,
        visits: impl IntoIterator<Item = (Row, Vec<usize>)>,
    ) -> Result<Fields> {
        let binding = &self.f.bindings[root];
        let tree = &binding.members;
        let mut supports = vec![Some(0u64); tree.len()];
        for (row, members) in visits {
            for i in members {
                if tree.leaf(i) {
                    *supports[i].as_mut().unwrap() |= row.bit();
                }
            }
        }
        // An internal node can stand for its children exactly
        // when every leaf in that subtree has the same incidence.
        for i in (0..tree.len()).rev() {
            if !tree.leaf(i) {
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
            names.push((format!("{}.{}", binding.label, tree[i].name), on));
        }
        Ok(Fields { arrivals, names })
    }

    pub(super) fn destroyed(&self, root: Slot, ds: &On<Dot>) -> Result<Fields> {
        let mut rows = vec![];
        for (r, d) in ds.iter() {
            if let Some(id) = d.drop {
                let portions = self
                    .table
                    .history(r)
                    .parts
                    .drops
                    .get(&id)
                    .context("missing destruction of an owned product")?;
                rows.push((r, portions.iter().map(|p| p.index).collect()));
            }
        }
        self.fields(root, ds.ways, rows)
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
        word.claim = Claim::Balance(self.fields(root.unwrap(), ds.ways, rows)?);
        Ok(Some(word))
    }
}
