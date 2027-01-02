//! One proposed edit and the reasons supporting or refusing it.
//! Local explanations supply the token links. Each varying part
//! is quantified over its own arrivals at the written position.
use super::super::{describe, Body, Fact, Interval, Word};
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{
        Across, Act, Alternative, BorrowKind, Change, Claim, Conflicts, Coverage, Extension, Join,
        Keeper, KeptBy, Line, Need, Other, Referent, Relative, Restriction,
    },
};
use questions::{Clause, Question, Target, When};

impl<'a> View<'a> {
    fn question(self, gap: usize, slot: Slot) -> &'a Question<'a> {
        let date = self.table.dates[self.row.0][&Local::Question(gap)];
        &self.table.questions.0[&(date, slot)]
    }

    pub fn needs(
        self,
        f: &Function,
        gap: usize,
        slot: Slot,
    ) -> (Vec<Restriction>, bool, Option<Id>) {
        let q = self.question(gap, slot);
        let bit = self.row.bit();
        let rules = self.table.restrictions(f, q, q.on(bit), None);
        let last = q.last.values().find_map(|o| o.get(self.row)).copied();
        assert_eq!(last.is_none(), q.beyond & bit != 0);
        (rules, q.several & bit != 0, last)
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
        let date = (x.issue >= h.first())
            .then(|| self.date(row, Local::Event(x.issue)))
            .transpose()?;
        let where_ = date.map_or(Relative::Earlier, order);
        let issue = Act {
            owner: owner.label.clone(),
            declaration: owner.token.start,
            through: access.through,
            change: match access.kind {
                BorrowKind::Mutable => Change::Borrow,
                BorrowKind::Shared => Change::SharedBorrow,
                BorrowKind::Reserved => bail!("cannot extend a reservation"),
            },
            site: source.token.start,
            line: x.from,
            visits: date.map_or_else(
                || self.past(source.token, &Change::Borrow),
                |d| self.crossing(d),
            ),
            order: where_,
        };
        links.extend([owner.token, source.token]);
        let loop_at = if issue.order != Relative::Before {
            let head = f
                .iteration
                .as_ref()
                .context("extension without a path to the issue")?
                .keyword;
            links.push(head);
            Some(head.first)
        } else {
            None
        };
        let mut other = None;
        let conflict = if let Some((lost, _)) = x.conflict {
            let d = self
                .conflict_date(row, lost, x.issue)?
                .context("missing conflict")?;
            let why = describe::loss::Obstruction::new(file, f, h, x.issue, lost);
            links.push(why.site);
            if loop_at.is_none() && order(d) == Relative::Apart {
                other = Some(self.sibling(d, arrivals)?);
            }
            Some(why.act(f, self.crossing(d), order(d)))
        } else {
            None
        };
        Ok(Extension {
            arrivals,
            witnesses: x.witnesses,
            loop_at,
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
                states.add(self, r, State::Moved(k))?;
            }
        }
        states.repaired(self, f, s, q.answers.iter().map(|(r, a)| (r, a.state)));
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
            let visits = match position {
                When::Here(d) => self.crossing(d),
                When::Before(row, _) => row.bit(),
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
                causes.put(r, (visits, update))?;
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
                    let &(visits, update) = causes.get(r).context("unpaid cost")?;
                    // A later generation can invalidate an address
                    // made at this very token. A set of links then
                    // has fewer members than there are roles.
                    let h = self.history(r);
                    let State::Full(receipt) = q.answers.get(r).context("missing answer")?.state
                    else {
                        bail!("lost empty binding")
                    };
                    let reference = &h.shared.references[&receipt];
                    let loss = reference.lost.context("missing first loss")?;
                    let issue = reference
                        .obstacle()
                        .context("missing loan of lost reference")?;
                    let why = describe::loss::Obstruction::new(file, f, h, issue, loss);
                    let prefix = &i.word.pieces;
                    let links = [
                        f.bindings[why.source.slot].token,
                        why.source.token,
                        why.site,
                    ];
                    let (visits, order) = if loss.before(h.first()) {
                        (self.past(why.site, &why.cause), Relative::Earlier)
                    } else {
                        (visits, Relative::Before)
                    };
                    if let Some(why) = via {
                        supplier.get_or_insert((why, prefix[1 + usize::from(hidden.is_some())]));
                    }
                    let act = Act {
                        owner: owner.clone(),
                        declaration: links[0].start,
                        through: *through,
                        change: if update && *cause == Change::Assignment {
                            Change::Update
                        } else {
                            cause.clone()
                        },
                        line: *line,
                        visits,
                        site: links[2].start,
                        order,
                    };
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
                        sources.insert(source.token.bounds(), source.token);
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
        let moves = states.moves(ways);
        let available = moves.is_none() && !states.empty;
        let general = !losses.is_empty()
            || !joint.targets.is_empty()
            || extension.is_some()
            || (open != 0 && !same);
        if general {
            joint.empty = states.empty;
            joint.moves = moves;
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
                            if !losses.iter().any(|(_, links)| links.contains(&site)) {
                                word = word.also(site);
                            }
                        }
                    }
                }
                let mut seen = BTreeSet::new();
                for (_, links) in &losses {
                    if seen.insert((links[1].bounds(), links[2].bounds())) {
                        word.pieces.extend(links);
                    }
                }
                for (_, i) in entries.iter() {
                    if matches!(i.word.claim, Claim::AtBreak(Line::Borrowed { .. }, _)) {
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
            joint.restrictions = self.restrictions(f, q, q.clauses(), Some(ways));
            joint.until = if q.beyond != 0 {
                vec![]
            } else {
                until.into_iter().collect()
            };
            joint.several = q.several != 0;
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
            *dates = if q.beyond != 0 {
                vec![]
            } else {
                until.into_iter().collect()
            };
        } else if !available {
            let claim = if let Some(moves) = moves {
                joined(Join::Unavailable {
                    earlier: false,
                    name: name.clone(),
                    moves,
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
        if let Some(syntax) = &f.iteration {
            let (row, &Local::Question(k)) = self.columns[at].visits.iter().next().unwrap() else {
                bail!("missing edit location")
            };
            let histories: Vec<_> = self.rows().map(|(_, a)| a.history).collect();
            word = super::super::repeat::qualify(
                file,
                f,
                syntax,
                &histories,
                (row.0, k),
                s,
                &b.label,
                word,
            );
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
