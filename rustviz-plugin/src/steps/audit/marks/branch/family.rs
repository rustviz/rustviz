//! Obligations before looking at the figure. Partition by what is owed
//! at a particular column and occurrence, then require every marked
//! group to account for exactly the contributing local event IDs.
mod fresh;
use super::*;
use crate::steps::{
    answer::Permissions,
    history::{Action, Mode, State},
    words::{Exit, Join, Line},
    written::Binding,
};

pub(super) struct Visit<'a> {
    pub history: Facts<'a>,
    pub c: Contract,
    pub geo: Geometry,
    pub stops: Vec<Vec<lane::Stop>>,
}

pub(in crate::steps::audit) struct Fork {
    pub syntax: history::Fork,
    pub ways: Ways,
    pub choices: Vec<Ways>,
    pub columns: BTreeSet<Slot>,
    /// If present this column begins separately on each arm.
    pub fresh: Option<Slot>,
    /// The tested temporary of an if let ends separately on both ways.
    pub spent: Option<Slot>,
}

#[derive(Default)]
struct Losses {
    moved: Ways,
    empty: Ways,
    sites: BTreeMap<usize, Site>,
}

impl Losses {
    fn observe(&mut self, bit: Ways, h: &Facts<'_>, slot: Slot, state: State) -> Result<()> {
        match state {
            State::Empty => self.empty |= bit,
            State::Moved(k) => {
                let Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } = h.events[k].action
                else {
                    bail!("wrong loss")
                };
                ensure!(
                    source.slot == slot && h.events[k].row == source.token.first,
                    "wrong loss source"
                );
                self.moved |= bit;
                self.sites.insert(source.token.start, source.token);
            }
            State::Full(_) => {}
        }
        Ok(())
    }

    fn dates(&self) -> Vec<usize> {
        let lines: BTreeSet<_> = self.sites.values().map(|s| s.first).collect();
        lines.into_iter().collect()
    }

    fn link(&self, word: Sentence) -> Sentence {
        self.sites.values().fold(word, |w, &s| w.to(Some(s)))
    }
}

#[derive(Default)]
pub(super) struct Dot {
    pub ways: Ways,
    pub destroyed: Ways,
    pub changes: Vec<(usize, usize)>,
}

