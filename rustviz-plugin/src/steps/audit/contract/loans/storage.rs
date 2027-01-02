//! All the reasons for continuing to require the object when
//! the intermediate pointer goes away. The record here is local.
//! A single payment may have several users, and a demand may
//! account for a loan on the object without a payment on *p.
use super::*;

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
    sources: BTreeMap<Id, Site>,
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
        for (&id, &token) in &self.sources {
            let own = self.payments.contains(&id);
            let needed = readers.clone().any(|u| {
                u.evidence.contains(&id) && (own || u.evidence.is_disjoint(&self.payments))
            });
            if needed || payment && (own || self.payments.is_empty() || self.roots.len() > 1) {
                sites.push(token);
            }
        }
        sites.extend(readers.map(|u| u.at));
        sites
    }

    pub fn subjects(&self, f: &Function) -> Vec<Option<String>> {
        self.roots
            .iter()
            .map(|&(root, _)| {
                let b = &f.bindings[root];
                match b.ty {
                    Kind::Mutable(_) => None,
                    _ => Some(b.label.clone()),
                }
            })
            .collect()
    }

    fn account(&self, f: &Function, fact: Fact) -> Sentence {
        let mut held = vec![];
        let mut waiting = vec![];
        let mut used = true;
        for (&key, u) in &self.users {
            if !u.actual {
                used = false;
            }
            if matches!(key, KeptBy::Call(_) | KeptBy::Construction(_)) && u.actual {
                waiting.push(u.name.clone());
            } else {
                held.push(u.name.clone());
            }
        }
        let keys = self.users.keys().copied().collect::<Vec<_>>();
        let claim = Claim::Survives {
            how: Survival::Certain {
                owners: vec![self.subjects(f)],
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
            Holder::Result => {
                return Ok((
                    KeptBy::Result,
                    User {
                        name: "the result".into(),
                        at: self.f.return_type.context("missing result declaration")?,
                        actual: false,
                        evidence: BTreeSet::new(),
                    },
                ))
            }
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
                        && h.shared.holder_slot(receipt) == slot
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
            Holder::Contribution { operand, build } => {
                let Action::Build { ref shape, .. } = h.events[build].action else {
                    bail!("missing construction")
                };
                ensure!(operand < at && at < build, "inactive contribution");
                let name = c
                    .builds
                    .get(&build)
                    .context("missing construction")?
                    .label
                    .clone();
                return Ok((
                    KeptBy::Construction(shape.head.start),
                    User {
                        name,
                        at: shape.head,
                        actual: true,
                        evidence: BTreeSet::new(),
                    },
                ));
            }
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
            let mut users = BTreeMap::<KeptBy, User>::new();
            let mut sources = BTreeMap::new();
            for (&i, holders) in across {
                for k in h.paths[&i]
                    .iter()
                    .filter(|k| h.shared.loans[k].parents.is_empty())
                {
                    let base = &h.shared.loans[k];
                    let root = h.targets.get(&base.receipt).copied().unwrap_or(base.owner);
                    ensure!(
                        matches!(self.f.bindings[root].ty, Kind::Value(_))
                            || root < self.f.parameters,
                        "unidentified referent"
                    );
                    roots.insert((root, base.owner));
                }
                let Action::Borrow { source, .. } = h.events[i].action else {
                    bail!("no issue")
                };
                sources.insert(i, source.token);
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
                let inputs = &h.shared.results[&call];
                ensure!(
                    inputs.len() == roots.len()
                        && inputs.iter().all(|k| {
                            let s = h.shared.loans[k].owner;
                            roots.contains(&(s, s)) && across.contains_key(k)
                        }),
                    "different loans at pointer close"
                );
            }
            let mut record = After {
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
