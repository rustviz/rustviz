//! Partition a measured edge by the fact that holds on each
//! arrival. The visit numbers here come from following the rings,
//! independently of the masks, words and dates printed on the mark.
use super::*;
use crate::steps::words::{BorrowedPlace, Stretch};

pub(super) struct Readings<'a> {
    f: &'a Function,
    visits: &'a [Visit<'a>],
    occurrences: &'a Occurrences,
    forks: &'a BTreeMap<usize, Fork>,
    columns: BTreeMap<(usize, Slot), Inside<'a>>,
}

impl<'a> Readings<'a> {
    pub fn new(f: &'a Function, family: &'a Family<'a>) -> Self {
        Self {
            f,
            visits: &family.visits,
            occurrences: &family.occurrences,
            forks: &family.forks,
            columns: BTreeMap::new(),
        }
    }

    pub fn between(
        &mut self,
        grid: &Grid,
        slot: Slot,
        ways: Ways,
        a: Px,
        b: Px,
        prior: lane::Paint,
    ) -> Result<Vec<Sentence>> {
        if slot == self.visits[0].c.columns.len() {
            ensure!(
                prior.access == Some(Access::Control),
                "key: grey fork, value on bare control"
            );
            return Ok(vec![]); // Bare control has only an arm label.
        }
        let mut expected = vec![];
        let mut account = lane::Paint::default();
        for (i, v) in self.visits.iter().enumerate() {
            let bit = 1 << i;
            if ways & bit == 0 {
                continue;
            }
            let inside = match self.columns.entry((i, slot)) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(Inside::read(self.f, &v.history, &v.c, &v.geo, slot)?)
                }
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            };
            let (mut word, access) = inside.fact(grid, a, b, v.losses.get(&slot))?;
            inside.name_place(&mut word, |j, k| {
                Ok(ways & (1 << j) != 0 && self.visits[j].geo.time(k)? < b)
            })?;
            account.add(bit, access)?;
            expected.push((bit, word));
        }
        ensure!(
            account == prior,
            "leg ink contradicts its account on column {slot} at {a}..{b}"
        );
        let mut missing = ways;
        let mut facts = vec![];
        for (bit, w) in &expected {
            if missing & bit == 0 {
                continue;
            }
            let mut support = 0;
            let mut fact = w.clone();
            let mut dates = std::collections::BTreeSet::new();
            let mut acts = Vec::new();
            let mut losses = family::Losses::default();
            let Claim::Between(_, mut summary) = w.claim.clone() else {
                bail!("missing line fact")
            };
            for (bit, other) in &expected {
                let Claim::Between(_, part) = &other.claim else {
                    bail!("missing line fact")
                };
                match (&mut summary, part) {
                    (Stretch::Moved { call, .. }, Stretch::Moved { call: into, .. }) => {
                        let Fact::Between(s, id) = other.fact else {
                            bail!("no movement between marks")
                        };
                        ensure!(s == slot, "movement on a different track");
                        let visit = &self.visits[bit.trailing_zeros() as usize];
                        losses.observe(*bit, &visit.history, slot, history::State::Moved(id))?;
                        if call != into {
                            *call = None;
                        }
                    }
                    (
                        Stretch::Borrow { kind, place, .. },
                        Stretch::Borrow {
                            kind: mode,
                            place: address,
                            until,
                        },
                    ) if mode == kind && place == address => {
                        dates.extend(until.iter().copied());
                    }
                    (Stretch::Conflict(_), Stretch::Conflict(reason)) => {
                        let [act] = reason.acts.as_slice() else {
                            bail!("not one first conflict")
                        };
                        occurrences::verify(act, ways, self.visits.len(), self.forks)?;
                        ensure!(act.visits & bit != 0, "first conflict absent on its visit");
                        let mut local = act.clone();
                        if matches!(local.place, BorrowedPlace::Earlier(_)) {
                            local.visits = *bit;
                        }
                        acts.push(local);
                    }
                    (left, right) if left == right => {}
                    _ => continue,
                }
                support |= bit;
                fact = fact.with_sites(&other.sites);
            }
            match &mut summary {
                Stretch::Moved { moves, .. } => {
                    *moves = losses
                        .moves(ways, self.visits.len(), self.forks, self.occurrences)?
                        .context("absent move")?;
                    ensure!(moves.vacant == support, "wrong witnesses on a stroke");
                }
                Stretch::Borrow { until: lines, .. } => *lines = dates.into_iter().collect(),
                Stretch::Conflict(reason) => {
                    reason.arrivals = ways;
                    reason.acts = acts;
                }
                _ => {}
            }
            let Claim::Between(_, inner) = &mut fact.claim else {
                unreachable!()
            };
            *inner = summary;
            ensure!(support & missing == support, "overlapping alternatives");
            missing ^= support;
            fact.fact = Fact::Along(slot, support);
            if support != ways {
                let Claim::Between(name, what) = fact.claim else {
                    bail!("wrong expression fact")
                };
                if matches!(what, Stretch::Full(_)) {
                    continue;
                }
                fact.claim = Claim::Possible(name, what);
            }
            facts.push(fact);
        }
        ensure!(missing == 0 && !facts.is_empty(), "incomplete alternatives");
        Ok(facts)
    }
}
