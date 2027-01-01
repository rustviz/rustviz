//! Require the meeting points, reading the actual arrowheads.
//! A rightward arrow between calls has already used both sides of
//! its target sign. A leftward one still offers its outside edge.
use super::*;

impl Geometry {
    pub(super) fn calls(&mut self, c: &Contract) -> Result<()> {
        use Subject::*;
        let mut attached = false;
        for (&id, &(x, u)) in &self.passing {
            let tr = &c.transfers[&id];
            let (Call(source), Call(target)) = (tr.from, tr.to) else {
                bail!("missing call endpoints")
            };
            // The argument ledger establishes the two identities.
            // A height, a source range or a spelling cannot do it.
            ensure!(
                source == id && id < target && tr.word.fact == Fact::Event(id),
                "wrong call argument"
            );
            let neighbor = |n: Id| {
                let t = c.transfers.get(&n)?;
                let cut = id.max(n);
                (t.row == tr.row
                    && t.word.fact == Fact::Event(n)
                    && !self.barriers.contains(&cut)
                    && !self.joined.contains_key(&(cut - 1))
                    && !matches!(
                        t.word.claim,
                        Claim::Contribute { .. } | Claim::Finish { .. } | Claim::Fresh(..)
                    ))
                .then_some(t)
            };
            // A column input, or the still free end of the previous
            // transfer. Test which call it names, in either role.
            let prior = id.checked_sub(1).and_then(neighbor).filter(|t| {
                (t.to == tr.from || t.to == tr.to)
                    && (matches!(t.from, Slot(_))
                        || self.passing.get(&(id - 1)).is_some_and(|(a, b)| a > b))
            });
            if let Some(t) = prior {
                let Call(common) = t.to else { unreachable!() };
                ensure!(
                    self.meetings.remove(&id) == Some(common),
                    "separated consecutive calls"
                );
                if matches!(t.from, Slot(_)) {
                    attached = true;
                }
            } else {
                attached = false;
            }
            ensure!(
                (x < u) == prior.is_some_and(|t| t.to == tr.to),
                "wrong side of call sign"
            );
            if attached {
                continue;
            }

            // An unattached path can run into the result of its last
            // call. Otherwise its leftmost sign must be outside the
            // columns. The 24-unit shafts make each step monotone in x.
            if x > u {
                if let Some(t) = neighbor(id + 1) {
                    if self.passing.contains_key(&(id + 1)) && (t.from == tr.to || t.to == tr.to) {
                        continue;
                    }
                    if t.from == tr.to && matches!(t.to, Slot(_) | Caller) {
                        ensure!(
                            self.meetings.remove(&(id + 1)) == Some(target),
                            "detached call result"
                        );
                        continue;
                    }
                }
            }
            ensure!(
                self.columns
                    .last_key_value()
                    .is_none_or(|(_, &last)| last + 52 < x.min(u) - 10),
                "call pair among columns"
            );
        }
        ensure!(self.meetings.is_empty(), "unexpected shared sign");
        Ok(())
    }
}