impl Dot {
    pub fn words(
        &self,
        visits: &[Visit<'_>],
        f: &Function,
        s: Slot,
        fact: Fact,
    ) -> Result<(usize, Vec<Sentence>)> {
        let mut before = None;
        let mut last_field: Option<Option<Sentence>> = None;
        let mut storage = None;
        let mut main: Option<(usize, Sentence)> = None;
        let mut exits = Losses::default();
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            let mut iter = change.words.iter().rev().peekable();
            if fact == Fact::End(s) {
                let remains = iter
                    .next_if(|w| matches!(w.fact, Fact::Storage(..)))
                    .map(|w| w.printed(&visit.history));
                ensure!(
                    *storage.get_or_insert_with(|| remains.clone()) == remains,
                    "different surviving borrows"
                );
            }
            let word = iter.next().context("empty change")?.printed(&visit.history);
            ensure!(word.fact == fact, "wrong evidence key");
            let (row, common) = main.get_or_insert((change.row, word.clone()));
            ensure!(
                change.row == *row && word.sites == common.sites,
                "different positions"
            );
            if matches!(word.claim, Claim::Tested { .. } | Claim::TestEnd(_)) {
                let end = matches!(word.claim, Claim::TestEnd(_));
                ensure!(
                    visit.c.columns[s].result()
                        && word.claim == common.claim
                        && change.destruction == end.then_some(change.order)
                        && change.after == (!end).then_some(Access::Waiting)
                        && match visit.history.events[change.order].action {
                            Action::Call { .. } => !end,
                            Action::Drop {
                                cause: history::Cause::Test { .. },
                                ..
                            } => end,
                            _ => false,
                        },
                    "wrong test result"
                );
            } else if matches!(word.claim, Claim::TemporaryEnd(..)) {
                ensure!(
                    word.claim == common.claim
                        && change.after.is_none()
                        && match visit.history.events[change.order].action {
                            Action::Drop {
                                cause: history::Cause::Discard,
                                ..
                            } => change.destruction == Some(change.order),
                            Action::EndTemporary { dropped, .. } =>
                                change.destruction == dropped.then_some(change.order),
                            _ => false,
                        },
                    "wrong end of temporary result"
                );
            } else if visit.c.columns[s].result() {
                let installed = matches!(word.claim, Claim::Install { .. });
                ensure!(
                    change.destruction.is_none()
                        && word.claim == common.claim
                        && change.after == (!installed).then_some(Access::Waiting)
                        && match visit.history.events[change.order].action {
                            Action::Write { .. } => installed,
                            Action::Save { .. } => !installed,
                            _ => false,
                        },
                    "different result transfers"
                );
            } else if fact == Fact::End(s) {
                ensure!(change.after.is_none(), "ongoing exit");
                exits.observe(1 << v, &visit.history, s, visit.history.exit[s])?;
            } else {
                ensure!(
                    word.claim == common.claim && change.after.is_some(),
                    "different transfers"
                );
                if matches!(word.claim, Claim::Fresh(..)) {
                    let input = iter.next().map(|w| w.printed(&visit.history));
                    ensure!(
                        input
                            .as_ref()
                            .is_none_or(|w| matches!(w.claim, Claim::Contribute { .. }))
                            && *last_field.get_or_insert_with(|| input.clone()) == input,
                        "inconsistent final input"
                    );
                }
                if change.destruction.is_some() && !change.through(&visit.history, s) {
                    let old = iter
                        .next()
                        .context("replacement text")?
                        .printed(&visit.history);
                    ensure!(matches!(old.fact, Fact::Prior(_)), "wrong replaced value");
                    before = Some(old);
                }
            }
            ensure!(iter.next().is_none(), "extra obligations at branch dot");
        }
        let (row, mut word) = main.context("no change")?;
        let words = if fact == Fact::End(s) {
            let b = f.bindings.get(s).context("ending an unnamed result")?;
            let empty = exits.empty | exits.moved;
            let owed = if drops(&b.ty) { self.ways & !empty } else { 0 };
            ensure!(owed == self.destroyed, "wrong destruction at scope end");
            let why = if owed != 0 {
                if owed == self.ways {
                    Exit::Dropped
                } else {
                    Exit::MaybeDropped {
                        still: exits.empty == 0,
                    }
                }
            } else if exits.moved == 0 {
                Exit::Plain
            } else if exits.moved == self.ways && exits.sites.len() == 1 {
                Exit::Moved(exits.dates()[0])
            } else {
                Exit::Departed {
                    lines: exits.dates(),
                    possible: exits.moved != self.ways,
                }
            };
            word.claim = Claim::Leaves(b.label.clone(), b.ty.clone(), why);
            std::iter::once(exits.link(word))
                .chain(storage.flatten())
                .collect()
        } else if let Some(mut old) = before {
            let b = f.bindings.get(s).context("replacing an unnamed result")?;
            if let Claim::Install { name, moved, .. } = &word.claim {
                ensure!(
                    *moved && *name == b.label && drops(&b.ty),
                    "wrong incoming replacement"
                );
                word.claim = Claim::AfterDrop(b.label.clone());
                old.claim = Claim::OldValue(b.label.clone(), b.ty.clone());
            } else if let Claim::Finish { number, ty, to } = &word.claim {
                use crate::steps::words::{Delivery, To};
                ensure!(
                    ty == &b.ty && drops(ty) && to == &Delivery::Named(b.label.clone()),
                    "wrong installed product"
                );
                word.claim = Claim::Move(format!("◇{number}"), To::Named(b.label.clone()));
            }
            if self.destroyed != self.ways {
                let still = self.changes.iter().all(|&(v, i)| {
                    let visit = &visits[v];
                    let store = visit.c.columns[s].changes[i].order;
                    visit.history.events[..store]
                        .iter()
                        .any(|e| match e.action {
                            Action::Enter { slot } => slot == s,
                            Action::Write { target, .. } => target.slot == s,
                            _ => false,
                        })
                });
                old.claim = Claim::MaybeReplaced {
                    name: b.label.clone(),
                    ty: b.ty.clone(),
                    still,
                };
            }
            vec![old, word]
        } else if let Some(Some(field)) = last_field {
            vec![field, word]
        } else {
            vec![word]
        };
        Ok((row, words))
    }
}

