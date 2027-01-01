//! A later component of lifetime demands can cover a conflict.
//! In that case the earliest way into the component is the
//! obstacle. Find these components in order of decreasing end.
use super::*;
use chains::Sources;
use history::{Action::*, Barrier};

#[derive(Clone, Copy)]
struct Stretch {
    start: Id,
    producer: Id,
    last: family::When,
}
type Products = BTreeMap<Id, history::Held>;
impl Basis<'_> {
    pub(super) fn obstructions(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        final_uses: &[LoanEnd],
        mut positions: Products,
        hits: &edits::Barriers,
        closes: &[Close],
    ) -> Result<(Products, BTreeMap<Id, Barrier>)> {
        let mut blocked = BTreeMap::new();
        if positions.is_empty() {
            return Ok((positions, blocked));
        }
        let ends = final_uses
            .iter()
            .map(|e| (e.issue, e.at(turns)))
            .collect::<BTreeMap<_, _>>();
        let extent = |_: &Id, held: &history::Held| family::operation(held.last);
        let mut stretches = BTreeMap::<Id, Vec<Stretch>>::new();
        for (&id, held) in &positions {
            let first = match self.events[id].action {
                Lend { value, .. } => value,
                _ => id,
            };
            let start = self.completion(first).unwrap_or(first);
            for &issue in &held.issues {
                ensure!(s.loans.contains_key(&issue), "foreign lifetime source");
                let last = extent(&id, held);
                if family::operation(issue) <= last {
                    stretches.entry(issue).or_default().push(Stretch {
                        start: start.max(issue),
                        producer: id,
                        last,
                    });
                }
            }
        }
        let mut barriers = BTreeMap::new();
        for (issue, mut all) in stretches {
            // The direct supplier chain, if any, has no holes.
            if let Some(&last) = ends.get(&issue) {
                all.push(Stretch {
                    start: issue,
                    producer: issue,
                    last,
                });
            }
            // Read backwards from each use. The next interval to
            // be considered can only have an earlier right endpoint.
            all.sort_by_key(|s| (s.last, s.producer));
            let mut later = all.into_iter().rev().peekable();
            let mut found = false;
            while let Some(right) = later.next() {
                let mut left = right;
                while let Some(previous) =
                    later.next_if(|p| p.last >= family::operation(left.start))
                {
                    if previous.start < left.start {
                        left = previous
                    }
                }
                if left.start == issue {
                    ensure!(!found, "two connected components at issuance");
                    found = true;
                } else if hits
                    .get(&issue)
                    .is_some_and(|&(at, _)| family::operation(left.start) < at && at <= right.last)
                {
                    ensure!(
                        barriers.insert(issue, left.producer).is_none(),
                        "two components at a conflict"
                    );
                }
            }
            ensure!(found, "no path from issuance to a holder");
        }
        // A direct installation has no gap in the transfer itself.
        positions.retain(|&id, h| !matches!(h.by,Holder::Named{receipt,..} if id!=receipt));
        let mut stops = BTreeMap::new();
        for close in closes {
            for &slot in &close.slots {
                let mut stop = (close.cut, close.block.end);
                for &(i, state) in s.changes[slot].iter().rev() {
                    if let State::Full(receipt) = state {
                        stops.insert(receipt, stop);
                    }
                    stop = (i, usize::MAX);
                }
            }
        }
        for (id, event) in self.events.iter().enumerate() {
            if let Drop {
                value,
                cause: Cause::Replace(_),
            } = event.action
            {
                stops.insert(value, (id, usize::MAX));
            }
        }
        for (&first, held) in &positions {
            let mut lost = None;
            for &issue in &held.issues {
                let &date = ends.get(&issue).context("unaccounted loan")?;
                if let Holder::Named { receipt, .. } = held.by {
                    if let Some(&(mut when, cause)) = hits.get(&issue) {
                        let bridge = barriers.get(&issue).copied();
                        if let Some(k) = bridge {
                            when = (k, usize::MAX);
                        }
                        if family::operation(first) <= date
                            && when < stops[&receipt]
                            && lost.is_none_or(|(t, _)| when < t)
                        {
                            lost = Some((
                                when,
                                Barrier {
                                    issue,
                                    cause,
                                    bridge,
                                },
                            ));
                        }
                    }
                }
            }
            if let Some((when, barrier)) = lost {
                if s.references
                    .get(&first)
                    .and_then(|r| r.obstacle())
                    .and_then(|k| hits.get(&k))
                    .is_some_and(|&(direct, _)| direct <= when)
                {
                    continue;
                }
                blocked.insert(first, barrier);
            }
        }

        Ok((positions, blocked))
    }
}
