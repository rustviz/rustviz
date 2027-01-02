//! Recover the complete visit list of each payment from the owners.
//! Check even the links that differ between the paying visits.
use super::*;
use crate::steps::words::{Coverage, EndCause, Readers};

#[derive(Clone, Copy)]
pub(in crate::steps::audit::marks::branch) struct Payment {
    owner: Slot,
    pub visits: Ways,
    pub arrows: Ways,
    pub crossing: Ways,
}

impl Payment {
    pub(in crate::steps::audit::marks::branch) fn at(self, slot: Slot) -> Ways {
        if slot == self.owner {
            self.visits
        } else {
            self.arrows
        }
    }
}

#[derive(Default)]
pub(in crate::steps::audit::marks::branch) struct Payments {
    due: BTreeMap<(Fact, Ways), Payment>,
}

impl Payments {
    pub(in crate::steps::audit::marks::branch) fn get(
        &self,
        key: Fact,
        bit: Ways,
    ) -> Result<Payment> {
        self.due
            .get(&(key, bit))
            .copied()
            .context("no such end on this visit")
    }
}

impl Visit<'_> {
    pub(super) fn caption(&self, s: Slot, w: &Sentence) -> Result<Sentence> {
        if let Fact::Release(k) = w.fact {
            let (raw, expected) = self.returns.get(&k).context("unassigned release")?;
            ensure!(
                w.printed(&self.history) == *raw,
                "release disagrees with owner"
            );
            if self
                .c
                .places
                .column(self.history.shared.loans[&self.history.shared.ends[k].issue].place())
                != s
            {
                let t = self
                    .c
                    .transfers
                    .get(&(self.history.events.len() + k))
                    .context("sender without arrow")?;
                ensure!(
                    t.from == Subject::Slot(s) && t.word.fact == expected.fact,
                    "other sending column"
                );
                return Ok(t.word.clone());
            }
            return Ok(expected.clone());
        }
        Ok(w.printed(&self.history))
    }
}

struct Ends {
    place: (usize, Slot, history::Access),
    witness: (usize, Id),
    word: Sentence,
    row: usize,
    visits: Ways,
    arrows: Ways,
    crossing: Ways,
    remaining: remaining::Statements,
    // The local end and all its original evidence on each arrival.
    parts: BTreeMap<usize, (Id, Sentence)>,
}

impl Ends {
    fn sentence(&self, support: Ways, identify: bool) -> Result<Sentence> {
        ensure!(
            support != 0 && support & self.visits == support,
            "no actual evidence"
        );
        let mut expected = self.word.clone();
        let partial = self.arrows != 0 && self.arrows != self.visits;
        if partial || self.parts.values().any(|(_, w)| w.sites != expected.sites) {
            let Fact::ReleaseAt(site, anchor) = expected.fact else {
                bail!("not a payment")
            };
            expected.fact = Fact::ReleaseOn(site, anchor, 1 << self.witness.0);
            expected.sites.clear();
        }
        // Read the incidences of this particular glyph, in visit
        // order. The owner can have more of them than the arrow.
        let mut lines = BTreeSet::new();
        let mut bits = support;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let (_, part) = self.parts.get(&i).context("no evidence on one visit")?;
            ensure!(
                part.sites[0] == self.word.sites[0] && !part.sites[1..].contains(&part.sites[0]),
                "ambiguous payment links"
            );
            if matches!(expected.fact, Fact::ReleaseOn(..)) {
                expected.sites.extend_from_slice(&part.sites);
            }
            lines.insert(part.sites[1].first);
        }
        if let Claim::Release {
            why,
            issued,
            still,
            arguments,
            ..
        } = &mut expected.claim
        {
            // A narrower arrow still describes the same payment.
            // Check the claim about the argument on all its dots.
            let mut inputs = BTreeSet::new();
            for (_, part) in self.parts.values() {
                let Claim::Release { arguments, .. } = &part.claim else {
                    bail!("release without a reason")
                };
                inputs.insert(arguments);
            }
            if inputs.len() == 1 {
                *arguments = inputs.pop_first().unwrap().clone();
            }
            if identify || matches!(why, EndCause::Reassigned(None)) {
                *issued = lines.into_iter().collect();
            }
            *still = self.remaining.sentence(self.crossing, support);
        }
        Ok(expected)
    }
}

