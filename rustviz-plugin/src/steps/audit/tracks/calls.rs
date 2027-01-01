//! Require the meeting points, reading the actual arrowheads.
//! Determine availability from the checked arguments before looking
//! at direction. Two inputs exhaust a sign, whichever way they point.
use super::*;

impl Geometry {
    pub(super) fn calls(&mut self, c: &Contract) -> Result<()> {
        use Subject::*;
        let mut attached = false;
        let mut closed = false;
        let mut left = Px::MAX;
        let mut prior_input = BTreeMap::new();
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
                        || (!closed && self.passing.contains_key(&(id - 1))))
            });
            closed = prior.is_some_and(|t| t.to == tr.to);
            if let Some(t) = prior {
                let Call(common) = t.to else { unreachable!() };
                ensure!(
                    self.meetings.remove(&id) == Some(common),
                    "separated consecutive calls"
                );
                if matches!(t.from, Slot(_)) {
                    attached = true;
                } else {
                    let (a, b) = self.passing[&(id - 1)];
                    if closed && !attached {
                        // A common receiver with no column to name
                        // either operand. Source order was established
                        // at the call, independently of the drawing.
                        ensure!(a < b && b == u && u < x, "reversed call arguments");
                    } else if !closed {
                        ensure!(b == x && (a < b) == (x < u), "folded call path");
                    }
                }
            } else {
                attached = false;
                left = Px::MAX;
            }
            if attached {
                ensure!((x < u) == closed, "wrong side of column input");
                continue;
            }
            left = left.min(x).min(u);

            // Ordinary nested calls run towards the left. Only the
            // final pair of suppliers above can reverse the path.
            if !closed {
                if let Some(t) = neighbor(id + 1) {
                    if self.passing.contains_key(&(id + 1)) && (t.from == tr.to || t.to == tr.to) {
                        continue;
                    }
                    if t.from == tr.to && matches!(t.to, Slot(_) | Caller) {
                        ensure!(x > u, "wrong side of call result");
                        ensure!(
                            self.meetings.remove(&(id + 1)) == Some(target),
                            "detached call result"
                        );
                        continue;
                    }
                }
                ensure!(x > u, "wrong side of call sign");
            }
            // Separate, unanchored groups for the same receiver
            // are also read from left to right on one row.
            ensure!(
                prior_input
                    .insert((target, tr.row), x)
                    .is_none_or(|prev| prev < left),
                "reversed separate arguments"
            );
            ensure!(
                self.columns
                    .last_key_value()
                    .is_none_or(|(_, &last)| last + 52 < left - 10),
                "call pair among columns"
            );
        }
        ensure!(self.meetings.is_empty(), "unexpected shared sign");
        Ok(())
    }
}
