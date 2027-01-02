//! Partition the payments of an issue at a particular source token.
//! Start from the release charged to the owner, not from the order
//! of the strokes or a chosen representative of a branch.
use super::*;

#[derive(Default)]
pub(in crate::steps::audit::marks::branch) struct Payments {
    // Issuer, anchor and one participating visit identify the
    // complete payment and the visits continuing at that track.
    due: BTreeMap<(Fact, Ways), (Ways, Ways)>,
}

impl Payments {
    pub(in crate::steps::audit::marks::branch) fn support(
        &self,
        key: Fact,
        bit: Ways,
    ) -> Result<Ways> {
        Ok(self.due.get(&(key, bit)).context("transfer with no end")?.0)
    }
}

struct Ends {
    // A plural sentence can be identical with and without a
    // return arrow. The carrier must actually hold the address.
    sender: Option<Slot>,
    witness: (usize, Id),
    word: Sentence,
    row: usize,
    visits: Ways,
    crossing: Ways,
    remaining: Option<crate::steps::words::Remaining>,
    on: Ways,
}

impl Family<'_> {
    pub(in crate::steps::audit::marks::branch) fn payment(
        &self,
        key: Fact,
        bit: Ways,
    ) -> Result<(Ways, Ways)> {
        self.payments
            .due
            .get(&(key, bit))
            .copied()
            .context("no such end on this visit")
    }

    pub(super) fn collect_ends(&mut self, test: Option<Site>) -> Result<()> {
        let mut index = BTreeMap::<Fact, Vec<Ends>>::new();
        let mut original = BTreeMap::new();
        let mut expected_words = BTreeMap::new();
        for (i, v) in self.visits.iter().enumerate() {
            let bit = 1 << i;
            let h = &v.history;
            for (s, col) in v.c.columns.iter().enumerate() {
                for change in &col.changes {
                    let Fact::Release(k) = change.words[0].fact else {
                        continue;
                    };
                    let end = &h.shared.ends[k];
                    if h.shared.loans[&end.issue].owner != s {
                        continue;
                    }
                    let mut word = change.words[0].printed(h);
                    ensure!(
                        original.insert((word.fact, bit), word.clone()).is_none(),
                        "two payments for the same end"
                    );
                    let remaining = match &mut word.claim {
                        Claim::SelectedEnd(_) => None,
                        Claim::Release { still, .. }
                        | Claim::Returned { still, .. }
                        | Claim::Away { still, .. }
                        | Claim::Together { still, .. }
                        | Claim::Ends { still, .. } => still.take(),
                        _ => bail!("wrong payment"),
                    };
                    // A split can lose a subset of a leg before the
                    // next operation. Test incidence at the use itself.
                    // The positions on each current piece are the
                    // independently checked end bytes of its operations.
                    let inner = match end.point {
                        history::End::Entry { turn, .. } => Some(&h.turns[turn]),
                        history::End::Use(last) => h
                            .turns
                            .iter()
                            .rev()
                            .find(|t| (t.start..t.end).contains(&last.after)),
                    };
                    let reaches = |other: &Facts<'_>| {
                        if (other.entry == 0) != (h.entry == 0) {
                            return false;
                        }
                        // The failed test pays its entrance on the
                        // resumed column. All exits cross that mark,
                        // even if a different arm owes no such end.
                        if matches!(end.point,history::End::Entry{turn,..} if Some(h.turns[turn].fork.test)==test && h.turns[turn].arm==1)
                        {
                            return other.to.is_none();
                        }
                        if let Some(t) = inner {
                            if !other
                                .turns
                                .iter()
                                .any(|u| u.fork.test == t.fork.test && u.arm == t.arm)
                            {
                                return false;
                            }
                        }
                        match end.point {
                            history::End::Entry { .. } => true,
                            history::End::Use(last) => other.positions[other.first..]
                                .binary_search(&h.positions[last.after])
                                .is_ok(),
                        }
                    };
                    let crossing = self
                        .visits
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| reaches(&v.history))
                        .fold(0, |w, (i, _)| w | (1 << i));
                    ensure!(crossing & bit != 0, "end without a current use");
                    let sender = match v.c.transfers.get(&(h.events.len() + k)).map(|t| t.from) {
                        Some(Subject::Slot(x)) => Some(x),
                        None | Some(Subject::Call(_)) => None,
                        _ => bail!("unexpected return endpoint"),
                    };
                    let group = index.entry(word.fact).or_default();
                    let n = group
                        .iter()
                        .position(|g| g.word == word && g.sender == sender)
                        .unwrap_or_else(|| {
                            group.push(Ends {
                                sender,
                                witness: (i, k),
                                row: change.row,
                                word,
                                visits: 0,
                                crossing,
                                remaining: None,
                                on: 0,
                            });
                            group.len() - 1
                        });
                    let g = &mut group[n];
                    ensure!(
                        g.crossing == crossing && g.row == change.row,
                        "inconsistent end position"
                    );
                    if let Some(r) = remaining {
                        ensure!(
                            !r.possible && *g.remaining.get_or_insert(r) == r,
                            "different surviving places"
                        );
                        g.on |= bit;
                    }
                    g.visits |= bit;
                }
            }
        }
        for (fact, groups) in index {
            for g in groups {
                ensure!(
                    g.visits & g.crossing == g.visits,
                    "payment on the wrong continuation"
                );
                let mut expected = g.word;
                match &mut expected.claim {
                    Claim::SelectedEnd(_) => {}
                    Claim::Release { still, .. }
                    | Claim::Returned { still, .. }
                    | Claim::Ends { still, .. }
                    | Claim::Together { still, .. }
                    | Claim::Away { still, .. } => {
                        if let Some(mut r) = g.remaining {
                            r.possible = g.on != g.visits
                                || !remaining::throughout(
                                    &self.visits,
                                    g.witness,
                                    g.crossing & !g.visits,
                                    r.place,
                                )?;
                            *still = Some(r);
                        }
                    }
                    _ => unreachable!(),
                }
                let mut left = g.visits;
                while left != 0 {
                    let bit = 1 << left.trailing_zeros();
                    self.payments
                        .due
                        .insert((fact, bit), (g.visits, g.crossing));
                    expected_words.insert((fact, bit), expected.claim.clone());
                    left ^= bit;
                }
            }
        }
        // Check each incidence against the owner and preserve the
        // local ID for the independent geometry and endpoint checks.
        for (i, v) in self.visits.iter_mut().enumerate() {
            let qualify = |w: &mut Sentence| -> Result<()> {
                let mark = w.printed(&v.history);
                let key = (mark.fact, 1 << i);
                ensure!(
                    original.get(&key) == Some(&mark),
                    "release disagrees with owner"
                );
                w.claim = expected_words[&key].clone();
                Ok(())
            };
            for c in &mut v.c.columns {
                for d in &mut c.changes {
                    if matches!(d.words[0].fact, Fact::Release(_)) {
                        qualify(&mut d.words[0])?;
                    }
                }
            }
            for tr in v.c.transfers.values_mut() {
                if matches!(tr.word.fact, Fact::ReleaseAt(..)) {
                    qualify(&mut tr.word)?;
                }
            }
        }
        Ok(())
    }
}

