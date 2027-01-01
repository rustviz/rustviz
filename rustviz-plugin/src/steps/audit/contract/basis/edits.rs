//! Check an edit starting from each potential conflict. Can we
//! trace uninterrupted demand *back* to the issue, allowing one
//! further use of the name? An ancestor can have a disconnected
//! late requirement. It must be included in this question.
use super::*;
use family::{operation, When};
use history::Interference;

pub(super) type Barriers = BTreeMap<Id, (When, Loss)>;
// Decreasing order of right endpoints, including disconnected uses.
pub(super) type Spans = BTreeMap<Id, Vec<(When, Id)>>;

pub(super) fn spans(needs: &BTreeMap<Id, Vec<chains::Need>>) -> Spans {
    needs
        .iter()
        .map(|(&i, v)| {
            let mut periods = v.iter().map(|n| (n.until, n.from)).collect::<Vec<_>>();
            periods.sort_unstable_by(|a, b| b.cmp(a));
            (i, periods)
        })
        .collect()
}

pub(super) struct Extra {
    pub all: family::Ancestors,
    pub barriers: Barriers,
    pub spans: Spans,
}

#[derive(Clone, Default)]
struct Further {
    intervals: BTreeSet<(When, Id)>,
    // The edited access occurs only on a visiting word.
    direct: Option<(When, Id)>,
}

impl Extra {
    // Earlier uses just before a dispatch, including those on other
    // arms, are still part of a continuous path to a later conflict.
    pub(super) fn resume(&mut self, old: &Self, f: &Function, h: &Facts<'_>) {
        for (&issue, spans) in &old.spans {
            let current = self.spans.entry(issue).or_default();
            current.extend(
                spans
                    .iter()
                    .map(|&(end, start)| (end.min((h.first, 0)), start)),
            );
            current.sort_unstable_by(|a, b| b.cmp(a));
            current.dedup();
        }
        // Pay each conflict on its own piece. The close of a local
        // cannot be replaced by the close on its next visit.
        self.barriers.retain(|&i, (at, _)| {
            at.0 >= h.first
                && (i >= h.first || f.bindings[h.shared.loans[&i].owner].scope == f.body.block)
        });
    }

    fn reaches(&self, i: Id, more: &Further, at: When) -> bool {
        // Starting at the conflict, work backwards in descending
        // order of end. The union of old and additional intervals
        // has reached 'back'. If neither list can reach it now,
        // all remaining right endpoints are too early.
        let mut back = at;
        let mut used = self.spans[&i].iter().copied().peekable();
        let mut added = more.intervals.iter().rev().copied().peekable();
        while back > operation(i) {
            let next = if used.peek() > added.peek() {
                used.next()
            } else {
                added.next()
            };
            let Some((until, birth)) = next else {
                return false;
            };
            if until < back {
                return false;
            }
            back = back.min(operation(birth));
        }
        true
    }

    fn refusal(
        &self,
        h: &Facts<'_>,
        visit: usize,
        slot: Slot,
        more: &Further,
    ) -> Result<Option<Interference>> {
        for &issue in &self.all[slot] {
            let Action::Borrow {
                source,
                access,
                receipt,
            } = h.events[issue].action
            else {
                bail!("extra use without a borrow")
            };
            let owner = source.slot;
            let conflict = if let Some(&(at, cause)) = self
                .barriers
                .get(&issue)
                .filter(|(at, _)| self.reaches(issue, more, *at))
            {
                let line = match cause {
                    Loss::Close(x) => {
                        h.closes
                            .iter()
                            .find(|c| c.slots.contains(&x))
                            .context("missing conflict at exit")?
                            .block
                            .last
                    }
                    Loss::Update(k) => h.events[k].row,
                    _ => h.events[at.0].row,
                };
                Some((cause, line))
            } else {
                let Some((end, birth)) = more.direct else {
                    continue;
                };
                if owner != slot || operation(issue) >= end || issue <= birth {
                    continue;
                }
                ensure!(
                    access.through && access.kind == BorrowKind::Mutable && birth == receipt,
                    "wrong loan at proposed operation"
                );
                None
            };
            return Ok(Some(Interference {
                visit,
                issue,
                from: h.events[issue].row,
                owner,
                through: access.through,
                conflict,
            }));
        }
        Ok(None)
    }
}

