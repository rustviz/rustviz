//! Derive the possible explanations at a written break from the
//! individually checked obligations. Keep the actual permission
//! separate from one lost only by making the proposed edit.
use super::*;
mod fields;
use crate::steps::words::{
    Across, Borrowing, Change, Conflicts, Coverage, Keeper, Need, Referent, Restriction, Stretch,
};

pub(in crate::steps::audit::marks) struct Gap {
    pub ways: Ways,
    pub first: usize,
    pub inline: Option<usize>,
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

// Regroup each role by its exact set of witnesses. The separate
// conclusion check reads every keeper back from these clauses.
fn clauses(mut atoms: Vec<(Borrowing, &Keeper, Ways)>, all: Ways) -> Vec<Restriction> {
    let role = |k: &Keeper| (k.by, matches!(k.need, Need::Input));
    atoms.sort_by_key(|(a, k, _)| (*a, role(k)));
    let mut parts = BTreeMap::<_, Vec<Keeper>>::new();
    for run in atoms.chunk_by(|(a, x, _), (b, y, _)| a == b && role(x) == role(y)) {
        let (access, first, _) = run[0];
        let mut k = first.clone();
        let mut visits = 0;
        for (_, entry, bit) in run {
            visits |= *bit;
            k.need = k.need.max(entry.need);
            if k.from != entry.from {
                k.from = None;
            }
        }
        parts.entry((access, visits)).or_default().push(k);
    }
    let mut clauses = parts
        .into_iter()
        .map(|((access, bits), holders)| Restriction {
            holders,
            access,
            coverage: Coverage {
                arrivals: all,
                on: bits,
            },
        })
        .collect::<Vec<_>>();
    clauses.sort_by_key(|r| (r.access, role(&r.holders[0])));
    clauses
}

impl Gap {
    pub(in crate::steps::audit::marks) fn collect(
        file: &File,
        f: &Function,
        visits: &[(&Facts<'_>, &Contract)],
        forks: &BTreeMap<usize, Fork>,
        occurrences: &Occurrences,
    ) -> Result<BTreeMap<(Slot, history::Position), Self>> {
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
                    let subject = c.places.place(s);
                    let answer = cut.answer(subject).context("inactive gap")?;
                    // On a straight page the original sentence is
                    // already the conclusion except for refusals
                    // requiring the hypothetical extension test.
                    if visits.len() == 1 && answer.interference.is_none() {
                        continue;
                    }
                    let group = groups.entry((s, cut.key())).or_insert_with(|| Arrivals {
                        ways: 0,
                        first: g.first,
                        last: g.last,
                        state: g.state,
                        rights: *rights,
                        selector: answer.hidden_by,
                        winner: answer.hidden_by.map(|by| {
                            (
                                f.bindings[subject.slot].spelling.clone(),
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
                            && group.selector == answer.hidden_by,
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
                    if !matches!(line(&g.word)?, Line::MissingRoot { moved: Some(_), .. }) {
                        group.loss.observe(bit, h, subject.slot, answer.state)?;
                    }
                }
            }
        }
        let mut gaps = BTreeMap::new();
        for ((slot, (row, inline)), group) in groups {
            let (mut word, evidence, actual) =
                group.word(file, f, slot, visits, forks, occurrences, (row, inline))?;
            ensure!(word.fact == Fact::Gap(row, slot), "wrong joined question");
            let column = &visits[0].1.columns[slot];
            let root = &f.bindings[visits[0].1.places.place(slot).slot];
            check_conclusion((column, root), &word.claim, &group.premises, &evidence)
                .with_context(|| format!("statement for {} on L{row}", column.label))?;
            if visits.len() == 1 {
                word.fact = group.reasons[0].1.fact;
            } else if let Some(p) = inline {
                word.fact = Fact::Inline(p, slot);
            }
            if !visits[0].1.omitted.contains(&slot) {
                gaps.insert(
                    (slot, (row, inline)),
                    Self {
                        inline,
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
    fn word(
        &self,
        file: &File,
        f: &Function,
        s: Slot,
        visits: &[(&Facts<'_>, &Contract)],
        forks: &BTreeMap<usize, Fork>,
        occurrences: &Occurrences,
        position: history::Position,
    ) -> Result<(Sentence, JointEvidence, Access)> {
        let subject = visits[0].1.places.place(s);
        let b = &f.bindings[subject.slot];
        let name = &visits[0].1.columns[s].label;
        let moves = self
            .loss
            .moves(self.ways, visits.len(), forks, occurrences)?;
        let mut proof = JointEvidence {
            arrivals: self.ways,
            moved: moves.as_ref().map_or(0, |m| m.occurred.on),
            ..JointEvidence::default()
        };
        let mut output = self.reasons[0].1.clone();
        output.fact = Fact::Gap(self.first, s);
        let mut heads = BTreeMap::new();
        let mut origins = BTreeMap::new();
        let mut issues = BTreeMap::new();
        let mut last = BTreeSet::new();
        let mut witness = None;
        let mut all_loans = true;
        let mut product = false;
        let mut obstacles = Conflicts::default();
        let mut obstructions = vec![];
        // The question links its subject before any reason.
        // An open member also names the occurrence on its header.
        let mut question = vec![b.token];
        if let Some((p, part)) = visits[0].1.places.first(s) {
            question.extend([p.token, part.token]);
        }
        if let Some(i) = self.selector {
            let by = f.bindings[i].token;
            if !question.contains(&by) {
                question.push(by)
            }
        }
        let mut related = vec![];
        let mut atoms = vec![];
        let mut supplier = None;
        let mut several = false;
        let mut updates = BTreeSet::new();
        for (_, w) in &self.reasons {
            if let Line::Invalid { cause, .. } = line(w)? {
                let target = w
                    .sites
                    .iter()
                    .rev()
                    .nth(usize::from(cause.field().is_some()))
                    .context("missing obstacle")?
                    .start;
                if matches!(cause, Change::Update(_)) {
                    updates.insert(target);
                }
            }
        }
        for (n, &(bit, w)) in self.reasons.iter().enumerate() {
            let h = visits[bit.trailing_zeros() as usize].0;
            let Fact::Gap(k, column) = w.fact else {
                bail!("not an interval")
            };
            ensure!(
                s == column && h.gaps[k].first == self.first,
                "wrong question"
            );
            let g = &h.gaps[k];
            let a = g.answer(subject).context("missing answer")?;
            ensure!(
                *witness.get_or_insert(a.interference.as_deref()) == a.interference.as_deref(),
                "inconsistent witness"
            );
            output = output.with_sites(&w.sites);
            if subject.field.is_none()
                && reference(&b.ty)
                && self.selector.is_none()
                && a.invalid.is_none()
            {
                if let State::Full(r) = a.state {
                    let mut result_site = None;
                    let target = if let Some(p) = h
                        .referents
                        .get(&r)
                        .filter(|p| matches!(p.target, Referent::External(..)))
                    {
                        let address = &h.shared.targets[&r];
                        let base = if let Some(k) = address.call {
                            let (name, site) = &visits[bit.trailing_zeros() as usize].1.calls[&k];
                            result_site = Some(*site);
                            name.clone()
                        } else {
                            f.bindings[address.root].label.clone()
                        };
                        Referent::Projected {
                            base,
                            field: p.part.clone(),
                            input: address.call.is_none(),
                        }
                    } else if let Some(root) = h.shared.targets.get(&r).map(|p| p.root) {
                        let owner = &f.bindings[root];
                        match line(w)? {
                            Line::Reference(_, value) | Line::MutableReference(_, value) => {
                                value.clone()
                            }
                            _ => match &owner.ty {
                                Kind::Shared(t) | Kind::Mutable(t) if root < f.parameters => {
                                    Referent::External(t.clone(), owner.label.clone())
                                }
                                Kind::Value(_) => Referent::Local(owner.label.clone()),
                                _ => {
                                    let (k, through) = match h.shared.references[&r].origin {
                                        history::Origin::Result(call) => (call, false),
                                        history::Origin::Issue(i) => (
                                            *h.returned_by
                                                .get(&i)
                                                .context("missing supplying call")?,
                                            true,
                                        ),
                                        _ => bail!("missing address behind restriction"),
                                    };
                                    let (label, site) =
                                        &visits[bit.trailing_zeros() as usize].1.calls[&k];
                                    result_site = Some(*site);
                                    if through {
                                        Referent::Reborrow(label.clone())
                                    } else {
                                        Referent::Result(label.clone())
                                    }
                                }
                            },
                        }
                    } else {
                        ensure!(
                            h.shared.references[&r].origin == history::Origin::Literal,
                            "invented literal"
                        );
                        Referent::Literal
                    };
                    let declaration = h.shared.targets.get(&r).map_or(Slot::MAX, |p| p.root);
                    // Different calls can give their results to the same
                    // first binding. Retain the subject of each arrival.
                    ensure!(
                        origins
                            .insert((declaration, bit), (target, result_site))
                            .is_none(),
                        "repeated reference target"
                    );
                    if let history::Origin::Issue(i) = h.shared.references[&r].origin {
                        let Action::Borrow { source, .. } = h.events[i].action else {
                            bail!("missing source")
                        };
                        heads.insert(source.occurrence().bounds(), source);
                    }
                }
            }
            match line(w)? {
                Line::Borrowed {
                    restrictions,
                    several: many,
                    until,
                    ..
                } => {
                    related.extend_from_slice(&w.sites);
                    ensure!(until.len() == 1, "missing last demand");
                    last.insert(until[0]);
                    several |= many;
                    for d in &a.demands {
                        let Action::Borrow { source, .. } = h.events[d.issue].action else {
                            bail!("missing demand")
                        };
                        issues.insert(source.token.bounds(), source.token);
                    }
                    for r in restrictions {
                        atoms.extend(r.holders.iter().map(|k| (r.access, k, bit)));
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
                            && *hidden == self.winner,
                        "wrong unusable reference"
                    );
                    let State::Full(receipt) = a.state else {
                        bail!("absent reference")
                    };
                    let local = &visits[bit.trailing_zeros() as usize].1.conflicts[&receipt];
                    let Claim::Between(_, Stretch::Conflict(loss)) = &local.claim else {
                        bail!("missing first conflict")
                    };
                    let [act] = loss.acts.as_slice() else {
                        bail!("not one obstacle")
                    };
                    let links = &local.sites[1..];
                    ensure!(w.sites.ends_with(links), "different witnesses of expiry");
                    let prefix = &w.sites[..w.sites.len() - links.len()];
                    ensure!(prefix.starts_with(&question), "wrong subject of conflict");
                    let expected = question.len();
                    if let Some(call) = via {
                        ensure!(prefix.len() > expected, "missing signature");
                        supplier.get_or_insert((call, prefix[expected]));
                        let k = h.shared.references[&receipt]
                            .obstacle()
                            .context("missing issue")?;
                        proof.inputs.insert(n, h.borrowed_label(f, k)?);
                    } else {
                        ensure!(prefix.len() == expected, "unexplained premise");
                    }
                    if !obstructions.contains(&links) {
                        obstructions.push(links);
                    }
                    ensure!(
                        act.visits & bit != 0
                            && act.declaration == links[0].start
                            && act.owner == *owner
                            && act.through == *through
                            && act.change == *cause
                            && act.line == *line,
                        "wrong conflict links"
                    );
                    occurrences::verify(act, self.ways, visits.len(), forks)?;
                    proof.obstacles.insert(n, act.clone());
                    let mut entry = act.clone();
                    if matches!(cause, Change::Assignment(_)) && updates.contains(&entry.site) {
                        entry.change = Change::Update(cause.field().map(str::to_owned));
                    }
                    obstacles.arrivals = self.ways;
                    obstacles.acts.push(entry);
                    all_loans = false;
                }
                Line::Record(_) | Line::MissingRoot { .. } => {
                    product = true;
                    all_loans = false;
                    related.extend_from_slice(&w.sites);
                    for demand in &a.demands {
                        let Action::Borrow { source, .. } = h.events[demand.issue].action else {
                            bail!("missing issue")
                        };
                        issues.insert(source.token.bounds(), source.token);
                    }
                }
                _ => all_loans = false,
            }
        }
        if self.loss.empty | self.loss.moved == 0 && obstacles.is_empty() {
            let mut objects = vec![];
            for ((slot, _), (target, result_site)) in origins {
                if !proof.targets.contains(&target) {
                    proof.targets.push(target);
                }
                if let Some(owner) = f.bindings.get(slot) {
                    objects.push(owner.token);
                }
                objects.extend(result_site);
            }
            if proof.targets.len() > 1 {
                output = output.with_sites(&objects);
            } else {
                proof.targets.clear();
            }
            if heads.len() > 1 {
                for &site in heads.values() {
                    output = output.to(Some(site.token)).to(site.receiver);
                }
            }
        }
        let mut actual = self.state;
        let mut extra = vec![];
        if let Some(x) = witness.flatten() {
            let &(h, c) = visits.get(x.visit).context("nonexistent visit")?;
            ensure!(
                self.state == Access::None && reference(&b.ty),
                "access despite extension"
            );
            actual = if b.mutable && last.is_empty() {
                Access::ReadWrite
            } else {
                Access::Read
            };
            let (mut reason, links) =
                extension(file, f, h, c, s, x, occurrences, position, self.ways)?;
            for act in std::iter::once(&reason.issue).chain(&reason.conflict) {
                ensure!(
                    act.visits & (1u64 << x.visit) != 0,
                    "cited action absent on example"
                );
                occurrences::verify(act, self.ways, visits.len(), forks)?;
            }
            ensure!(
                reason.witnesses & (1 << x.visit) != 0,
                "missing selected witness"
            );
            reason.other = occurrences::scope(&reason, forks)?;
            proof.extension = Some(reason);
            extra = links;
        }
        // Check the supplying expression against every actual installation,
        // including arrivals where a different obstacle came first.
        let mut required = Vec::new();
        if let Some((why, written)) = supplier {
            required.push(written);
            let mut sets = Vec::new();
            for &(bit, w) in &self.reasons {
                let (h, c) = visits[bit.trailing_zeros() as usize];
                let Fact::Gap(k, _) = w.fact else {
                    unreachable!()
                };
                let g = &h.gaps[k];
                let a = g.answer(subject).context("missing answer")?;
                let call = match a.state {
                    State::Full(receipt) => match h.shared.references[&receipt].origin {
                        history::Origin::Issue(i) => h.returned_by.get(&i).copied(),
                        history::Origin::Result(call) => Some(call),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(call) = call else { break };
                let (head, site) = &c.calls[&call];
                if *site != written || why.signature.as_ref().is_some_and(|x| x != head) {
                    break;
                }
                sets.push(h.result_owners(f, call)?);
                for &issue in &h.shared.results[&call] {
                    let Action::Borrow { source, .. } = h.events[issue].action else {
                        bail!("missing required input");
                    };
                    required.push(source.token);
                    required.extend(h.events[issue].action.selection().map(|(_, s)| s.token));
                }
            }
            if sets.len() == self.reasons.len() {
                let (owners, alternatives) = super::payments::owner_groups(&sets);
                proof.via = Some(crate::steps::words::WouldKeep {
                    signature: why.signature.clone(),
                    owners,
                    alternatives,
                });
            }
        }
        let mut general =
            proof.extension.is_some() || !proof.targets.is_empty() || !obstacles.is_empty();
        if !general && !last.is_empty() {
            if all_loans {
                let Claim::AtBreak(Line::Borrowed { until, .. }, _) = &mut output.claim else {
                    bail!("missing premise")
                };
                for &(_, w) in &self.reasons {
                    let Line::Borrowed { until, .. } = line(w)? else {
                        unreachable!()
                    };
                    let mut reference = self.premises[0].clone();
                    let Claim::AtBreak(Line::Borrowed { until: dates, .. }, _) = &mut reference
                    else {
                        unreachable!()
                    };
                    *dates = until.clone();
                    general |= reference != w.claim;
                }
                *until = last.iter().copied().collect();
            } else {
                general = true;
            }
        }
        if product {
            general |= self.premises.iter().any(|p| **p != output.claim);
        }
        let joined = |form| Claim::AtBreak(Line::Joined(form, self.winner.clone()), self.rights);
        if general {
            let restrictions = clauses(atoms, self.ways);
            let opposite = self.ways.count_ones() == 2
                && self.loss.moved != 0
                && !several
                && matches!(restrictions.as_slice(),[r] if r.access.direct_shared()
                   && matches!(r.holders.as_slice(),[k] if k.need<Need::Lifetime));
            let fields = product
                .then(|| self.fields(f, subject.slot, visits, forks, occurrences, &mut proof))
                .transpose()?;
            output.claim = joined(Join::Across(Box::new(Across {
                fields,
                name: name.clone(),
                restrictions,
                until: last.into_iter().collect(),
                several,
                via: proof.via.clone(),
                obstacles,
                opposite,
                extension: proof.extension.clone(),
                targets: proof.targets.clone(),
                moves,
                empty: self.loss.empty != 0,
            })));
            // Re-read a complete group of three link numbers for
            // each first conflict, even on a repeated owner or date.
            if !obstructions.is_empty() {
                ensure!(extra.is_empty(), "two kinds of refusal");
                output.sites = question;
                if proof.via.is_some() {
                    for site in required {
                        if !obstructions.iter().any(|links| links.contains(&site)) {
                            output = output.to(Some(site));
                        }
                    }
                }
                output.sites.extend(obstructions.into_iter().flatten());
                output = output.with_sites(&related);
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
        } else if !product && self.loss.moved | self.loss.empty != 0 {
            let claim = match (self.loss.moved, self.loss.empty) {
                (0, w) if w == self.ways => output.claim,
                (0, _) => joined(Join::MaybeEmpty(name.clone())),
                (_, e) => joined(Join::Unavailable {
                    name: name.clone(),
                    moves: moves.context("no move at vacancy")?,
                    empty: e != 0,
                }),
            };
            output.claim = claim;
            output.sites = question;
            if let Some(field) = subject.field {
                for &(bit, w) in &self.reasons {
                    let h = visits[bit.trailing_zeros() as usize].0;
                    let Fact::Gap(k, _) = w.fact else {
                        unreachable!()
                    };
                    if let State::Moved(id) = h.gaps[k].answer(subject).unwrap().state {
                        let (p, part) = h.events[id]
                            .action
                            .selection()
                            .context("missing selection for lost member")?;
                        ensure!(
                            p.slot == subject.slot && part.index == field,
                            "different lost member"
                        );
                        output = output.with_sites(&[p.token, part.token]);
                    }
                }
            }
        }
        Ok((self.loss.link(output), proof, actual))
    }
}