impl Family<'_> {
    pub(super) fn collect_ends(&mut self, f: &Function) -> Result<()> {
        let mut index = BTreeMap::<_, Vec<Ends>>::new();
        let all = self
            .visits
            .iter()
            .enumerate()
            .fold(0, |w, (i, _)| w | (1 << i));
        for (i, v) in self.visits.iter().enumerate() {
            let bit = 1 << i;
            let h = &v.history;
            for (s, col) in v.c.columns.iter().enumerate() {
                for change in &col.changes {
                    let Fact::Release(k) = change.words[0].fact else {
                        continue;
                    };
                    let end = &h.shared.ends[k];
                    if v.c.places.column(h.shared.loans[&end.issue].place()) != s {
                        continue;
                    }
                    let raw = change.words[0].printed(h);
                    let mut word = raw.clone();
                    let (access, remaining) = match &mut word.claim {
                        Claim::SelectedEnd(_) => (history::Access::SHARED, None),
                        Claim::Release {
                            access,
                            still,
                            issued,
                            arguments,
                            ..
                        } => {
                            issued.clear();
                            *arguments = None;
                            (*access, still.take())
                        }
                        _ => bail!("wrong payment"),
                    };
                    let inner = match end.point {
                        history::End::Entry { turn, .. } => Some(&h.turns[turn]),
                        history::End::Use(last) => h
                            .turns
                            .iter()
                            .rev()
                            .find(|t| (t.start..t.end).contains(&last.after)),
                    };
                    let crossing =
                        inner.map_or(all, |t| self.forks[&t.fork.test.start].choices[t.arm]);
                    let place = h.shared.loans[&end.issue].place();
                    let group = index.entry((v.c.release_class[k], place)).or_default();
                    let n = group
                        .iter()
                        .position(|g| {
                            g.word.claim == word.claim && g.word.sites[0] == word.sites[0]
                        })
                        .unwrap_or_else(|| {
                            group.push(Ends {
                                place: (v.c.release_class[k].0, s, access),
                                witness: (i, k),
                                row: change.row,
                                word,
                                visits: 0,
                                arrows: 0,
                                crossing,
                                remaining: remaining::Statements::default(),
                                parts: BTreeMap::new(),
                            });
                            group.len() - 1
                        });
                    let g = &mut group[n];
                    ensure!(
                        g.crossing == crossing && g.row == change.row,
                        "inconsistent end position"
                    );
                    ensure!(
                        g.parts.insert(i, (k, raw)).is_none(),
                        "two payments in the same position"
                    );
                    if let Some(r) = remaining {
                        g.remaining.read(i, &r)?;
                    }
                    if let Some(t) = v.c.transfers.get(&(h.events.len() + k)) {
                        ensure!(t.to == Subject::Slot(s), "wrong returning destination");
                        g.arrows |= bit;
                    }
                    g.visits |= bit;
                }
            }
        }
        let mut once = BTreeSet::new();
        let mut repeated = BTreeSet::new();
        for g in index.values().flatten() {
            if !once.insert(g.place) {
                repeated.insert(g.place);
            }
        }
        for mut g in index.into_values().flatten() {
            ensure!(
                g.visits & g.crossing == g.visits,
                "payment on the wrong continuation"
            );
            g.remaining
                .extend(f, &self.visits, g.witness, g.crossing & !g.visits)?;
            let who = Payment {
                owner: g.place.1,
                visits: g.visits,
                arrows: g.arrows,
                crossing: g.crossing,
            };
            let identify = repeated.contains(&g.place);
            let expected = g.sentence(g.visits, identify)?;
            let sender = (g.arrows != 0)
                .then(|| g.sentence(g.arrows, identify))
                .transpose()?;
            for (i, (k, raw)) in g.parts {
                let v = &mut self.visits[i];
                ensure!(
                    self.payments
                        .due
                        .insert((expected.fact, 1 << i), who)
                        .is_none(),
                    "duplicate payment"
                );
                // Keep local release identities in the changes for geometry.
                // Each incidence must have its own original evidence first.
                let id = v.history.events.len() + k;
                if let Some(t) = v.c.transfers.get_mut(&id) {
                    ensure!(
                        t.word == raw && v.c.printed.remove(&raw.fact) == Some(id),
                        "release disagrees with owner"
                    );
                    ensure!(
                        v.c.printed.insert(expected.fact, id).is_none(),
                        "ambiguous returning arrow"
                    );
                    t.word = sender.clone().context("extra returning arrow")?;
                }
                ensure!(
                    v.returns.insert(k, (raw, expected.clone())).is_none(),
                    "two captions for one release"
                );
            }
        }
        Ok(())
    }
}

