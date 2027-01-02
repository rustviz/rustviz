//! One proposed edit and the reasons supporting or refusing it.
//! Local explanations supply the token links. Each varying part
//! is quantified over its own arrivals at the written position.
use super::super::{describe, Body, Fact, Interval, States, Word};
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{
        Across, Change, Claim, Join, Keeper, KeptBy, Line, Need, Obstruction, Referent, Restriction,
    },
};
use history::State;
use questions::{Clause, Question, Target, When};

impl<'a> View<'a> {
    fn question(self, gap: usize, slot: Slot) -> &'a Question<'a> {
        let date = self.table.dates[self.row.0][&Local::Question(gap)];
        &self.table.questions.0[&(date, slot)]
    }

    pub fn needs(self, f: &Function, gap: usize, slot: Slot) -> (Vec<Restriction>, bool, Id) {
        let q = self.question(gap, slot);
        let bit = self.row.bit();
        let rules = self.table.restrictions(f, q, q.on(bit), bit);
        let last = q
            .last
            .values()
            .find_map(|o| o.get(self.row))
            .expect("last demand");
        (rules, q.several & bit != 0, *last)
    }

    pub fn rights(self, gap: usize, slot: Slot) -> Permissions {
        self.question(gap, slot).rights
    }
}

struct Loss<'a> {
    owner: &'a str,
    through: bool,
    why: &'a Change,
    line: usize,
    links: [Site; 3],
    bit: Ways,
    certain: bool,
}

fn reasons(ways: Ways, losses: Vec<Loss<'_>>) -> Vec<Obstruction> {
    let declarations = losses
        .iter()
        .map(|l| (l.owner, l.links[0].start))
        .collect::<BTreeMap<_, _>>();
    let mut list = Vec::<(Obstruction, Ways, bool)>::new();
    for l in losses {
        let certain = l.certain;
        let cause = l.why.phrase_key();
        let pos = list.iter().position(|(o, _, fixed)| {
            o.owner == l.owner
                && o.through == l.through
                && *fixed == certain
                && (!certain || (o.causes[0].0 == *cause && o.causes[0].1[0] == l.line))
        });
        if let Some(pos) = pos {
            let (g, support, _) = &mut list[pos];
            *support |= l.bit;
            if let Some((_, rows)) = g.causes.iter_mut().find(|(c, _)| c == cause) {
                rows.push(l.line);
            } else {
                g.causes.push((cause.clone(), vec![l.line]));
            }
        } else {
            list.push((
                Obstruction {
                    owner: l.owner.into(),
                    through: l.through,
                    possible: false,
                    causes: vec![(cause.clone(), vec![l.line])],
                },
                l.bit,
                certain,
            ))
        }
    }
    let mut reasons: Vec<_> = list
        .into_iter()
        .map(|(mut o, w, fixed)| {
            o.possible = !fixed && w != ways;
            for (_, lines) in &mut o.causes {
                lines.sort_unstable();
                lines.dedup();
            }
            o.causes.sort_by_key(|(_, rows)| rows[0]);
            o
        })
        .collect();
    // Put certainties in written order, followed by the possible
    // first conflicts in first-witness order.
    reasons.sort_by_key(|o| o.possible);
    for group in reasons.split_mut(|o| o.possible) {
        group.sort_by_key(|o| (o.causes[0].1[0], declarations[o.owner.as_str()]));
    }
    reasons
}

