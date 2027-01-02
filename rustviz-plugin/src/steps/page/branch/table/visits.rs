//! Connect the rows of the position table. A back edge can
//! change the receipts and the number of leaves it leads to.
//! Neither endpoint borrows the mask of the other.
use super::*;
#[cfg(test)]
mod tests;

impl<'h> Table<'h> {
    pub(in crate::steps::page) fn for_paths(
        file: &File,
        f: &Function,
        paths: &'h Paths<History>,
    ) -> Result<Self> {
        if f.iteration.is_none() {
            return Self::ordinary(file, f, paths);
        }
        let mut arrivals = vec![];
        for (entry, (tree, exits)) in paths.entries().enumerate() {
            for (path, dest) in tree.iter().zip(exits) {
                let h = &path.value;
                let p = h.piece.as_ref().context("missing visit")?;
                ensure!(
                    (entry == 0) == p.from.is_none() && p.to.is_some() == dest.is_some(),
                    "wrong entrance or exit"
                );
                arrivals.push(Arrival {
                    entry,
                    history: h,
                    first: h.first(),
                });
            }
        }
        let mut table = Self::new(file, f, arrivals)?;
        table.destinations = paths
            .entries()
            .flat_map(|(_, exits)| exits.iter().copied())
            .collect();
        table.check_entries(f)?;
        table.earlier = super::super::Earlier::new(
            f,
            table
                .rows()
                .map(|(r, a)| (a.entry, table.destinations[r.0], a.history)),
        );
        Ok(table)
    }

    pub(super) fn check_entries(&self, f: &Function) -> Result<()> {
        let Some(s) = &f.iteration else { return Ok(()) };
        let mut initial = 0;
        let mut heads = 0;
        let mut leaving = 0;
        for (r, a) in self.rows() {
            let h = a.history;
            let p = h.piece.as_ref().context("no loop boundary")?;
            ensure!(
                p.from.into_iter().chain(p.to).all(|site| site == s.keyword),
                "different loop on one edge"
            );
            if a.entry == 0 {
                initial |= r.bit();
            } else {
                heads |= r.bit();
                if p.to.is_none() {
                    leaving |= r.bit();
                }
                if let Some(d) = p.departure {
                    ensure!(
                        d.target == s.keyword
                            && if p.to.is_some() {
                                s.continues.contains(&d.site)
                            } else {
                                s.breaks.contains(&d.site)
                            },
                        "unresolved jump"
                    );
                    self.date(r, Local::Break)?;
                }
                let Some(test) = s.test else {
                    ensure!(
                        p.to.is_some() || p.departure.is_some(),
                        "plain loop without a continuation"
                    );
                    continue;
                };
                let turn = h
                    .turns
                    .iter()
                    .position(|t| t.fork.test == test)
                    .context("missing test")?;
                let d = self.date(r, Local::Split(turn))?;
                ensure!(
                    self.columns[d].visits.get(r) == Some(&Local::Split(turn)),
                    "test on another row"
                );
            }
        }
        // A main-list position belongs to the prelude, the
        // head (all of a plain loop), or the continuation.
        // Structure checked each proper arm.
        for &d in &self.structure.main {
            let domain = self.crossing(d);
            ensure!(
                [initial, heads, leaving, self.continuing(heads, 0, d)].contains(&domain)
                    || matches!(self.columns[d].position.role, Operation::Join(_)),
                "partial visit at {:?}",
                self.columns[d].position
            );
        }
        Ok(())
    }
}

impl States {
    pub(super) fn repaired(
        &mut self,
        table: &Table<'_>,
        f: &Function,
        slot: Slot,
        states: impl Iterator<Item = (Row, State)>,
    ) {
        if self.losses.is_empty() || f.iteration.is_none() || !self.full {
            return;
        }
        let mut full = BTreeMap::new();
        let mut arrivals = 0;
        for (r, state) in states {
            if let State::Full(k) = state {
                full.insert(r.0, k);
                arrivals |= r.bit();
            }
        }
        self.occurred |= table.earlier.moved(
            slot,
            arrivals,
            &self.losses.keys().copied().collect(),
            |i, k| k < full[&i],
        );
    }
}
