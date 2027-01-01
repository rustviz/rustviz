//! Derive the possible explanations at a written break from the
//! individually checked obligations. Keep the actual permission
//! separate from one lost only by making the proposed edit.
use super::*;
use crate::steps::words::{Across, BorrowKind, Borrowing, Change, Keeper, Obstruction, Referent};

pub(in crate::steps::audit::marks) struct Gap {
    pub ways: Ways,
    pub first: usize,
    pub last: usize,
    pub state: Access,
    pub actual: Access,
    pub word: Sentence,
}

// Group all the proposed questions, even on omitted columns. Use
// local reasons to assemble the ordered links. Keep every premise
// for the separate check of what the joined sentence asserts.
struct Arrivals<'a> {
    ways: Ways,
    first: usize,
    last: usize,
    state: Access,
    rights: Permissions,
    winner: Option<(String, String)>,
    selector: Option<Slot>,
    loss: Losses,
    reasons: Vec<(Ways, &'a Sentence)>,
    premises: Vec<&'a Claim>,
}

impl Gap {
    pub(in crate::steps::audit::marks) fn collect(
        file: &File,
        f: &Function,
        visits: &[(&Facts<'_>, &Contract)],
        forks: &BTreeMap<usize, Fork>,
    ) -> Result<BTreeMap<(Slot, usize), Self>> {
        let mut groups = BTreeMap::new();
        for (v, &(h, c)) in visits.iter().enumerate() {
            let bit = 1 << v;
            for (s, col) in c.columns.iter().enumerate() {
                for g in &col.intervals {
                    let (Fact::Gap(k, slot), Claim::AtBreak(_, rights)) =
                        (g.word.fact, &g.word.claim)
                    else {
                        bail!("missing interval")
                    };
                    let cut = &h.gaps[k];
                    let index = cut.active.binary_search(&s).ok().context("inactive gap")?;
                    // On a straight page the original sentence is
                    // already the conclusion except for refusals
                    // requiring the hypothetical extension test.
                    if visits.len() == 1 && cut.slots[index].interference.is_none() {
                        continue;
                    }
                    let group = groups.entry((s, g.first)).or_insert_with(|| Arrivals {
                        ways: 0,
                        first: g.first,
                        last: g.last,
                        state: g.state,
                        rights: *rights,
                        selector: cut.slots[index].hidden_by,
                        winner: cut.slots[index].hidden_by.map(|by| {
                            (
                                f.bindings[slot].spelling.clone(),
                                f.bindings[by].label.clone(),
                            )
                        }),
                        loss: Losses::default(),
                        reasons: vec![],
                        premises: vec![],
                    });
                    ensure!(
                        slot == s
                            && group.ways & bit == 0
                            && group.last == g.last
                            && group.rights == *rights
                            && group.selector == cut.slots[index].hidden_by,
                        "inconsistent edits"
                    );
                    // A hidden value on one arrival can be missing
                    // altogether on another. No editable name on either.
                    group.state = match (group.state, g.state) {
                        (x, y) if x == y => x,
                        (Access::Hidden, Access::None) | (Access::None, Access::Hidden) => {
                            Access::None
                        }
                        _ => bail!("different access to a visible slot"),
                    };
                    group.reasons.push((bit, &g.word));
                    group.premises.push(&g.word.claim);
                    group.ways |= bit;
                    group.loss.observe(bit, h, s, cut.slots[index].state)?;
                }
            }
        }
        let mut gaps = BTreeMap::new();
        for ((slot, row), group) in groups {
            let (mut word, evidence, actual) = group.word(file, f, slot, visits, forks)?;
            ensure!(word.fact == Fact::Gap(row, slot), "wrong joined question");
            check_conclusion(&f.bindings[slot], &word.claim, &group.premises, &evidence)
                .with_context(|| format!("statement for {} on L{row}", f.bindings[slot].label))?;
            if visits.len() == 1 {
                word.fact = group.reasons[0].1.fact;
            }
            if !visits[0].1.omitted.contains(&slot) {
                gaps.insert(
                    (slot, row),
                    Self {
                        ways: group.ways,
                        first: row,
                        last: group.last,
                        state: group.state,
                        actual,
                        word,
                    },
                );
            }
        }
        Ok(gaps)
    }
}

fn line(w: &Sentence) -> Result<&Line> {
    let Claim::AtBreak(line, _) = &w.claim else {
        bail!("not a question")
    };
    Ok(line)
}

impl Arrivals<'_> {
    // A written operation is certain here exactly when no other
    // alternative of a containing fork can reach this same question.
    fn certain(&self, forks: &BTreeMap<usize, Fork>, site: Site) -> bool {
        forks.values().all(|fork| {
            fork.syntax.arms.iter().zip(&fork.choices).all(|(a, w)| {
                !a.body
                    .is_some_and(|b| b.start <= site.start && site.end <= b.end)
                    || self.ways & !*w == 0
            })
        })
    }

    fn word(
        &self,
        file: &File,
        f: &Function,
        s: Slot,
        visits: &[(&Facts<'_>, &Contract)],
        forks: &BTreeMap<usize, Fork>,
    ) -> Result<(Sentence, JointEvidence, Access)> {
        let b = &f.bindings[s];
        let name = &b.label;
        let mut proof = JointEvidence::default();
        let mut output = self.reasons[0].1.clone();
        output.fact = Fact::Gap(self.first, s);
        let mut heads = BTreeMap::new();
        let mut objects = vec![];
        let mut issues = BTreeMap::new();
        let mut lifetime = false;
        let mut last = BTreeSet::new();
        let mut witness = None;
        let mut all_loans = true;
        let mut groups = Vec::<(String, bool, Option<(Change, usize)>)>::new();
        let mut causes = BTreeMap::new();
        let mut obstructions = vec![];
        let mut restrictions = vec![];
        let mut sources = Vec::new();
        let mut keepers = Vec::<(Keeper, Ways)>::new();
        let mut several = false;
        for (n, &(bit, w)) in self.reasons.iter().enumerate() {
            let h = visits[bit.trailing_zeros() as usize].0;
            let Fact::Gap(k, subject) = w.fact else {
                bail!("not an interval")
            };
            ensure!(
                s == subject && h.gaps[k].first == self.first,
                "wrong question"
            );
            let g = &h.gaps[k];
            let a = &g.slots[g.active.binary_search(&s).unwrap()];
            ensure!(
                *witness.get_or_insert(a.interference.as_deref()) == a.interference.as_deref(),
                "inconsistent witness"
            );
            output = output.with_sites(&w.sites);
            if reference(&b.ty) && self.selector.is_none() && a.invalid.is_none() {
                if let State::Full(r) = a.state {
                    let target = if let Some(&root) = h.targets.get(&r) {
                        let owner = &f.bindings[root];
                        if !objects.contains(&owner.token) {
                            objects.push(owner.token);
                        }
                        match line(w)? {
                            Line::Reference(_, value) | Line::MutableReference(_, value) => {
                                value.clone()
                            }
                            _ => match &owner.ty {
                                Kind::Shared(t) | Kind::Mutable(t) if root < f.parameters => {
                                    Referent::External(t.clone(), owner.label.clone())
                                }
                                Kind::Value(_) => Referent::Local(owner.label.clone()),
                                _ => Referent::Received(owner.label.clone()),
                            },
                        }
                    } else {
                        ensure!(
                            h.shared.references[&r].origin == history::Origin::Literal,
                            "invented literal"
                        );
                        Referent::Literal
                    };
                    if !proof.targets.contains(&target) {
                        proof.targets.push(target);
                    }
                    if let history::Origin::Issue(i) = h.shared.references[&r].origin {
                        let Action::Borrow { source, .. } = h.events[i].action else {
                            bail!("missing source")
                        };
                        heads.insert(source.token.start, source.token);
                    }
                }
            }
            match line(w)? {
                Line::Borrowed {
                    restriction,
                    holders,
                    several: many,
                    until,
                    ..
                } => {
                    restrictions.extend_from_slice(&w.sites);
                    ensure!(until.len() == 1, "missing last demand");
                    last.insert(until[0]);
                    several |= many;
                    lifetime |= restriction.lifetime;
                    for d in &a.demands {
                        let Action::Borrow { source, .. } = h.events[d.issue].action else {
                            bail!("missing demand")
                        };
                        issues.insert(source.token.start, source.token);
                    }
                    let shared = holders.iter().map(|x| (x, BorrowKind::Shared));
                    let others = restriction
                        .mutable
                        .iter()
                        .flat_map(|(names, k)| names.iter().map(|x| (x, *k)));
                    for (x, kind) in shared.chain(others) {
                        let access = Borrowing {
                            kind,
                            through: restriction.through,
                        };
                        let i = keepers
                            .iter()
                            .position(|(k, _)| k.name == *x && k.access == access)
                            .unwrap_or_else(|| {
                                let i = keepers.len();
                                keepers.push((
                                    Keeper {
                                        name: x.clone(),
                                        access,
                                        possible: false,
                                        lifetime: false,
                                        indirect: false,
                                    },
                                    0,
                                ));
                                i
                            });
                        keepers[i].1 |= bit;
                        keepers[i].0.indirect |=
                            kind == BorrowKind::Mutable && restriction.indirect;
                        keepers[i].0.lifetime |= restriction.lifetime;
                    }
                }
                Line::Invalid {
                    name: ptr,
                    owner,
                    through,
                    cause,
                    line,
                    hidden,
                    via,
                    ..
                } => {
                    ensure!(
                        ptr == name
                            && a.invalid.is_some()
                            && self.state == Access::None
                            && *hidden == self.winner
                            && if via.is_some() {
                                w.sites.len() >= 5 + usize::from(self.winner.is_some())
                            } else {
                                w.sites.len() == 4 + usize::from(self.winner.is_some())
                            },
                        "wrong unusable reference"
                    );
                    let (prefix, triple) = w.sites.split_at(w.sites.len() - 3);
                    if let Some(call) = via {
                        sources.push((call, &prefix[1 + usize::from(self.winner.is_some())..]));
                    }
                    let links: [Site; 3] = triple.try_into().unwrap();
                    if !obstructions.contains(&links) {
                        obstructions.push(links);
                    }
                    // Read the required loans of the signature.
                    // Every direct input from this owner meets the
                    // same incompatible operation, including repeats.
                    let State::Full(receipt) = a.state else {
                        bail!("missing reference")
                    };
                    if let Some(history::Origin::Result(call)) = h
                        .shared
                        .references
                        .get(&receipt)
                        .filter(|_| !h.shared.blocked.contains_key(&receipt))
                        .map(|r| r.origin)
                    {
                        for &issue in &h.shared.results[&call] {
                            let Action::Borrow { source, .. } = h.events[issue].action else {
                                bail!("missing argument loan")
                            };
                            if f.bindings[source.slot].token == links[0] {
                                let other = [links[0], source.token, links[2]];
                                if !obstructions.contains(&other) {
                                    obstructions.push(other);
                                }
                            }
                        }
                    }
                    let certain = self.certain(forks, *w.sites.last().unwrap());
                    if certain {
                        proof.certain.insert(n);
                    }
                    let why = cause.phrase_key().clone();
                    let key = (
                        owner.clone(),
                        *through,
                        certain.then_some((why.clone(), *line)),
                    );
                    let (mask, rows) = causes.entry(key.clone()).or_insert_with(|| {
                        groups.push(key);
                        (0u64, Vec::<(Change, BTreeSet<usize>)>::new())
                    });
                    *mask |= bit;
                    if let Some((_, v)) = rows.iter_mut().find(|(r, _)| *r == why) {
                        v.insert(*line);
                    } else {
                        rows.push((why, BTreeSet::from([*line])));
                    }
                    all_loans = false;
                }
                _ => all_loans = false,
            }
        }
        if self.loss.empty | self.loss.moved != 0 || !groups.is_empty() {
            proof.targets.clear();
        } else {
            if proof.targets.len() > 1 {
                output = output.with_sites(&objects);
            } else {
                proof.targets.clear();
            }
            if heads.len() > 1 {
                for &site in heads.values() {
                    output = output.to(Some(site));
                }
            }
        }
        let mut actual = self.state;
        let mut extra = vec![];
        if let Some(x) = witness.flatten() {
            let &(h, c) = visits.get(x.visit).context("nonexistent visit")?;
            ensure!(
                self.state == Access::None && b.ty.has_lifetimes(),
                "access despite extension"
            );
            actual = if b.mutable && last.is_empty() {
                Access::ReadWrite
            } else {
                Access::Read
            };
            let (reason, links) = extension(file, f, h, c, s, x)?;
            proof.extension = Some(reason);
            extra = links;
        }
        // Check the supplying expression against every actual installation,
        // including arrivals where a different obstacle came first.
        if let Some(&(why, prefix)) = sources.first() {
            let mut common = true;
            for &(bit, w) in &self.reasons {
                let (h, contract) = visits[bit.trailing_zeros() as usize];
                let Fact::Gap(k, _) = w.fact else {
                    unreachable!()
                };
                let g = &h.gaps[k];
                let a = &g.slots[g.active.binary_search(&s).unwrap()];
                let call = match a.state {
                    State::Full(receipt) => match h.shared.references[&receipt].origin {
                        history::Origin::Issue(i) => h.returned_by.get(&i).copied(),
                        history::Origin::Result(call) => Some(call),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(call) = call else {
                    common = false;
                    break;
                };
                let (head, site) = &contract.calls[&call];
                let mut owners = vec![];
                for i in &h.shared.results[&call] {
                    let label = &f.bindings[h.shared.loans[i].owner].label;
                    if !owners.contains(label) {
                        owners.push(label.clone());
                    }
                }
                if *site != prefix[0]
                    || owners != why.owners
                    || why.signature.as_ref().is_some_and(|x| x != head)
                {
                    common = false;
                    break;
                }
            }
            if common {
                proof.via = Some(why.clone());
            }
        }
        let mut general =
            proof.extension.is_some() || !proof.targets.is_empty() || !groups.is_empty();
        if !general && !last.is_empty() {
            if all_loans {
                let Claim::AtBreak(
                    Line::Borrowed {
                        until, restriction, ..
                    },
                    _,
                ) = &mut output.claim
                else {
                    bail!("missing premise")
                };
                for &(_, w) in &self.reasons {
                    let Line::Borrowed {
                        until,
                        restriction: r,
                        ..
                    } = line(w)?
                    else {
                        unreachable!()
                    };
                    let mut reference = self.premises[0].clone();
                    let Claim::AtBreak(
                        Line::Borrowed {
                            until: dates,
                            restriction: limit,
                            ..
                        },
                        _,
                    ) = &mut reference
                    else {
                        unreachable!()
                    };
                    *dates = until.clone();
                    limit.lifetime = r.lifetime;
                    general |= reference != w.claim;
                }
                *until = last.iter().copied().collect();
                restriction.lifetime = lifetime;
            } else {
                general = true;
            }
        }
        let joined = |form| Claim::AtBreak(Line::Joined(form, self.winner.clone()), self.rights);
        if general {
            let mut obstacles = vec![];
            for key in groups {
                let (mask, mut clauses) = causes.remove(&key).unwrap();
                clauses.sort_by_key(|(_, lines)| *lines.first().unwrap());
                obstacles.push(Obstruction {
                    owner: key.0,
                    through: key.1,
                    possible: key.2.is_none() && mask != self.ways,
                    causes: clauses
                        .into_iter()
                        .map(|(k, lines)| (k, lines.into_iter().collect()))
                        .collect(),
                });
            }
            for conjuncts in obstacles.chunk_by_mut(|a, b| !a.possible && !b.possible) {
                conjuncts
                    .sort_by_key(|o| o.causes.iter().flat_map(|(_, rows)| rows).min().copied());
            }
            let keepers = keepers
                .into_iter()
                .map(|(mut k, w)| {
                    k.possible = w != self.ways;
                    k
                })
                .collect::<Vec<_>>();
            let opposite = self.ways.count_ones() == 2
                && self.loss.moved != 0
                && !several
                && keepers.len() == 1
                && keepers[0].access.direct_shared()
                && !keepers[0].lifetime;
            output.claim = joined(Join::Across(Box::new(Across {
                name: name.clone(),
                keepers,
                until: last.into_iter().collect(),
                several,
                via: proof.via.clone(),
                obstacles,
                opposite,
                extension: proof.extension.clone(),
                targets: proof.targets.clone(),
                moves: self.loss.dates(),
                empty: self.loss.empty != 0,
            })));
            // Re-read a complete group of three link numbers for
            // each first conflict, even on a repeated owner or date.
            if !obstructions.is_empty() {
                ensure!(extra.is_empty(), "two kinds of refusal");
                output.sites = vec![b.token];
                if let Some(k) = self.selector {
                    output.sites.push(f.bindings[k].token);
                }
                if proof.via.is_some() {
                    for (_, prefix) in sources {
                        for &s in prefix {
                            if !obstructions.iter().any(|links| links.contains(&s)) {
                                output = output.to(Some(s));
                            }
                        }
                    }
                }
                output.sites.extend(obstructions.into_iter().flatten());
                output = output.with_sites(&restrictions);
            }
            for &site in issues.values() {
                output = output.to(Some(site));
            }
            if !extra.is_empty() {
                ensure!(self.selector.is_none(), "edit to a hidden reference");
                let mut links = vec![b.token];
                links.extend(extra);
                let old = std::mem::replace(&mut output.sites, links);
                output = output.with_sites(&old);
            }
        } else if self.loss.moved | self.loss.empty != 0 {
            let claim = match (self.loss.moved, self.loss.empty) {
                (0, w) if w == self.ways => output.claim,
                (0, _) => joined(Join::MaybeEmpty(name.clone())),
                (m, e) => joined(Join::Unavailable {
                    name: name.clone(),
                    lines: self.loss.dates(),
                    possible: m | e != self.ways,
                    empty: e != 0,
                }),
            };
            output = Sentence::at(output.fact, claim, b.token)
                .to(self.selector.map(|k| f.bindings[k].token));
        }
        Ok((self.loss.link(output), proof, actual))
    }
}
