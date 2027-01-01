//! Each index has its own first conflict. An individual reference
//! must be able to extend its entire derivation up to the new use.
use super::*;

impl Walk<'_, '_> {
    pub(super) fn losses(
        &self,
        h: &mut History,
        first: &BTreeMap<Id, invalidations::Conflict>,
    ) -> Check<()> {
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
        let moved = h
            .events
            .iter()
            .filter_map(|e| match e.action {
                Read {
                    receipt,
                    mode: Mode::Move,
                    ..
                } => Some(receipt),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for (&id, value) in &mut h.shared.references {
            let slot = value.slot;
            if value.origin.issues(&h.shared.results).is_empty() || moved.contains(&id) {
                continue;
            }
            let var = &vars[slot];
            let carrier = self
                .carriers
                .at(var.local, self.points[id])
                .ok_or(bad(id, "reference supplier"))?;
            if carrier.receipt != Some(id) {
                return Err(bad(id, "wrong reaching reference"));
            }
            let end = self.dead.get(&var.local).copied().unwrap_or(usize::MAX);
            let next = self.carriers.next(var.local, carrier.first);
            if next.is_none() && h.exit[slot] != State::Full(id) {
                return Err(bad(id, "missing last receipt"));
            }
            if next.is_some_and(|n| n >= end) {
                return Err(bad(id, "installation after storage end"));
            }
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
                    if s != h.shared.loans[&issue].owner
                        || stop <= self.points[issue]
                        || point > stop
                        || stop >= end
                    {
                        return Err(bad(id, "reversed storage ends"));
                    }
                    if next.is_some_and(|n| n <= stop) {
                        continue;
                    }
                } else if event >= closed[h.shared.loans[&issue].owner] {
                    return Err(bad(id, "conflict after owner close"));
                } else if (point >= end) != (event >= closed[slot]) {
                    return Err(bad(id, "conflict and scope disagree"));
                } else if point >= end || next.is_some_and(|n| n <= point) {
                    continue;
                }
                // On a common instruction the operand order decides.
                // Different storage ends are already ordered by MIR.
                value.conflicts.push((issue, hit.cause));
                if earliest.is_none_or(|(old, _)| hit.at < old.at) {
                    earliest = Some((hit, issue))
                }
            }
            value.conflicts.sort_by_key(|&(issue, _)| issue);
            if let Some((hit, issue)) = earliest {
                value.obstruct(issue, hit.cause)
            }
        }
        self.barriers(h, &first)
    }
}
