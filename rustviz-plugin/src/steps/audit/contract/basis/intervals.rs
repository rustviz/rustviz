//! Check lifetime continuity from the other end. Remove the time
//! intervals of the calling convention first, then find the disjoint
//! components of the remaining coverage in order of decreasing end.
use super::*;
use chains::{Need, Sources};
use history::{Action::*, Barrier};

#[derive(Clone, Copy)]
struct Stretch {
    start: Id,
    producer: Id,
    last: family::When,
    by: Holder,
}

#[derive(Default)]
pub(super) struct Products {
    pub enclosed: BTreeMap<Id, history::Held>,
    pub dates: BTreeMap<Id, family::When>,
    pub blocked: BTreeMap<Id, Barrier>,
}

impl Basis<'_> {
    pub(super) fn intervals(
        &self,
        s: &Sources,
        reaching: &family::Later,
        mut positions: BTreeMap<Id, history::Held>,
        hits: &conflicts::Hits,
        ends: &mut BTreeMap<Id, (family::When, Holder)>,
        keepers: &mut Vec<Need>,
        arguments: &mut Held,
        closes: &[Close],
    ) -> Result<Products> {
        if positions.is_empty() {
            return Ok(Products::default());
        }
        let extent = |id: &Id, held: &history::Held| {
            let actual = family::operation(held.last);
            reaching.get(id).map_or(actual, |edge| edge.at.max(actual))
        };
        let mut result = Products::default();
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
                        by: held.by,
                    });
                }
            }
        }
        let mut barriers = BTreeMap::new();
        for (issue, mut all) in stretches {
            // The direct supplier chain, if any, has no holes.
            if let Some(&(last, by)) = ends.get(&issue) {
                all.push(Stretch {
                    start: issue,
                    producer: issue,
                    last,
                    by,
                });
            }
            // Read backwards from each use. The next interval to
            // be considered can only have an earlier right endpoint.
            all.sort_by_key(|s| (s.last, s.by));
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
                    result.dates.insert(issue, right.last);
                    ends.insert(issue, (right.last, right.by));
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
                let &(date, _) = ends.get(&issue).context("unaccounted loan")?;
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
                let until = extent(&first, held);
                if family::operation(first) >= date || until <= family::operation(issue) {
                    continue;
                }
                ensure!(until <= date, "holder split by a hole");
                let by = held.by;
                keepers.push(Need {
                    demand: Demand { issue, by },
                    from: first.max(issue),
                    until,
                });
                if let Holder::Argument { operand, call } = by {
                    let token = match self.events[operand].action {
                        Borrow { source, .. } | Read { source, .. } | Load { source, .. } => {
                            source.token
                        }
                        Lend { site, .. } => site,
                        Call { path, .. } => path,
                        Build { ref shape, .. } => shape.head,
                        _ => bail!("argument without a source"),
                    };
                    arguments
                        .entry((call, issue))
                        .or_default()
                        .push((operand, token));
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
                result.blocked.insert(first, barrier);
            }
        }
        for operands in arguments.values_mut() {
            operands.sort_by_key(|&(id, _)| id);
            operands.dedup();
        }
        result.enclosed = positions;
        Ok(result)
    }
}