// Check the pairs of incidences with their own sites first, including
// all the supplying writes discovered by contract::loans. A common
// call has just one reservation and one return on all its visits.
impl Family<'_> {
    pub(super) fn calls(&mut self) -> Result<()> {
        use crate::steps::words::Readers;
        let mut groups = BTreeMap::<usize, Vec<(usize, Id, Slot)>>::new();
        for (v, visit) in self.visits.iter().enumerate() {
            for (&id, t) in &visit.c.transfers {
                if !matches!(t.word.claim, Claim::CallBorrow { .. }) {
                    continue;
                }
                let Subject::Slot(s) = t.from else {
                    bail!("unnamed borrower")
                };
                let mut dots = visit.c.columns[s]
                    .changes
                    .iter()
                    .filter(|d| d.words[0].printed(&visit.history).fact == t.word.fact);
                let d = dots.next().context("no borrowing dot")?;
                ensure!(
                    dots.next().is_none()
                        && d.words.len() == 1
                        && d.words[0].printed(&visit.history) == t.word,
                    "borrow on wrong dot"
                );
                groups
                    .entry(t.word.sites[0].start)
                    .or_default()
                    .push((v, id, s));
            }
        }
        for entries in groups.into_values() {
            let (first, i, _) = entries[0];
            let mut common = self.visits[first].c.transfers[&i].word.clone();
            let mut same = true;
            let mut who = vec![];
            let mut still_there = 0;
            let mut place = None;
            for &(v, id, _) in &entries {
                let w = &self.visits[v].c.transfers[&id].word;
                ensure!(
                    w.fact == common.fact && w.sites[..2] == common.sites[..2],
                    "different call identities"
                );
                let mut key = w.claim.clone();
                let Claim::CallBorrow { readers, still, .. } = &mut key else {
                    bail!("wrong role")
                };
                let Claim::CallBorrow {
                    readers: base,
                    still: after,
                    ..
                } = &common.claim
                else {
                    unreachable!()
                };
                same &= readers == base;
                if let Some(Readers::Present { holders, .. }) = readers {
                    who.extend_from_slice(holders);
                }
                if let Some(p) = *still {
                    ensure!(
                        *place.get_or_insert(p) == p,
                        "different borrowed places after a call"
                    );
                    still_there += 1;
                }
                *readers = base.clone();
                *still = *after;
                ensure!(key == common.claim, "different calls on a common arrow");
                common = common.with_sites(&w.sites);
            }
            let Claim::CallBorrow { readers, still, .. } = &mut common.claim else {
                unreachable!()
            };
            if !same {
                who.sort();
                who.dedup();
                ensure!(!who.is_empty(), "no prior demand");
                *readers = Some(Readers::Possible(who));
            }
            *still = place.map(|mut r| {
                r.possible = still_there < entries.len();
                r
            });
            for (v, id, s) in entries {
                let visit = &mut self.visits[v];
                let dot = visit.c.columns[s]
                    .changes
                    .iter_mut()
                    .find(|d| d.words[0].printed(&visit.history).fact == common.fact)
                    .unwrap();
                dot.words[0].claim = common.claim.clone();
                dot.words[0].sites = common.sites.clone();
                visit.c.transfers.get_mut(&id).unwrap().word = common.clone();
            }
        }
        Ok(())
    }
}

