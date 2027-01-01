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

impl Extra {
    fn reaches(&self, i: Id, from: Id, end: When, at: When) -> bool {
        // At each step 'back' is the earliest point which must
        // still be supplied. Extend it by the new use as soon as
        // the trailing original uses have brought it within reach.
        let mut back = at;
        let mut extra = Some((end, from));
        for &(until, birth) in &self.spans[&i] {
            if let Some((limit, left)) = extra {
                if limit >= until {
                    if limit >= back {
                        back = back.min(operation(left))
                    }
                    extra = None;
                }
            }
            if until < back {
                break;
            }
            back = back.min(operation(birth));
        }
        if let Some((limit, left)) = extra {
            if limit >= back {
                back = back.min(operation(left))
            }
        }
        back <= operation(i)
    }

    fn refusal(
        &self,
        h: &Facts<'_>,
        visit: usize,
        slot: Slot,
        end: When,
        here: bool,
    ) -> Result<Option<Interference>> {
        let Some((&birth, _)) = h.shared.references.iter().find(|(_, r)| r.slot == slot) else {
            ensure!(!here, "no reference at added use");
            return Ok(None);
        };
        if operation(birth) >= end {
            ensure!(!here, "installation after proposed read");
            return Ok(None);
        }
        for &issue in &self.all[slot] {
            let Action::Borrow { source, access, .. } = h.events[issue].action else {
                bail!("extra use without a borrow")
            };
            let owner = source.slot;
            let conflict = if let Some(&(at, cause)) = self
                .barriers
                .get(&issue)
                .filter(|(at, _)| self.reaches(issue, birth, end, *at))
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
                if !here || owner != slot || operation(issue) >= end {
                    continue;
                }
                ensure!(
                    access.through && access.kind == BorrowKind::Mutable && birth < issue,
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

// On a word missing this break, follow the common prefix to
// its last dispatch with a possible continuation to the break.
fn limit(file: &File, h: &Facts<'_>, line: usize, peers: &[&Facts<'_>]) -> Option<(When, bool)> {
    if let Ok(index) = h.gaps.binary_search_by_key(&line, |g| g.first) {
        return Some(((h.gaps[index].cut, file.lines[line - 1]), true));
    }
    peers
        .iter()
        .filter_map(|other| {
            let (t, _) = h
                .turns
                .iter()
                .zip(&other.turns)
                .find(|(a, b)| a.arm != b.arm)?;
            (t.fork.test.last < line).then_some((t.start, t.fork.test.end))
        })
        .max()
        .map(|k| (k, false))
}

pub(super) fn verify(file: &File, visits: &mut [Facts<'_>], extra: &[Extra]) -> Result<()> {
    ensure!(visits.len() == extra.len(), "missing requirements");
    let mut arrivals = BTreeMap::<_, Vec<_>>::new();
    for h in visits.iter() {
        for g in &h.gaps {
            arrivals.entry(g.first).or_default().push(h);
        }
    }
    let mut refused = BTreeMap::new();
    for (line, peers) in arrivals {
        let g = peers[0]
            .gaps
            .iter()
            .find(|g| g.first == line)
            .context("no insertion")?;
        let mut slots = g
            .active
            .iter()
            .zip(&g.slots)
            .filter_map(|(&s, a)| match a.state {
                State::Full(id) if a.read && peers[0].shared.references.contains_key(&id) => {
                    Some(s)
                }
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for (visit, (h, x)) in visits.iter().zip(extra).enumerate() {
            if slots.is_empty() {
                break;
            }
            let Some((until, here)) = limit(file, h, line, &peers) else {
                continue;
            };
            for slot in slots.clone() {
                if let Some(proof) = x.refusal(h, visit, slot, until, here)? {
                    refused.insert((line, slot), proof);
                    slots.remove(&slot);
                }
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