// Can the definition leaving this word feed a proposed use?
// Search forward. Read the events between the header and the
// insertion independently of the point's claimed supplying receipt.
fn reaches_gap(visits: &[Facts<'_>], entry: usize, line: usize, slot: Slot) -> bool {
    let mut stack = vec![entry];
    let mut done = BTreeSet::new();
    while let Some(next) = stack.pop() {
        if !done.insert(next) {
            continue;
        }
        for h in visits.iter().filter(|h| h.entry == next) {
            let gap = h.gaps.iter().find(|g| g.first == line);
            let end = gap.map_or(h.events.len(), |g| g.cut);
            if h.events[h.first..end].iter().any(|e| match e.action {
                Action::Enter { slot: s } | Action::Empty { slot: s } => s == slot,
                Action::Write { target, .. } => target.slot == slot,
                _ => false,
            }) {
                continue;
            }
            if gap.is_some() {
                return true;
            }
            stack.extend(h.to);
        }
    }
    false
}

struct Demand {
    peer: usize,
    end: When,
    slot: Slot,
    birth: Id,
    local: bool,
}

fn demands(
    file: &File,
    line: usize,
    visits: &[Facts<'_>],
    slots: &BTreeSet<Slot>,
) -> Result<Vec<Demand>> {
    let mut result = Vec::new();
    let mut reachable = BTreeMap::new();
    for (peer, h) in visits.iter().enumerate() {
        if let Some(gap) = h.gaps.iter().find(|g| g.first == line) {
            for (&slot, a) in gap.active.iter().zip(&gap.slots) {
                if !slots.contains(&slot) {
                    continue;
                }
                let State::Full(birth) = a.state else {
                    bail!("proposed use without a value")
                };
                let end = (gap.cut, file.lines[line - 1]);
                result.push(Demand {
                    peer,
                    end,
                    slot,
                    birth,
                    local: true,
                });
            }
        }
        let Some(entry) = h.to else { continue };
        for &slot in slots {
            if !*reachable
                .entry((entry, slot))
                .or_insert_with(|| reaches_gap(visits, entry, line, slot))
            {
                continue;
            }
            let State::Full(birth) = h.exit[slot] else {
                bail!("missing value for a later insertion")
            };
            result.push(Demand {
                peer,
                end: (h.events.len(), usize::MAX - 1),
                slot,
                birth,
                local: false,
            });
        }
    }
    Ok(result)
}

// A use reached from another arm can give liveness to a different
// definition from the one used on this word, even when both visit it.
fn additional(
    all: &mut BTreeMap<Slot, Further>,
    visits: &[Facts<'_>],
    visit: usize,
    asks: &[Demand],
) -> Result<()> {
    let h = &visits[visit];
    for &Demand {
        peer,
        end,
        slot,
        birth,
        local,
    } in asks
    {
        let other = &visits[peer];
        if other.entry != h.entry {
            continue;
        }
        let until = if peer == visit {
            end
        } else {
            let (t, _) = h
                .turns
                .iter()
                .zip(&other.turns)
                .find(|(a, b)| a.arm != b.arm)
                .context("indistinguishable words")?;
            let fork = (t.start, t.fork.test.end);
            if fork >= end {
                continue;
            }
            fork
        };
        if operation(birth) >= until {
            ensure!(peer != visit, "unreachable definition at insertion");
            continue;
        }
        ensure!(
            h.shared
                .references
                .get(&birth)
                .is_some_and(|r| r.slot == slot),
            "wrong definition on prefix"
        );
        let x = all.entry(slot).or_default();
        x.intervals.insert((until, birth));
        if visit == peer && local {
            ensure!(
                x.direct.replace((until, birth)).is_none(),
                "duplicate insertion"
            );
        }
    }
    Ok(())
}

pub(super) fn verify(
    file: &File,
    visits: &mut [Facts<'_>],
    parts: &[visits::Part],
    extra: &[Extra],
) -> Result<()> {
    ensure!(visits.len() == extra.len(), "missing requirements");
    let mut arrivals = BTreeMap::new();
    for h in visits.iter() {
        for g in &h.gaps {
            arrivals.entry(g.first).or_insert((h, g));
        }
    }
    let mut refused = BTreeMap::new();
    for (line, (first, g)) in arrivals {
        let mut slots = g
            .active
            .iter()
            .zip(&g.slots)
            .filter_map(|(&s, a)| match a.state {
                State::Full(id) if a.read && first.shared.references.contains_key(&id) => Some(s),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        if slots.is_empty() {
            continue;
        }
        let asks = demands(file, line, visits, &slots)?;
        let mut prior = Vec::<BTreeMap<Slot, Further>>::new();
        for (visit, (h, x)) in visits.iter().zip(extra).enumerate() {
            if slots.is_empty() {
                break;
            }
            let mut all = parts[visit]
                .parent
                .map(|i| prior[i].clone())
                .unwrap_or_default();
            for v in all.values_mut() {
                v.direct = None;
            }
            additional(&mut all, visits, visit, &asks)?;
            for (&slot, more) in &all {
                if slots.contains(&slot) {
                    if let Some(proof) = x.refusal(h, visit, slot, more)? {
                        refused.insert((line, slot), proof);
                        slots.remove(&slot);
                    }
                }
            }
            if parts.len() > 1 {
                prior.push(all);
            }
        }
    }
    for f in visits {
        for g in &mut f.gaps {
            for (&s, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&x) = refused.get(&(g.first, s)) {
                    ensure!(
                        a.read && a.invalid.is_none() && a.hidden_by.is_none(),
                        "wrong permission before trying to extend"
                    );
                    a.interference = Some(Box::new(x));
                    a.read = false;
                    a.exclusive = false;
                    a.take = a.take.map(|_| false);
                    a.through = a.through.map(|_| Through {
                        read: false,
                        write: false,
                    });
                }
            }
        }
    }
    Ok(())
}