// Count support by owner, then project each arrival onto just
// those owners whose presence varies. Keep an empty projection.
pub(super) fn owner_groups(sets: &[Vec<String>]) -> (Vec<String>, Vec<Vec<String>>) {
    let mut count = BTreeMap::new();
    for labels in sets {
        for name in labels {
            *count.entry(name).or_insert(0) += 1;
        }
    }
    let all = sets.len();
    let common = sets[0]
        .iter()
        .filter(|x| count[x] == all)
        .cloned()
        .collect::<Vec<_>>();
    let rest = sets
        .iter()
        .map(|set| {
            set.iter()
                .filter(|x| count[x] != all)
                .cloned()
                .collect::<BTreeSet<_>>()
        })
        .collect::<BTreeSet<_>>();
    let options = rest
        .into_iter()
        .filter(|s| !s.is_empty() || common.len() != count.len())
        .map(|s| s.into_iter().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    (common, options)
}

impl Family<'_> {
    // Regroup by the written expression after checking the result,
    // its required positions and the individual visit's owners. A
    // label is unconditional exactly when it has full support. Keep
    // the remaining simultaneous requirements together by arrival.
    pub(super) fn results(&mut self, f: &Function) -> Result<()> {
        let mut visits = BTreeMap::<_, Vec<Vec<String>>>::new();
        for v in &self.visits {
            for &call in v.history.shared.results.keys() {
                let names = v.history.result_owners(f, call)?;
                visits
                    .entry(v.c.calls[&call].1.bounds())
                    .or_default()
                    .push(names);
            }
        }
        let mut groups = BTreeMap::new();
        for (site, sets) in visits {
            groups.insert(site, owner_groups(&sets));
        }
        for v in &mut self.visits {
            let c = &mut v.c;
            for w in c
                .transfers
                .values_mut()
                .flat_map(|t| std::iter::once(&mut t.word).chain(&mut t.sign))
                .chain(c.free.values_mut().map(|s| &mut s.word))
                .chain(
                    c.columns
                        .iter_mut()
                        .flat_map(|col| &mut col.changes)
                        .flat_map(|d| &mut d.words),
                )
            {
                if let Claim::ReferenceResult {
                    owners,
                    alternatives,
                    ..
                } = &mut w.claim
                {
                    let first = w.sites.first().context("missing result expression")?;
                    let (always, options) = groups
                        .get(&first.bounds())
                        .context("missing result visit")?;
                    owners.clone_from(always);
                    alternatives.clone_from(options);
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
    // The individual contracts give the distinct loan counts.
    // Recover the reader declarations from the actual receipts,
    // and compare the visit lists of each declaration separately.
    fn prior(&self, f: &Function, entries: &[(usize, Id, Slot)]) -> Result<Option<Readers>> {
        let mut appearances = BTreeMap::<Slot, Vec<usize>>::new();
        let mut counts = BTreeSet::new();
        let mut bound = false;
        let mut facts = BTreeMap::<(String, String), Ways>::new();
        let mut projected = false;
        let mut explanations = Vec::new();
        for &(v, k, _) in entries {
            let visit = &self.visits[v];
            let h = &visit.history;
            let Claim::CallBorrow { readers, .. } = &visit.c.transfers[&k].word.claim else {
                bail!("not a call borrow")
            };
            let Some(demands) = h.shared.at_reservation.get(&k) else {
                ensure!(readers.is_none(), "extra demand at reservation");
                continue;
            };
            let (holders, loans, lifetime) = match readers {
                Some(Readers::Present {
                    holders,
                    loans,
                    lifetime,
                }) => (Some(holders), loans, lifetime),
                Some(Readers::Places {
                    holders,
                    loans,
                    lifetime,
                    targets,
                }) => {
                    ensure!(
                        targets.len() == demands.len() && holders.len() == demands.len(),
                        "missing prior readers"
                    );
                    projected = true;
                    (None, loans, lifetime)
                }
                _ => bail!("missing demand at reservation"),
            };
            explanations.push(readers.as_ref().unwrap());
            let mut slots = BTreeSet::new();
            for d in demands {
                let receipt = match d.by {
                    history::Holder::Named { receipt, .. }
                    | history::Holder::Lifetime {
                        receipt: Some(receipt),
                        argument: None,
                        ..
                    } => receipt,
                    _ => bail!("missing reader's reference"),
                };
                let slot = h.shared.references[&receipt].slot;
                slots.insert(slot);
                let place = h.borrowed_label(f, d.issue)?;
                *facts
                    .entry((place, f.bindings[slot].label.clone()))
                    .or_default() |= 1 << v;
            }
            ensure!(
                !slots.is_empty()
                    && holders
                        .is_none_or(|names| slots.iter().map(|&s| &f.bindings[s].label).eq(names)),
                "different readers before activation"
            );
            counts.insert(*loans);
            bound |= *lifetime;
            for s in slots {
                appearances.entry(s).or_default().push(v);
            }
        }
        if projected {
            if explanations.len() == entries.len()
                && explanations.iter().all(|&w| w == explanations[0])
            {
                return Ok(Some(explanations[0].clone()));
            }
            let arrivals = entries.iter().fold(0, |mask, (v, ..)| mask | (1u64 << v));
            return Ok(Some(Readers::Varying {
                terms: facts
                    .into_iter()
                    .map(|((place, who), on)| (Coverage { arrivals, on }, place, who))
                    .collect(),
            }));
        }
        if appearances.is_empty() {
            return Ok(None);
        }
        let mut classes = Vec::<(Vec<usize>, Vec<String>)>::new();
        for (slot, visits) in appearances {
            let name = f.bindings[slot].label.clone();
            if let Some((_, names)) = classes.iter_mut().find(|(on, _)| *on == visits) {
                names.push(name);
            } else {
                classes.push((visits, vec![name]));
            }
        }
        let all = entries.iter().fold(0, |on, (v, ..)| on | 1u64 << v);
        Ok(Some(
            if classes.len() == 1 && classes[0].0.len() == entries.len() && counts.len() == 1 {
                Readers::Present {
                    holders: classes.pop().unwrap().1,
                    loans: *counts.first().unwrap(),
                    lifetime: bound,
                }
            } else {
                Readers::Across {
                    groups: classes
                        .into_iter()
                        .map(|(visits, names)| {
                            let on = visits.into_iter().fold(0, |on, v| on | 1u64 << v);
                            (Coverage { arrivals: all, on }, names)
                        })
                        .collect(),
                }
            },
        ))
    }

    pub(super) fn calls(&mut self, f: &Function) -> Result<()> {
        let mut groups = BTreeMap::<_, Vec<(usize, Id, Slot)>>::new();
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
                    .entry(t.word.sites[0].bounds())
                    .or_default()
                    .push((v, id, s));
            }
        }
        for entries in groups.into_values() {
            let (first, i, _) = entries[0];
            let mut common = self.visits[first].c.transfers[&i].word.clone();
            let prior = self.prior(f, &entries)?;
            let mut positions = BTreeSet::new();
            let mut statements = remaining::Statements::default();
            let mut arrivals = 0u64;
            for &(v, id, _) in &entries {
                arrivals |= 1 << v;
                let w = &self.visits[v].c.transfers[&id].word;
                ensure!(
                    w.fact == common.fact && w.sites[..2] == common.sites[..2],
                    "different call identities"
                );
                let mut key = w.claim.clone();
                let Claim::CallBorrow {
                    readers,
                    still,
                    argument,
                    ..
                } = &mut key
                else {
                    bail!("wrong role")
                };
                let Claim::CallBorrow {
                    readers: base,
                    argument: number,
                    still: after,
                    ..
                } = &common.claim
                else {
                    unreachable!()
                };
                if let Some(p) = still.as_ref() {
                    statements.read(v, p)?;
                }
                positions.insert(*argument);
                *argument = *number;
                *readers = base.clone();
                *still = after.clone();
                ensure!(key == common.claim, "different calls on a common arrow");
                common = common.with_sites(&w.sites);
            }
            let Claim::CallBorrow {
                readers,
                still,
                argument,
                ..
            } = &mut common.claim
            else {
                unreachable!()
            };
            if positions.len() != 1 {
                *argument = None;
            }
            *readers = prior;
            *still = statements.sentence(arrivals, arrivals);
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
