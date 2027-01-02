//! All the reasons for continuing to require the object when
//! the intermediate pointer goes away. The record here is local.
//! A single payment may have several users, and a demand may
//! account for a loan on the object without a payment on *p.
use super::*;
use crate::steps::words::Lent;

pub(in crate::steps::audit) struct User {
    pub name: String,
    at: Site,
    evidence: BTreeSet<Id>,
    pub actual: bool,
}

pub(in crate::steps::audit) struct After {
    pub roots: BTreeSet<(Slot, Slot)>,
    pub users: BTreeMap<KeptBy, User>,
    pub payments: BTreeSet<Id>,
    sources: BTreeMap<Id, Vec<Site>>,
    borrowed: Lent,
}

impl After {
    pub fn sites(&self, f: &Function, keys: &[KeptBy], payment: bool) -> Vec<Site> {
        let readers = keys.iter().map(|k| &self.users[k]);
        let mut sites = vec![];
        for &(root, place) in &self.roots {
            sites.push(f.bindings[root].token);
            if place != root {
                sites.push(f.bindings[place].token);
            }
        }
        for (&id, tokens) in &self.sources {
            let own = self.payments.contains(&id);
            let needed = readers.clone().any(|u| {
                u.evidence.contains(&id) && (own || u.evidence.is_disjoint(&self.payments))
            });
            if needed || payment && (own || self.payments.is_empty() || self.roots.len() > 1) {
                for &part in tokens {
                    if !sites.contains(&part) {
                        sites.push(part);
                    }
                }
            }
        }
        sites.extend(readers.map(|u| u.at));
        sites
    }

    pub fn subject(&self) -> &Lent {
        &self.borrowed
    }
    fn account(&self, f: &Function, fact: Fact) -> Sentence {
        let mut held = vec![];
        let mut waiting = vec![];
        let mut used = true;
        for (&key, u) in &self.users {
            if !u.actual {
                used = false;
            }
            if matches!(key, KeptBy::Call(_)) && u.actual {
                waiting.push(u.name.clone());
            } else {
                held.push(u.name.clone());
            }
        }
        let keys = self.users.keys().copied().collect::<Vec<_>>();
        let claim = Claim::Survives {
            how: Survival::Certain {
                owners: vec![self.borrowed.clone()],
                used,
            },
            held,
            waiting,
        };
        let sites = self.sites(f, &keys, true);
        Sentence::at(fact, claim, sites[0]).with_sites(&sites[1..])
    }
}