pub(super) struct Gap {
    pub ways: Ways,
    pub first: usize,
    pub last: usize,
    pub state: Access,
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
    fn collect(f: &Function, family: &Family<'_>) -> Result<BTreeMap<(Slot, usize), Self>> {
        let mut groups = BTreeMap::new();
        for (v, visit) in family.visits.iter().enumerate() {
            let bit = 1 << v;
            let h = &visit.history;
            for (s, col) in visit.c.columns.iter().enumerate() {
                for g in &col.intervals {
                    let (Fact::Gap(k, slot), Claim::AtBreak(_, rights)) =
                        (g.word.fact, &g.word.claim)
                    else {
                        bail!("missing interval")
                    };
                    let cut = &h.gaps[k];
                    let index = cut.active.binary_search(&s).ok().context("inactive gap")?;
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
                    if f.bindings[s].ty.has_lifetimes() || !cut.slots[index].demands.is_empty() {
                        group.reasons.push((bit, &g.word));
                    }
                    group.premises.push(&g.word.claim);
                    group.ways |= bit;
                    group.loss.observe(bit, h, s, cut.slots[index].state)?;
                }
            }
        }
        let mut gaps = BTreeMap::new();
        for ((slot, row), group) in groups {
            let word = group.word(f, slot, family.paired.as_ref())?;
            ensure!(word.fact == Fact::Gap(row, slot), "wrong joined question");
            conclusion(&f.bindings[slot], &word.claim, &group.premises)
                .with_context(|| format!("statement for {} on L{row}", f.bindings[slot].label))?;
            if !family.visits[0].c.omitted.contains(&slot) {
                gaps.insert(
                    (slot, row),
                    Self {
                        ways: group.ways,
                        first: row,
                        last: group.last,
                        state: group.state,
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
    fn joined(&self, form: Join) -> Claim {
        Claim::AtBreak(Line::Joined(form, self.winner.clone()), self.rights)
    }

    fn reasons(&self, slot: Slot, binding: &Binding) -> Result<Sentence> {
        use crate::steps::words::Change;
        let fact = Fact::Gap(self.first, slot);
        let mut first = self.reasons[0].1.clone();
        first.fact = fact;
        let mut conflicts =
            BTreeMap::<(&str, bool), (Ways, Vec<(&Change, BTreeSet<usize>)>)>::new();
        let mut order = vec![];
        let mut links = vec![];
        let mut dates = BTreeSet::new();
        let mut lifetime = false;
        let mut result = None;
        let mut by_base = BTreeMap::<_, Vec<Site>>::new();
        for &(bit, w) in &self.reasons {
            match line(w)? {
                Line::Invalid {
                    carried,
                    via,
                    name,
                    owner,
                    cause,
                    line,
                    hidden,
                    through,
                } => {
                    ensure!(
                        name == &binding.label
                            && if *carried {
                                !binding.ty.inner_lifetimes().is_empty() && via.is_none()
                            } else {
                                reference(&binding.ty)
                            }
                            && self.state == Access::None
                            && hidden == &self.winner
                            && if via.is_some() {
                                w.sites.len() >= 5 + usize::from(self.winner.is_some())
                            } else {
                                w.sites.len() == 4 + usize::from(self.winner.is_some())
                            },
                        "wrong unusable reference"
                    );
                    // One way can lose the input of a call and
                    // another the pointer used for a later reborrow.
                    if let Some(call) = via {
                        ensure!(
                            *result.get_or_insert(call) == call,
                            "different sources for one result"
                        );
                    }
                    let key = (owner.as_str(), *through);
                    let (support, reasons) = conflicts.entry(key).or_insert_with(|| {
                        order.push(key);
                        (0, vec![])
                    });
                    *support |= bit;
                    let k = cause.phrase_key();
                    if let Some((_, rows)) = reasons.iter_mut().find(|(a, _)| *a == k) {
                        rows.insert(*line);
                    } else {
                        reasons.push((k, BTreeSet::from([*line])));
                    }
                    let (prefix, proof) = w.sites.split_at(w.sites.len() - 3);
                    let marks = by_base.entry(key).or_default();
                    if marks.is_empty() {
                        marks.extend_from_slice(proof);
                    } else {
                        ensure!(marks[..2] == proof[..2], "different issue at one base");
                        if !marks.contains(&proof[2]) {
                            marks.push(proof[2]);
                        }
                    }
                    for &s in prefix {
                        if !links.contains(&s) {
                            links.push(s);
                        }
                    }
                }
                Line::Borrowed {
                    until, restriction, ..
                } => {
                    lifetime |= restriction.lifetime;
                    let Claim::AtBreak(
                        Line::Borrowed {
                            until: ref mut previous,
                            restriction: ref mut old,
                            ..
                        },
                        _,
                    ) = first.claim
                    else {
                        bail!("loan at only some visits")
                    };
                    old.lifetime = restriction.lifetime;
                    *previous = until.clone();
                    ensure!(
                        until.len() == 1 && first.claim == w.claim,
                        "different holders"
                    );
                    dates.insert(until[0]);
                    for &s in &w.sites {
                        first = first.to(Some(s));
                    }
                }
                _ => {}
            }
        }
        if !conflicts.is_empty() {
            ensure!(dates.is_empty(), "restriction in place of an obstacle");
            let mut obstacles = Vec::new();
            // Discard the extra mention of any input which
            // already has its own group in the conclusion.
            links.retain(|site| !by_base.values().any(|group| group[1] == *site));
            for (owner, through) in order {
                links.extend(
                    by_base
                        .remove(&(owner, through))
                        .context("unlinked conflict")?,
                );
                let (ways, mut reasons) = conflicts.remove(&(owner, through)).unwrap();
                reasons.sort_by_key(|(_, rows)| rows.first().copied());
                obstacles.push(crate::steps::words::Obstruction {
                    owner: owner.into(),
                    through,
                    causes: reasons
                        .into_iter()
                        .map(|(why, rows)| (why.clone(), rows.into_iter().collect()))
                        .collect(),
                    possible: ways != self.ways,
                });
            }
            let claim = self.joined(Join::InvalidOnWays {
                name: binding.label.clone(),
                via: result.cloned(),
                obstacles,
                empty: self.loss.empty != 0,
                moves: self.loss.dates(),
            });
            return Ok(self.loss.link(Sentence {
                fact,
                claim,
                sites: links,
            }));
        }
        if let Claim::AtBreak(
            Line::Borrowed {
                until, restriction, ..
            },
            _,
        ) = &mut first.claim
        {
            restriction.lifetime = lifetime;
            ensure!(
                self.reasons
                    .iter()
                    .all(|(_, w)| matches!(w.claim, Claim::AtBreak(Line::Borrowed { .. }, _))),
                "missing restriction"
            );
            *until = dates.into_iter().collect();
        } else {
            ensure!(
                self.reasons
                    .iter()
                    .all(|(_, w)| w.claim == first.claim && w.sites == first.sites),
                "different references"
            );
        }
        Ok(first)
    }

    fn word(&self, f: &Function, slot: Slot, paired: Option<&fresh::Return>) -> Result<Sentence> {
        let b = &f.bindings[slot];
        let name = b.label.clone();
        if let Some(pair) = paired.filter(|_| self.ways == 3) {
            if let Some(w) = pair.answer(f, self, slot)? {
                return Ok(w);
            }
        }
        if !self.reasons.is_empty()
            && ((self.loss.empty == 0 && self.loss.moved == 0)
                || self.premises.iter().any(|w| {
                    matches!(
                        w,
                        Claim::AtBreak(Line::Borrowed { .. } | Line::Invalid { .. }, _)
                    )
                }))
        {
            ensure!(
                self.reasons.iter().fold(0, |sum, (bit, _)| sum | bit) == self.ways,
                "missing reason on a visit"
            );
            return self.reasons(slot, b);
        }
        let loss = &self.loss;
        let first = self.premises[0];
        let winner = self.selector.map(|s| f.bindings[s].token);
        if winner.is_some() && loss.moved == 0 && (loss.empty == 0 || loss.empty == self.ways) {
            ensure!(
                matches!(first, Claim::AtBreak(Line::Shadow { .. }, _)),
                "hidden value missing"
            );
            return Ok(
                Sentence::at(Fact::Gap(self.first, slot), first.clone(), b.token).to(winner),
            );
        }
        let claim = match (loss.moved, loss.empty) {
            (0, 0) => Claim::AtBreak(Line::Full(name, b.ty.clone()), self.rights),
            (0, k) if k == self.ways => Claim::AtBreak(Line::Empty(name), self.rights),
            (0, _) => self.joined(Join::MaybeEmpty(name)),
            (m, e) => self.joined(Join::Unavailable {
                name,
                lines: loss.dates(),
                possible: (m | e) != self.ways,
                empty: e != 0,
            }),
        };
        Ok(loss.link(Sentence::at(Fact::Gap(self.first, slot), claim, b.token).to(winner)))
    }
}

#[derive(Default)]
pub(super) struct Family<'a> {
    pub visits: Vec<Visit<'a>>,
    pub forks: BTreeMap<usize, Fork>,
    pub arms: BTreeMap<Ways, (usize, Sentence)>,
    pub dots: BTreeMap<(Slot, Fact), Dot>,
    pub gaps: BTreeMap<(Slot, usize), Gap>,
    pub glyphs: BTreeMap<Fact, Ways>,
    pub paired: Option<fresh::Return>,
}

// A fresh column can first receive individual fields. They must
// precede the whole receipt in this arm, with no intervening effect.
fn first_receipt(col: &Column, arm: std::ops::Range<usize>) -> Result<&Change> {
    let mut prefix = false;
    for d in &col.changes {
        ensure!(
            arm.contains(&d.order) && d.destruction.is_none(),
            "interrupted first receipt"
        );
        let word = d.words.last().context("empty receipt")?;
        if !matches!(word.claim, Claim::Contribute { .. }) {
            ensure!(
                !prefix || matches!(word.claim, Claim::Fresh(..)),
                "missing whole receipt"
            );
            return Ok(d);
        }
        ensure!(
            d.words.len() == 1 && d.after == Some(Access::None),
            "unearned access to a partial product"
        );
        prefix = true;
    }
    bail!("incomplete initial assembly")
}

// Determine every incidence from the complete contracts. These
// columns already owe a control mark, before considering an excerpt.
pub(in crate::steps::audit) fn forks(
    m: &Member<'_>,
    places: &[ResultPlace],
    tests: &[Tested],
    first: Slot,
) -> Result<BTreeMap<usize, Fork>> {
    let mut forks = BTreeMap::new();
    let f = m.f;
    for (v, (h, c)) in m.visits.iter().zip(&m.contracts).enumerate() {
        let bit = 1 << v;
        for t in &h.turns {
            let fork = forks.entry(t.fork.test.start).or_insert_with(|| Fork {
                syntax: t.fork.clone(),
                ways: 0,
                choices: vec![0; t.fork.arms.len()],
                columns: BTreeSet::new(),
                fresh: None,
                spent: tests
                    .iter()
                    .find(|p| p.choice == t.fork.extent && p.split)
                    .and_then(|p| p.slot),
            });
            ensure!(
                fork.syntax == t.fork && fork.ways & bit == 0,
                "repeated or inconsistent fork"
            );
            let mut fresh = None;
            for (s, col) in c.columns.iter().enumerate() {
                // A previously written name with a change in an
                // arm either continues or receives its first value.
                let inside = |i: &usize| (t.start..t.end).contains(i);
                let region = t.fork.extent;
                let during = |span: Site| region.start <= span.start && span.end <= region.end;
                let expires = h.shared.references.values().any(|r| {
                    r.slot == s
                        && r.lost.is_some_and(|loss| match loss {
                            history::Loss::Close(x) => during(f.bindings[x].scope),
                            history::Loss::Move(i)
                            | history::Loss::Borrow(i)
                            | history::Loss::Activation(i)
                            | history::Loss::Replace(i)
                            | history::Loss::SharedBorrow(i)
                            | history::Loss::Read(i)
                            | history::Loss::Reservation(i)
                            | history::Loss::Update(i) => inside(&i),
                        })
                });
                let touched = col.changes.iter().any(|d| {
                    d.after.is_some()
                        && match d.words[0].fact {
                            Fact::Release(k) => match h.shared.ends[k].point {
                                history::End::Entry { turn, .. } => {
                                    during(h.turns[turn].fork.extent)
                                }
                                history::End::Use(u) => inside(&u.after),
                            },
                            _ => inside(&d.order),
                        }
                });
                if s >= first {
                    if fork.spent == Some(s) {
                        ensure!(
                            col.changes.len() == 2
                                && col.changes[1].destruction.is_some_and(|i| inside(&i)),
                            "missing end of tested value"
                        );
                        fork.columns.insert(s);
                    }
                } else if col.result() {
                    let place = places
                        .iter()
                        .find(|r| r.slot == s)
                        .context("missing result column")?;
                    // Follow only choices actually supplying this place.
                    // A complete inner assignment may be local to an arm.
                    if touched
                        && place.choice.start <= region.start
                        && region.end <= place.choice.end
                    {
                        let supply = &col.changes[0];
                        let e = &h.events[supply.order];
                        let body = t.fork.arms[t.arm].body.context("result on skip")?;
                        let leaf = e.arm_value.context("missing selected supply")?;
                        ensure!(
                            matches!(e.action,Action::Save{choice,..} if choice==place.choice)
                                && body.start <= leaf.start
                                && leaf.end <= body.end
                                && fresh.replace(s).is_none(),
                            "wrong waiting result"
                        );
                        fork.columns.insert(s);
                    }
                } else if f.bindings[s].token.start < t.fork.extent.start && (touched || expires) {
                    fork.columns.insert(s);
                    let first = &col.changes[0];
                    if first.order >= t.start {
                        let receipt = first_receipt(col, t.start..t.end)?;
                        let event = &h.events[receipt.order];
                        let site = event.arm_value.context("missing initial supplier")?;
                        let region = t.fork.arms[t.arm].body.context("initial value on a skip")?;
                        ensure!(
                            matches!(event.action, Action::Write { target, .. }
                                if target.token == f.bindings[s].token)
                                && region.start <= site.start
                                && site.end <= region.end
                                && fresh.replace(s).is_none(),
                            "wrong first receipt in arm"
                        );
                    }
                }
            }
            ensure!(
                fork.ways == 0 || fork.fresh == fresh,
                "different result slots"
            );
            fork.fresh = fresh;
            fork.ways |= bit;
            fork.choices[t.arm] |= bit;
        }
    }
    Ok(forks)
}

impl<'a> Family<'a> {
    pub fn derive(file: &File, grid: &Grid, m: &mut Member<'a>, width: Px) -> Result<Self> {
        let mut family = Self {
            forks: std::mem::take(&mut m.forks),
            ..Self::default()
        };
        let f = m.f;
        let neutral = m.contracts[0].columns.len();
        for (v, (h, mut c)) in std::mem::take(&mut m.visits)
            .into_iter()
            .zip(std::mem::take(&mut m.contracts))
            .enumerate()
        {
            let bit = 1 << v;
            let geo = Geometry::new(width, &h, &c)?;
            c.project(&h)?;
            for k in c.printed.keys() {
                *family.glyphs.entry(*k).or_default() |= bit;
            }
            for (s, col) in c.columns.iter().enumerate() {
                if c.omitted.contains(&s) {
                    continue;
                }
                for (i, d) in col.changes.iter().enumerate() {
                    let word = d
                        .words
                        .iter()
                        .rev()
                        .find(|w| !matches!(w.fact, Fact::Storage(..)))
                        .context("missing change word")?
                        .printed(&h);
                    let dot = family.dots.entry((s, word.fact)).or_default();
                    ensure!(
                        dot.ways & bit == 0,
                        "two changes with the same role and occurrence"
                    );
                    dot.ways |= bit;
                    if d.destruction.is_some() {
                        dot.destroyed |= bit;
                    }
                    dot.changes.push((v, i));
                }
            }
            let stops = (0..=neutral).map(|_| vec![]).collect();
            family.visits.push(Visit {
                history: h,
                c,
                geo,
                stops,
            });
        }
        // A choice is owed one lower ring with all its legs. An
        // unlabelled column spans exactly the choices with no other
        // join, and the ancestors between two such choices.
        let empty: Vec<_> = family
            .forks
            .values()
            .filter(|b| b.columns.iter().all(|s| Some(*s) == b.spent))
            .map(|b| b.syntax.extent)
            .collect();
        for (&key, fork) in &mut family.forks {
            let span = fork.syntax.extent;
            if empty
                .iter()
                .any(|e| span.start <= e.start && e.end <= span.end)
                && empty
                    .iter()
                    .any(|e| e.start <= span.start && span.end <= e.end)
            {
                fork.columns.insert(neutral);
            }
            for (i, &ways) in fork.choices.iter().enumerate() {
                let (claim, site) = arm_label(file, grid, &fork.syntax, i)?;
                let word = Sentence::at(Fact::Way(key, i), claim, site);
                ensure!(
                    ways != 0 && family.arms.insert(ways, (key, word)).is_none(),
                    "unidentifiable arm"
                );
            }
        }
        family.paired = fresh::derive(f, &mut family)?;
        family.gaps = Gap::collect(f, &family)?;
        Ok(family)
    }
}
