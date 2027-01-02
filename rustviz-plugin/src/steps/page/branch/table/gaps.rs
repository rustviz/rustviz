//! One proposed edit and the reasons supporting or refusing it.
//! Local explanations supply the token links. Each varying part
//! is quantified over its own arrivals at the written position.
use super::super::{describe, Body, Fact, Interval};
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{
        Across, Act, Alternative, BorrowKind, Change, Claim, Conflicts, Coverage, Extension, Join,
        Keeper, KeptBy, Line, Need, Other, Referent, Relative, Restriction,
    },
};
use questions::{Clause, Question, Target, When};

mod fields;

impl<'a> View<'a> {
    fn question(self, gap: usize, slot: Slot) -> &'a Question<'a> {
        let date = self.table.dates[self.row.0][&Local::Question(gap)];
        &self.table.questions.0[&(date, slot)]
    }

    pub fn needs(self, f: &Function, gap: usize, slot: Slot) -> (Vec<Restriction>, bool, Id) {
        let q = self.question(gap, slot);
        let bit = self.row.bit();
        let rules = self.table.restrictions(f, q, q.on(bit), None);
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

impl Table<'_> {
    // From a disjoint obstacle, ascend to the first choice
    // entered by the proposed use. All paths through the
    // selected sibling belong to the new "where" clause.
    fn sibling(&self, mut d: Date, arrivals: Ways) -> Result<Other> {
        while let Some((span, i)) = self.columns[d].position.leg {
            let choice = &self.structure.forks[&span];
            if self.crossing(choice.split) & arrivals != 0 {
                let entrances = self.crossing(choice.entrances[i]);
                ensure!(entrances & arrivals == 0, "overlapping alternatives");
                let kind = match self.fork(choice.split)?.arms[i].label {
                    history::Label::Case { .. } => Alternative::Arm,
                    _ => Alternative::Branch,
                };
                return Ok(Other { entrances, kind });
            }
            d = choice.split;
        }
        bail!("missing separating choice")
    }

    // One example proves refusal. Its two actions need not occur
    // on the same set of visits, or even at the proposed edit.
    fn example(
        &self,
        file: &File,
        f: &Function,
        at: Date,
        x: &history::Interference,
        links: &mut Vec<Site>,
    ) -> Result<Extension> {
        let row = Row(x.visit);
        let h = self.history(row);
        let arrivals = self.crossing(at);
        let order = |d| {
            if self.crossing(d) & arrivals == 0 {
                Relative::Apart
            } else if d < at {
                Relative::Before
            } else {
                Relative::After
            }
        };
        let Action::Borrow { source, access, .. } = h.events[x.issue].action else {
            bail!("extension without a loan")
        };
        let owner = &f.bindings[source.slot];
        let date = self.date(row, Local::Event(x.issue))?;
        let selected = h.events[x.issue].action.selection().map(|(_, s)| s);
        let field = selected.map(|s| s.spelling.clone());
        let issue = Act {
            owner: owner.label.clone(),
            declaration: owner.token.start,
            through: access.through,
            change: match access.kind {
                BorrowKind::Mutable => Change::Borrow(field),
                BorrowKind::Shared => Change::SharedBorrow(field),
                BorrowKind::Reserved => bail!("cannot extend a reservation"),
            },
            site: source.occurrence().start,
            line: x.from,
            visits: self.crossing(date),
            order: order(date),
        };
        ensure!(issue.order == Relative::Before, "no issue before extension");

        let mut other = None;
        let conflict = if let Some((lost, _)) = x.conflict {
            let d = self
                .conflict_date(row, lost, x.issue)?
                .context("missing conflict")?;
            let why = describe::loss::Obstruction::new(file, f, h, x.issue, lost);
            links.extend(why.links(f));
            if order(d) == Relative::Apart {
                other = Some(self.sibling(d, arrivals)?);
            }
            Some(why.act(f, self.crossing(d), order(d)))
        } else {
            links.extend([owner.token, source.token]);
            links.extend(selected.map(|s| s.token).or(source.receiver));
            None
        };
        Ok(Extension {
            arrivals,
            witnesses: x.witnesses,
            issue,
            conflict,
            other,
        })
    }

    fn restrictions(
        &self,
        f: &Function,
        q: &Question<'_>,
        clauses: Vec<Clause>,
        ways: Option<Ways>,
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
                    coverage: ways.map_or(Coverage::LOCAL, |arrivals| Coverage {
                        arrivals,
                        on: c.support,
                    }),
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
        let subject = self.groups.place(s);
        let b = &f.bindings[subject.slot];
        let name = &subject.field.map_or_else(
            || b.label.clone(),
            |i| crate::steps::words::part(&b.label, &b.members[i].name),
        );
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
        let first = self.groups.first(s);
        // A receiver can itself be the name that takes over the
        // spelling. Count its one link just as Word::also does.
        let extra = hidden
            .is_some_and(|t| first.is_none_or(|(_, field)| field.token != f.bindings[t].token));
        let header = 1 + 2 * usize::from(first.is_some()) + usize::from(extra);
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
                if !matches!(
                    entries.get(r).map(|item| &item.word.claim),
                    Some(Claim::AtBreak(Line::MissingRoot { .. }, _))
                ) {
                    states.add(self, r, State::Moved(k))?;
                }
            }
        }
        let mut joint = Across {
            name: name.clone(),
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
            let visits = match position {
                When::Here(d) => self.crossing(d),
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
            for (r, &receipt) in ids.iter() {
                let h = self.history(r);
                let reference = &h.shared.references[&receipt];
                let loss = describe::loss::Obstruction::new(
                    file,
                    f,
                    h,
                    reference.obstacle().context("missing cause")?,
                    reference.lost.context("missing loss")?,
                );
                causes.put(r, (visits, update, loss))?;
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
                    let (visits, update, loss) = causes.get(r).context("unpaid cost")?;
                    let links = loss.links(f);
                    ensure!(
                        i.word.pieces.ends_with(&links),
                        "different conflict evidence"
                    );
                    if let Some(why) = via {
                        supplier.get_or_insert((why, i.word.pieces[header]));
                    }
                    let mut act = loss.act(f, *visits, Relative::Before);
                    ensure!(
                        act.through == *through
                            && act.owner == *owner
                            && act.line == *line
                            && act.change == *cause,
                        "different local explanations"
                    );
                    if *update && matches!(cause, Change::Assignment(_)) {
                        act.change = Change::Update(cause.field().map(str::to_owned));
                    }
                    losses.push((act, links));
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
                            let h = self.history(r);
                            let selection = self.delivery.projections[r.0].get(&id);
                            if let Some(p) = selection.filter(|p| !p.named) {
                                // A noun can describe one address. For alternatives
                                // retain the projection as well as its external base.
                                let from = h.shared.targets[&id].call;
                                let base = if let Some(k) = from {
                                    let Action::Call { path, .. } = h.events[k].action else {
                                        bail!("missing projected call")
                                    };
                                    origins.push(path);
                                    self.labels.calls[&path.start].clone()
                                } else {
                                    owner.label.clone()
                                };
                                Referent::Projected {
                                    base,
                                    field: p.part.clone(),
                                    input: from.is_none(),
                                }
                            } else {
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
                                        let Action::Call { path, .. } = h.events[call].action
                                        else {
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
                        sources.insert(source.occurrence().bounds(), source);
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
                for source in sources.into_values() {
                    word = word.also(source.token).also(source.occurrence());
                }
            }
        }
        let moves = states.moves(ways);
        let available = moves.is_none() && !states.empty;
        let product = entries.iter().any(|(_, i)| {
            matches!(
                i.word.claim,
                Claim::AtBreak(Line::Record(_) | Line::MissingRoot { .. }, _)
            )
        });
        let general = product && !same
            || !losses.is_empty()
            || !joint.targets.is_empty()
            || extension.is_some()
            || (open != 0 && !same);
        if general {
            joint.empty = states.empty;
            joint.moves = moves;
            if !losses.is_empty() {
                // Give each distinct first obstruction all three of its
                // links, even when neighbouring triples share a token.
                word.pieces.truncate(header);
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
                            inputs.extend(describe::input_sites(h, id));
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
                            if !losses.iter().any(|(_, links)| links.contains(&site)) {
                                word = word.also(site);
                            }
                        }
                    }
                }
                let mut seen = BTreeSet::new();
                for (_, links) in &losses {
                    if seen.insert(links.iter().map(|s| s.bounds()).collect::<Vec<_>>()) {
                        word.pieces.extend(links);
                    }
                }
                for (_, i) in entries.iter() {
                    if matches!(
                        i.word.claim,
                        Claim::AtBreak(
                            Line::Borrowed { .. } | Line::Record(_) | Line::MissingRoot { .. },
                            _
                        )
                    ) {
                        for &site in &i.word.pieces {
                            word = word.also(site);
                        }
                    }
                }
                joint.obstacles = Conflicts {
                    arrivals: ways,
                    acts: losses.into_iter().map(|(a, _)| a).collect(),
                };
            }
            if product {
                joint.fields = Some(self.field_reasons(f, at, s, entries)?);
            } else {
                joint.restrictions = self.restrictions(f, q, q.clauses(), Some(ways));
                joint.until = until.into_iter().collect();
                joint.several = q.several != 0;
            }
            let mut sites = BTreeMap::new();
            for reason in q.holders.values() {
                for (r, support) in reason.iter() {
                    for d in &support.witnesses {
                        let Action::Borrow { source, .. } = self.history(r).events[d.issue].action
                        else {
                            unreachable!()
                        };
                        sites.insert(source.token.bounds(), source.token);
                    }
                }
            }
            for site in sites.into_values() {
                word = word.also(site);
            }
            if let Some(x) = extension {
                let mut links = vec![];
                joint.extension = Some(self.example(file, f, at, x, &mut links)?);
                // A hypothetical conflict also identifies its issue.
                // A self-conflict just needs the owner and issue.
                let rest = word.pieces.split_off(1);
                word.pieces.extend(links);
                for site in rest {
                    word = word.also(site);
                }
            }
            joint.opposite = ways.count_ones() == 2
                && joint.moves.is_some()
                && open.count_ones() == 1
                && !joint.several
                && matches!(joint.restrictions.as_slice(), [r] if r.access.direct_shared()
                    && matches!(r.holders.as_slice(),[k] if k.need<Need::Lifetime));
            word.claim = joined(Join::Across(Box::new(joint)));
        } else if let Claim::AtBreak(Line::Borrowed { until: dates, .. }, _) = &mut word.claim {
            *dates = until.into_iter().collect();
        } else if !product && !available {
            let claim = if let Some(moves) = moves {
                joined(Join::Unavailable {
                    name: name.clone(),
                    moves,
                    empty: states.empty,
                })
            } else if states.full {
                joined(Join::MaybeEmpty(name.clone()))
            } else {
                word.claim
            };
            word.claim = claim;
            // A bare name can lose its earlier supplier when all
            // we promise here is absence. A field has no such
            // supplier. Keep its heading and the selector of each
            // move, even if that was the only use on its way.
            if subject.field.is_none() {
                word.pieces.truncate(header);
            }
        }
        word = states.links(word);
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