impl Loans<'_> {
    fn user(&self, c: &Contract, at: Id, holder: Holder) -> Result<(KeptBy, User)> {
        let h = self.h;
        let (slot, actual) = match holder {
            Holder::Named { slot, receipt } => {
                // The arm can install the destination before the
                // close. Even with no written uses the initializer
                // inspection after the join still needs that receipt.
                let inspected = h.last.get(&receipt).is_some_and(|&k| {
                    k > at
                        && h.value_last.get(&receipt) == Some(&k)
                        && h.events[k].action == Action::Inspect { slot, receipt }
                });
                ensure!(
                    receipt < at
                        && h.shared
                            .references
                            .get(&receipt)
                            .is_some_and(|r| r.slot == slot)
                        && (h.named_after(receipt, at) || inspected),
                    "missing later demand for this receipt"
                );
                let value = h.value_last.get(&receipt).is_some_and(|&k| {
                    k > at && !matches!(h.events[k].action, Action::Inspect { .. })
                });
                (slot, value)
            }
            Holder::Lifetime {
                slot,
                argument: None,
                ..
            }
            | Holder::Parameter { slot } => (slot, false),
            Holder::Argument { operand, call }
            | Holder::Lifetime {
                argument: Some((operand, call)),
                ..
            } => {
                ensure!(operand < at && at < call, "inactive operand at close");
                let (name, path) = c.calls.get(&call).context("no call after retirement")?;
                let actual = matches!(holder, Holder::Argument { .. });
                return Ok((
                    KeptBy::Call(path.start),
                    User {
                        name: name.clone(),
                        at: *path,
                        actual,
                        evidence: BTreeSet::new(),
                    },
                ));
            }
            _ => bail!("missing carrier at storage death"),
        };
        let b = &self.f.bindings[slot];
        Ok((
            KeptBy::Name(slot),
            User {
                name: b.label.clone(),
                at: b.token,
                actual,
                evidence: BTreeSet::new(),
            },
        ))
    }

    pub(super) fn storage(&self, c: &mut Contract) -> Result<BTreeMap<Slot, Sentence>> {
        let h = self.h;
        let mut runs = BTreeMap::<_, Vec<_>>::new();
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Some(Holder::Storage { slot, .. }) = end.last().map(|u| u.by) {
                runs.entry(slot).or_default().push(id)
            }
        }
        let mut out = BTreeMap::new();
        for (&at, across) in &h.shared.at_retirement {
            let Action::Retire { slot } = h.events[at].action else {
                bail!("wrong storage boundary")
            };
            let mut roots = BTreeSet::new();
            let mut places = BTreeMap::new();
            let mut original = BTreeSet::new();
            let mut users = BTreeMap::<KeptBy, User>::new();
            let mut sources = BTreeMap::new();
            for (&i, holders) in across {
                let originals = h.paths[&i]
                    .iter()
                    .copied()
                    .filter(|k| h.shared.loans[k].parents.is_empty())
                    .collect::<BTreeSet<_>>();
                let Action::Borrow { source, .. } = h.events[i].action else {
                    bail!("no issue")
                };
                let mut tokens = vec![source.token];
                if let Some((_, selected)) = h.events[i].action.selection() {
                    tokens.extend(selected.tokens());
                }
                for outer in originals {
                    original.insert(outer);
                    let base = &h.shared.loans[&outer];
                    let root = h
                        .shared
                        .targets
                        .get(&base.receipt)
                        .map_or(base.owner, |o| o.root);
                    ensure!(
                        matches!(self.f.bindings[root].ty, Kind::Value(_))
                            || root < self.f.parameters,
                        "unidentified referent"
                    );
                    roots.insert((root, base.owner));
                    let b = &self.f.bindings[base.owner];
                    let name = if let Some((p, selected)) = h.events[outer].action.selection() {
                        ensure!(base.field == Some(selected.index), "wrong continuing field");
                        if i != outer {
                            tokens.push(p.token);
                            tokens.extend(selected.tokens());
                        }
                        Some(crate::steps::audit::part(
                            &b.label,
                            &b.members[selected.index].name,
                        ))
                    } else {
                        ensure!(base.field.is_none(), "missing continuing field");
                        if matches!(b.ty, Kind::Mutable(_)) {
                            None
                        } else {
                            Some(b.label.clone())
                        }
                    };
                    ensure!(
                        places
                            .insert((root, base.owner, base.field), name.clone())
                            .is_none_or(|old| old == name),
                        "different owner of grant"
                    );
                }
                sources.insert(i, tokens);
                for &holder in holders {
                    ensure!(
                        h.through_use
                            .get(&(i, holder))
                            .is_some_and(|&end| end > (at, usize::MAX)),
                        "no continuing demand for this issue"
                    );
                    let (key, need) = self.user(c, at, holder)?;
                    let actual = need.actual;
                    let user = users.entry(key).or_insert(need);
                    user.evidence.insert(i);
                    user.actual |= actual;
                }
            }
            ensure!(!roots.is_empty(), "missing roots behind a closing pointer");
            // Multiple roots must all be inputs to the very call
            // that supplied the last receipt of this pointer.
            if roots.len() > 1 {
                let last = h
                    .shared
                    .references
                    .range(..at)
                    .rev()
                    .find(|(_, r)| r.slot == slot)
                    .context("missing closing pointer")?
                    .1;
                let call = match last.origin {
                    Origin::Result(call) => call,
                    Origin::Issue(k) => {
                        *h.returned_by.get(&k).context("no call behind reborrow")?
                    }
                    _ => bail!("multiple roots without a call"),
                };
                let inputs = h.shared.results[&call]
                    .iter()
                    .flat_map(|k| h.paths[k].iter().copied())
                    .filter(|k| h.shared.loans[k].parents.is_empty())
                    .collect::<BTreeSet<_>>();
                ensure!(
                    inputs == original && inputs.iter().all(|k| across.contains_key(k)),
                    "different loans at pointer close"
                );
            }
            // A parameter can have several independent outstanding
            // grants at death, one to the whole and one to a part.
            // Name both through the local that issued them.
            let parts = places.len() > 1 && roots.len() == 1;
            let borrowed = places
                .into_iter()
                .map(|((_, local, _), name)| {
                    name.or_else(|| parts.then(|| format!("*{}", self.f.bindings[local].label)))
                })
                .collect();
            let mut record = After {
                borrowed,
                roots,
                users,
                sources,
                payments: BTreeSet::new(),
            };
            if let Some(ids) = runs.remove(&slot) {
                let first = ids[0];
                for (offset, &id) in ids.iter().enumerate() {
                    let end = &h.shared.ends[id];
                    ensure!(
                        id == first + offset
                            && completion(h, end) == (at, usize::MAX)
                            && record.sources.contains_key(&end.issue)
                            && record.payments.insert(end.issue),
                        "wrong storage run"
                    );
                }
                out.insert(
                    slot,
                    record.account(self.f, Fact::Storage(first, ids.len())),
                );
            }
            ensure!(
                c.after.insert(slot, record).is_none(),
                "repeated closing run"
            );
        }
        ensure!(runs.is_empty(), "storage ends without a continuing demand");
        Ok(out)
    }
}
