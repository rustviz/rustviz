//! Each index has its own first conflict. An individual reference
//! must be able to extend its entire derivation up to the new use.
use super::*;

impl Walk<'_, '_> {
    pub(super) fn losses(&self, h: &mut History, input: &PoloniusInput) -> Check<()> {
        let first = self.first_conflicts(h, input)?;
        self.barriers(h, &first)?;
        let vars = &self.outline.vars;
        let mut closed = vec![h.events.len(); vars.len()];
        for close in &h.closes {
            for &slot in &close.slots {
                closed[slot] = close.cut;
            }
        }
        // The regions traced from the actual supplier determine
        // which issues this receipt would have to lengthen. A moved
        // receipt cannot be extended from its original slot.
        for (&id, value) in &mut h.shared.references {
            let slot = value.slot;
            if !matches!(value.origin, Origin::Issue(_)) || h.exit[slot] != State::Full(id) {
                continue;
            }
            let var = &vars[slot];
            let carrier = self
                .carriers
                .get(&var.local)
                .ok_or(bad(id, "reference supplier"))?;
            if carrier.receipt != Some(id) {
                return Err(bad(id, "wrong reaching reference"));
            }
            let end = self.dead.get(&var.local).copied().unwrap_or(usize::MAX);
            let mut earliest: Option<(invalidations::Conflict, Id)> = None;
            for index in carrier.trail.iter().rev() {
                let Some(&issue) = self.issued.get(index) else {
                    continue;
                };
                let Some(&hit) = first.get(&issue) else {
                    continue;
                };
                let (point, event) = hit.at;
                if let Loss::Close(s) = hit.cause {
                    if vars[s].scope.end >= var.scope.end {
                        continue;
                    }
                    let stop = self
                        .dead
                        .get(&vars[s].local)
                        .copied()
                        .ok_or(bad(id, "missing storage end"))?;
                    if point > stop || stop >= end {
                        return Err(bad(id, "reversed storage ends"));
                    }
                } else if event >= closed[h.shared.loans[&issue].owner] {
                    return Err(bad(id, "conflict after owner close"));
                } else if (point >= end) != (event >= closed[slot]) {
                    return Err(bad(id, "conflict and scope disagree"));
                } else if point >= end {
                    continue;
                }
                if earliest.is_none_or(|(old, _)| hit.at < old.at) {
                    earliest = Some((hit, issue))
                }
            }
            if let Some((hit, issue)) = earliest {
                value.obstruct(issue, hit.cause)
            }
        }
        Ok(())
    }
}