// No choice is selected at a common brace. Partition by the actual
// names and pending calls which keep a restriction there. Verify the
// per-visit lengths in geometry and their total at the visible dot.
pub(super) fn survivors(
    s: Slot,
    ways: Ways,
    storage: Vec<(Ways, Sentence)>,
) -> Result<Vec<Sentence>> {
    let mut classes = BTreeMap::<_, Vec<_>>::new();
    for (bit, w) in storage {
        let Fact::StorageAt(slot, n) = w.fact else {
            bail!("wrong end")
        };
        let Claim::Survives {
            possible: false,
            owners,
            held,
            waiting,
            ..
        } = &w.claim
        else {
            bail!("wrong extra claim")
        };
        ensure!(
            slot == s && n > 0 && bit & ways == bit && owners.len() == 1,
            "wrong payment at storage death"
        );
        classes
            .entry((held.clone(), waiting.clone()))
            .or_default()
            .push((bit, n, w));
    }
    let mut ordered = Vec::new();
    for ((held, waiting), terms) in classes {
        let mut sites = Vec::new();
        let mut owners = Vec::new();
        let mut lengths = BTreeSet::new();
        let mut lifetime = false;
        let mut total = 0;
        let mut support = 0;
        for (bit, n, word) in terms {
            ensure!(bit & support == 0, "overlapping payments");
            support |= bit;
            total += n;
            lengths.insert(n);
            let Claim::Survives {
                owners: names,
                lifetime: just_region,
                ..
            } = word.claim
            else {
                unreachable!()
            };
            lifetime |= just_region;
            for name in names {
                if !owners.contains(&name) {
                    owners.push(name);
                }
            }
            for site in word.sites {
                if !sites.contains(&site) {
                    sites.push(site);
                }
            }
        }
        let possible = support != ways;
        let fact = if !possible && lengths.len() == 1 {
            Fact::StorageAt(s, *lengths.first().unwrap())
        } else {
            Fact::StorageOn(s, total, support)
        };
        let claim = Claim::Survives {
            owners,
            lifetime,
            held,
            waiting,
            possible,
        };
        ordered.push((support.trailing_zeros(), Sentence { fact, claim, sites }));
    }
    ordered.sort_by_key(|p| p.0);
    Ok(ordered.into_iter().map(|p| p.1).collect())
}