impl Table<'_> {
    fn restrictions(
        &self,
        f: &Function,
        q: &Question<'_>,
        clauses: Vec<Clause>,
        ways: Ways,
    ) -> Vec<Restriction> {
        clauses
            .into_iter()
            .map(|c| {
                let holders = c
                    .names
                    .into_iter()
                    .map(|(by, need)| {
                        let name = match by {
                            KeptBy::Name(s) => f.bindings[s].label.clone(),
                            KeptBy::Call(at) => self.labels.calls[&at].clone(),
                        };
                        // A name can be common even when its suppliers differ.
                        // Attribute a call only across the full support of this clause.
                        let from = if need < Need::Lifetime && matches!(by, KeptBy::Name(_)) {
                            let key = questions::Reason {
                                access: c.mode,
                                by,
                                input: false,
                            };
                            let mut names = q.holders[&key]
                                .iter()
                                .filter(|(r, _)| r.bit() & c.support != 0)
                                .flat_map(|(r, support)| {
                                    support.witnesses.iter().map(move |d| (r, d))
                                })
                                .map(|(r, d)| {
                                    let history::Holder::Named { receipt, .. } = d.by else {
                                        return None;
                                    };
                                    let h = self.history(r);
                                    let origin = h.shared.references[&receipt].origin;
                                    let history::Origin::Result(i) = describe::supplier(h, origin)
                                    else {
                                        return None;
                                    };
                                    if c.mode.through && origin != history::Origin::Result(i) {
                                        return None;
                                    }
                                    let Action::Call { path, .. } = h.events[i].action else {
                                        unreachable!()
                                    };
                                    Some(&self.labels.calls[&path.start])
                                });
                            names
                                .next()
                                .flatten()
                                .filter(|call| names.all(|n| n == Some(*call)))
                                .cloned()
                        } else {
                            None
                        };
                        Keeper {
                            by,
                            name,
                            need,
                            from,
                        }
                    })
                    .collect();
                Restriction {
                    access: c.mode,
                    possible: c.support != ways,
                    holders,
                }
            })
            .collect()
    }

    // A hypothetical read can cause a conflict even with no
    // choice. In this case retain the local evidence number.
    pub(in crate::steps::page) fn extensions(
        &self,
        file: &File,
        f: &Function,
        b: &mut Body,
    ) -> Result<()> {
        for (s, col) in b.intervals.iter_mut().enumerate() {
            if !col.iter().any(|i| i.actual.is_some()) {
                continue;
            }
            for i in std::mem::take(col) {
                if i.actual.is_none() {
                    col.push(i);
                    continue;
                }
                let Fact::Gap(k, _) = i.word.fact else {
                    bail!("lost local gap")
                };
                let at = self.date(Row(0), Local::Question(k))?;
                let mut items = On::default();
                items.put(Row(0), i)?;
                col.push(self.answer(file, f, at, s, &self.questions.0[&(at, s)], &items)?);
            }
        }
        Ok(())
    }

    pub(super) fn answer(
        &self,
        file: &File,
        f: &Function,
        at: Date,
        s: Slot,
        q: &Question<'_>,
        entries: &On<Interval>,
    ) -> Result<Interval> {
        let b = &f.bindings[s];
        let ways = q.answers.ways;
        ensure!(
            entries.ways == ways && ways == self.crossing(at),
            "wrong arrivals at edit"
        );
        let line = entries
            .unanimous(|_, i| Some((i.first, i.last, i.inline)))
            .context("different breaks")?;
        let rights = q.rights;
        let hidden = q.hidden;
        let extension = q.extension.as_ref();
        let mut states = States {
            empty: q.empty != 0,
            full: q
                .answers
                .iter()
                .any(|(_, a)| matches!(a.state, State::Full(_))),
            ..States::default()
        };
        for ids in q.moves.values() {
            for (r, &k) in ids.iter() {
                states.add(self.history(r), State::Moved(k));
            }
        }
        let mut joint = Across {
            name: b.label.clone(),
            ..Across::default()
        };
        let (_, first) = entries.iter().next().context("empty question")?;
        let mut word = first.word.clone();
        if self.arrivals.len() > 1 {
            word.fact = line
                .2
                .map_or(Fact::Gap(line.0, s), |byte| Fact::Inline(byte, s));
        }
        let mut causes = On::default();
        for (&(_, position), ids) in &q.losses {
            let certain = match position {
                When::Here(d) => self.crossing(d) & ways == ways,
                When::Before(..) => bail!("need the incoming domain of an earlier operation"),
            };
            // The read and store of a compound update have one
            // written target. A first conflict on its read already
            // names that whole operation. A first conflict on the
            // store alone retains the more specific write verb.
            let update = ids.iter().any(|(r, receipt)| {
                matches!(
                    self.history(r).shared.references[receipt].lost,
                    Some(history::Loss::Update(_))
                )
            });
            for (r, _) in ids.iter() {
                causes.put(r, (certain, update))?;
            }
        }
        let mut losses = vec![];
        let mut supplier = None;
        let mut until = BTreeSet::new();
        let mut open = 0;
        let mut same = true;
        let mut brush = first.brush;
        let mut actual = first.actual;
        for (r, i) in entries.iter() {
            brush = brush.meet(i.brush);
            ensure!(
                actual.is_some() == i.actual.is_some(),
                "different extension witnesses"
            );
            if let Some(x) = &mut actual {
                *x = x.meet(i.actual.unwrap());
            }
            let Claim::AtBreak(reason, permission) = &i.word.claim else {
                bail!("missing explanation")
            };
            ensure!(*permission == rights, "different permissions");
            match reason {
                Line::Invalid {
                    through,
                    owner,
                    cause,
                    line,
                    via,
                    ..
                } => {
                    let &(certain, update) = causes.get(r).context("unpaid cost")?;
                    let (prefix, triple) = i.word.pieces.split_at(i.word.pieces.len() - 3);
                    if let Some(why) = via {
                        supplier.get_or_insert((why, prefix[1 + usize::from(hidden.is_some())]));
                    }
                    losses.push(Loss {
                        owner,
                        through: *through,
                        why: if update && *cause == Change::Assignment {
                            &Change::Update
                        } else {
                            cause
                        },
                        line: *line,
                        bit: r.bit(),
                        certain,
                        links: triple.try_into().context("missing links for a conflict")?,
                    });
                }
                Line::Borrowed { until: dates, .. } => {
                    open |= r.bit();
                    until.extend(dates.iter().copied());
                    let mut base = word.claim.clone();
                    if let Claim::AtBreak(Line::Borrowed { until, .. }, _) = &mut base {
                        until.clone_from(dates);
                    }
                    same &= base == i.word.claim;
                }
                _ => same &= i.word.claim == word.claim,
            }
            for &site in &i.word.pieces {
                word = word.also(site);
            }
        }
        ensure!(losses.len() == causes.iter().len(), "missing cost");
        let name = &b.label;
        let joined = |form| {
            Claim::AtBreak(
                Line::Joined(
                    form,
                    hidden.map(|v| (b.spelling.clone(), f.bindings[v].label.clone())),
                ),
                rights,
            )
        };
        if !states.empty && states.losses.is_empty() && losses.is_empty() && hidden.is_none() {
            let mut targets = Vec::new();
            let mut sources = BTreeMap::new();
            let mut origins = vec![];
            // Declaration order, independent of which arm comes first.
            for (target, receipts) in &q.targets {
                if let Target::Name(slot) = target {
                    origins.push(f.bindings[*slot].token);
                }
                for (r, &id) in receipts.iter() {
                    let subject = match target {
                        Target::Name(slot) => {
                            let owner = &f.bindings[*slot];
                            match &entries.get(r).context("missing reference")?.word.claim {
                                Claim::AtBreak(
                                    Line::Reference(_, address)
                                    | Line::MutableReference(_, address),
                                    _,
                                ) => address.clone(),
                                _ if owner.ty.is_reference() && *slot >= f.parameters => {
                                    // A restriction can supply this line's local
                                    // sentence. The address still came from a call.
                                    let h = self.history(r);
                                    let direct = h.shared.references[&id].origin;
                                    let history::Origin::Result(call) =
                                        describe::supplier(h, direct)
                                    else {
                                        bail!("missing result behind restricted address")
                                    };
                                    let Action::Call { path, .. } = h.events[call].action else {
                                        bail!("missing supplying call")
                                    };
                                    let label = self.labels.calls[&path.start].clone();
                                    origins.push(path);
                                    if matches!(direct, history::Origin::Issue(_)) {
                                        Referent::Reborrow(label)
                                    } else {
                                        Referent::Result(label)
                                    }
                                }
                                _ => describe::referent(owner),
                            }
                        }
                        Target::Literal => Referent::Literal,
                    };
                    if !targets.contains(&subject) {
                        targets.push(subject);
                    }
                    let h = self.history(r);
                    if let history::Origin::Issue(k) = h.shared.references[&id].origin {
                        let Action::Borrow { source, .. } = h.events[k].action else {
                            unreachable!()
                        };
                        sources.insert(source.token.start, source.token);
                    }
                }
            }
            if targets.len() > 1 {
                joint.targets = targets;
                for token in origins {
                    word = word.also(token);
                }
            }
            if sources.len() > 1 {
                for token in sources.into_values() {
                    word = word.also(token);
                }
            }
        }
        let dates = states.dates();
        let available = states.losses.is_empty() && !states.empty;
        let general = !losses.is_empty()
            || !joint.targets.is_empty()
            || extension.is_some()
            || (open != 0 && !same);
        if general {
            joint.empty = states.empty;
            joint.moves = dates;
            if !losses.is_empty() {
                // Give each distinct first obstruction all three of its
                // links, even when neighbouring triples share a token.
                word.pieces = word.pieces[..1 + usize::from(hidden.is_some())].to_vec();
                // The same written call can require different owners on
                // different arrivals. Account for all of its inputs,
                // including those on a way where the value was usable.
                if let Some((why, site)) = supplier {
                    let mut inputs = vec![site];
                    let owners: Option<Vec<_>> = q.answers.iter().map(|(r, a)| {
                        let State::Full(receipt) = a.state else { return None };
                        let h = self.history(r);
                        let origin = h.shared.references[&receipt].origin;
                        let history::Origin::Result(call) = describe::supplier(h, origin) else { return None };
                        if !matches!(h.events[call].action, Action::Call{path,..} if path == site) {
                            return None;
                        }
                        for &id in &h.shared.results[&call] {
                            let Action::Borrow { source, .. } = h.events[id].action else { unreachable!() };
                            inputs.push(source.token);
                        }
                        Some(describe::result_owners(f, h, call))
                    }).collect();
                    if let Some(sets) = owners {
                        let (owners, alternatives) = describe::result_inputs(&sets);
                        joint.via = Some(crate::steps::words::WouldKeep {
                            signature: why.signature.clone(),
                            owners,
                            alternatives,
                        });
                        for site in inputs {
                            if !losses.iter().any(|l| l.links.contains(&site)) {
                                word = word.also(site);
                            }
                        }
                    }
                }
                let mut seen = BTreeSet::new();
                for loss in &losses {
                    if seen.insert((loss.links[1].start, loss.links[2].start)) {
                        word.pieces.extend(loss.links);
                    }
                }
                for (_, i) in entries.iter() {
                    if matches!(i.word.claim, Claim::AtBreak(Line::Borrowed { .. }, _)) {
                        for &site in &i.word.pieces {
                            word = word.also(site);
                        }
                    }
                }
                joint.obstacles = reasons(ways, losses);
            }
            joint.restrictions = self.restrictions(f, q, q.clauses(), ways);
            joint.until = until.into_iter().collect();
            joint.several = q.several != 0;
            let mut sites = BTreeMap::new();
            for reason in q.holders.values() {
                for (r, support) in reason.iter() {
                    for d in &support.witnesses {
                        let Action::Borrow { source, .. } = self.history(r).events[d.issue].action
                        else {
                            unreachable!()
                        };
                        sites.insert(source.token.start, source.token);
                    }
                }
            }
            for site in sites.into_values() {
                word = word.also(site);
            }
            if let Some(x) = extension {
                let mut links = vec![];
                joint.extension = Some(describe::loss::extension(
                    file,
                    f,
                    self.history(Row(x.visit)),
                    x,
                    &mut links,
                ));
                // A hypothetical conflict also identifies its issue.
                // A self-conflict just needs the owner and issue.
                let rest = word.pieces.split_off(1);
                word.pieces.extend(links);
                for site in rest {
                    word = word.also(site);
                }
            }
            joint.opposite = ways.count_ones() == 2
                && !joint.moves.is_empty()
                && open.count_ones() == 1
                && !joint.several
                && matches!(joint.restrictions.as_slice(), [r] if r.access.direct_shared()
                    && matches!(r.holders.as_slice(),[k] if k.need<Need::Lifetime));
            word.claim = joined(Join::Across(Box::new(joint)));
        } else if let Claim::AtBreak(Line::Borrowed { until: dates, .. }, _) = &mut word.claim {
            *dates = until.into_iter().collect();
        } else if !available {
            let claim = if !dates.is_empty() {
                joined(Join::Unavailable {
                    name: name.clone(),
                    lines: dates,
                    possible: states.full,
                    empty: states.empty,
                })
            } else if states.full {
                joined(Join::MaybeEmpty(name.clone()))
            } else {
                word.claim
            };
            word = Word::new(word.fact, claim, b.token);
            if let Some(v) = hidden {
                word = word.also(f.bindings[v].token);
            }
        }
        for &s in states.losses.values() {
            word = word.also(s);
        }
        Ok(Interval {
            inline: first.inline,
            first: first.first,
            last: first.last,
            word,
            brush,
            actual,
        })
    }
}
