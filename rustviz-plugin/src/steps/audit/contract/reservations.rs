//! An older loan may overlap reservation, never activation.
//! Recover all such issues first, then the names that demand them.
use super::*;

impl Contract {
    pub(super) fn reservation(
        &mut self,
        f: &Function,
        h: &History,
        at: Id,
        owner: Slot,
        activation: Id,
    ) -> Result<()> {
        let Action::Complete { call } = h.events[activation].action else {
            bail!("no activating call")
        };
        ensure!(
            h.shared
                .arguments
                .get(&at)
                .is_some_and(|a| a.call == call && a.issue == at),
            "reservation for another call"
        );
        let mut open = BTreeMap::new();
        for end in &h.shared.ends {
            let i = end.issue;
            if i >= at
                || h.shared.loans[&i].owner != owner
                || completion(h, end) <= (at, usize::MAX)
            {
                continue;
            }
            let history::End::Use(u) = end.point else {
                bail!("choice inside a reservation")
            };
            ensure!(
                u.after < activation
                    && matches!(h.events[i].action,Action::Borrow{access,..} if access.direct_shared()),
                "borrow through activation"
            );
            open.insert(i, u.after);
        }
        if open.is_empty() {
            return Ok(());
        }

        // At the reservation every demanding name must already
        // have its address. Count each receipt once, at its last
        // recorded read. Formatting may borrow a named reference.
        let mut last = BTreeMap::new();
        for id in (at + 1..activation).rev() {
            let (receipt, token) = match h.events[id].action {
                Action::Read {
                    source,
                    mode: Mode::Copy,
                    receipt,
                } => (receipt, source.token),
                Action::Borrow {
                    source, receipt, ..
                } if h
                    .shared
                    .arguments
                    .get(&id)
                    .is_some_and(|w| w.through.is_some()) =>
                {
                    (receipt, source.token)
                }
                _ => continue,
            };
            last.entry(receipt).or_insert((id, token));
        }
        let mut holders = BTreeMap::new();
        let mut accounted = BTreeSet::new();
        for (&receipt, r) in h.shared.references.range(..at) {
            let Origin::Issue(issue) = r.origin else {
                continue;
            };
            let Some(&after) = open.get(&issue) else {
                continue;
            };
            let Some(&(read, token)) = last.get(&receipt) else {
                continue;
            };
            ensure!(read <= after, "read past the end");
            let by = Holder::Named {
                slot: r.slot,
                receipt,
            };
            let d = history::Demand { issue, by };
            ensure!(
                holders.insert(r.slot, (d, token, after)).is_none(),
                "two receipts for one reference"
            );
            accounted.insert(issue);
        }
        ensure!(
            accounted.iter().eq(open.keys()),
            "missing reason for overlap"
        );
        let mut readers = vec![];
        let mut links = vec![];
        let mut demands = vec![];
        for (s, (d, read, end)) in holders {
            readers.push(f.bindings[s].label.clone());
            links.push(read);
            links.push(Self::last_token(f, h, end)?);
            demands.push(d);
        }
        Self::suppliers(f, h, &demands, &mut links)?;
        let tr = self
            .transfers
            .get_mut(&at)
            .context("reservation without arrow")?;
        let dot = self.columns[owner]
            .changes
            .iter_mut()
            .find(|d| d.order == at)
            .context("reservation without dot")?;
        for word in [&mut tr.word, &mut dot.words[0]] {
            let Claim::CallBorrow {
                readers: expected, ..
            } = &mut word.claim
            else {
                bail!("wrong reservation mark")
            };
            *expected = readers.clone();
            for &token in &links {
                if !word.sites.contains(&token) {
                    word.sites.push(token);
                }
            }
        }
        Ok(())
    }
}
