//! Obligations before looking at the figure. Partition by what is owed
//! at a particular column and occurrence, then require every marked
//! group to account for exactly the contributing local event IDs.
mod fresh;
use super::*;
use crate::steps::{
    history::{Action, Mode, State},
    words::Exit,
    written::Binding,
};

pub(super) struct Visit<'a> {
    pub history: &'a History,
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
    fn observe(&mut self, bit: Ways, h: &History, slot: Slot, state: State) -> Result<()> {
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
        let mut main: Option<(usize, Sentence)> = None;
        let mut exits = Losses::default();
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            let mut iter = change.words.iter().rev();
            let word = iter.next().context("empty change")?.printed();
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
                exits.observe(1 << v, visit.history, s, visit.history.exit[s])?;
            } else {
                ensure!(
                    word.claim == common.claim && change.after.is_some(),
                    "different transfers"
                );
                if change.destruction.is_some() {
                    let old = iter.next().context("replacement text")?.printed();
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
            vec![exits.link(word)]
        } else if let Some(mut old) = before {
            let b = f.bindings.get(s).context("replacing an unnamed result")?;
            if let Claim::Install { name, moved, .. } = &word.claim {
                ensure!(
                    *moved && *name == b.label && drops(&b.ty),
                    "wrong incoming replacement"
                );
                word.claim = Claim::AfterDrop(b.label.clone());
                old.claim = Claim::OldValue(b.label.clone(), b.ty.clone());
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
    loss: Losses,
    // The verdict is common, the evidence need not be.
    reasons: Vec<(Ways, Sentence)>,
    alternative: Option<Sentence>,
}

impl Gap {
    fn reasons(&self, slot: Slot, binding: &Binding) -> Result<Sentence> {
        use crate::steps::words::Change;
        let fact = Fact::Gap(self.first, slot);
        let mut first = self.reasons[0].1.clone();
        first.fact = fact;
        let mut lost = 0;
        let mut causes: Vec<(Change, BTreeSet<usize>)> = vec![];
        let mut invalid: Option<Sentence> = None;
        let mut dates = BTreeSet::new();
        for (bit, w) in &self.reasons {
            match &w.claim {
                Claim::Invalid {
                    name: r,
                    owner,
                    cause,
                    line,
                    hidden: None,
                    through: false,
                    mutable,
                } => {
                    // `let mut r = &x` is a shared reference. Losing
                    // its referent does not rule out replacing r.
                    ensure!(
                        matches!(
                            cause,
                            Change::End | Change::Borrow(_) | Change::Move | Change::Assignment
                        ) && r == &binding.label
                            && *mutable == binding.mutable
                            && matches!(binding.ty, Kind::Shared(_))
                            && self.state == Access::None
                            && w.sites.len() == 4,
                        "wrong unusable reference"
                    );
                    let loss = invalid.get_or_insert_with(|| w.clone());
                    ensure!(
                        loss.sites[..3] == w.sites[..3]
                            && matches!(&loss.claim, Claim::Invalid{owner:x,..} if x==owner),
                        "different invalidated references"
                    );
                    lost |= *bit;
                    if let Some((_, lines)) = causes.iter_mut().find(|(k, _)| k == cause) {
                        lines.insert(*line);
                    } else {
                        causes.push((cause.clone(), BTreeSet::from([*line])));
                    }
                    if !loss.sites.contains(&w.sites[3]) {
                        loss.sites.push(w.sites[3]);
                    }
                }
                Claim::Borrowed { until, .. } => {
                    let Claim::Borrowed {
                        until: ref mut previous,
                        ..
                    } = first.claim
                    else {
                        bail!("loan at only some visits")
                    };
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
        if let Some(mut loss) = invalid {
            let Claim::Invalid { name: r, owner, .. } = loss.claim else {
                unreachable!()
            };
            for (_, w) in &self.reasons {
                ensure!(
                    match &w.claim {
                        Claim::Invalid { .. } => true,
                        Claim::Reference(a, crate::steps::words::Referent::Local(b)) =>
                            a == &r && b == &owner && w.sites == loss.sites[..2],
                        _ => false,
                    },
                    "wrong alternative to a lost reference"
                );
            }
            causes.sort_by_key(|(_, dates)| dates.first().copied());
            loss.fact = fact;
            loss.claim = Claim::InvalidOnWays {
                name: r,
                owner,
                causes: causes
                    .into_iter()
                    .map(|(k, d)| (k, d.into_iter().collect()))
                    .collect(),
                possible: lost != self.ways,
            };
            return Ok(loss);
        }
        if let Claim::Borrowed { until, .. } = &mut first.claim {
            ensure!(
                self.reasons
                    .iter()
                    .all(|(_, w)| matches!(w.claim, Claim::Borrowed { .. })),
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

    pub fn word(&self, f: &Function, slot: Slot) -> Result<Sentence> {
        let b = &f.bindings[slot];
        let name = b.label.clone();
        if let Some(w) = &self.alternative {
            return Ok(w.clone());
        }
        if !self.reasons.is_empty() {
            ensure!(
                self.reasons.iter().fold(0, |sum, (bit, _)| sum | bit) == self.ways,
                "missing reason on a visit"
            );
            return self.reasons(slot, b);
        }
        let loss = &self.loss;
        let claim = match (loss.moved, loss.empty) {
            (0, 0) => Claim::Full(name, b.ty.clone()),
            (0, k) if k == self.ways => Claim::Empty(name),
            (0, _) => Claim::MaybeEmpty(name),
            (m, e) => Claim::Unavailable {
                name,
                lines: loss.dates(),
                possible: (m | e) != self.ways,
                empty: e != 0,
                mutable: b.mutable,
            },
        };
        Ok(loss.link(Sentence::at(Fact::Gap(self.first, slot), claim, b.token)))
    }
}

// At a dispatch only a named reference can carry a loan over
// the cut. Recover every demand from the resolved future reads,
// even if a second holder of the same issue would suffice.
fn check_departures(h: &History, visits: &[&History]) -> Result<()> {
    use history::{End, Origin};
    type Readers = BTreeMap<(Slot, Id), BTreeMap<usize, Site>>;
    for (turn, t) in h.turns.iter().enumerate() {
        let mut before = BTreeMap::<Id, Readers>::new();
        let mut after = BTreeSet::new();
        for other in visits {
            let Some(a) = other.turns.get(turn) else {
                continue;
            };
            if t.fork.test != a.fork.test
                || h.turns[..turn]
                    .iter()
                    .zip(&other.turns)
                    .any(|(x, y)| x.arm != y.arm || x.fork.test != y.fork.test)
            {
                continue;
            }
            ensure!(t.start == a.start, "different dispatch cuts");
            for event in &other.events[a.start..] {
                let (Action::Read {
                    source, receipt, ..
                }
                | Action::Borrow {
                    source, receipt, ..
                }
                | Action::Mention {
                    source,
                    receipt: Some(receipt),
                    ..
                }) = event.action
                else {
                    continue;
                };
                if receipt >= t.start {
                    continue;
                }
                let Some(r) = h.shared.references.get(&receipt) else {
                    continue;
                };
                let Origin::Issue(k) = r.origin else { continue };
                ensure!(
                    r.slot == source.slot
                        && other
                            .shared
                            .references
                            .get(&receipt)
                            .is_some_and(|x| x.origin == r.origin && x.slot == r.slot),
                    "wrong incoming carrier"
                );
                before
                    .entry(k)
                    .or_default()
                    .entry((r.slot, receipt))
                    .or_default()
                    .insert(source.token.start, source.token);
                if t.arm == a.arm {
                    after.insert(k);
                }
            }
        }
        for e in h.shared.ends.iter().filter(|e| e.issue < t.start) {
            let readers = before.remove(&e.issue);
            let (at, past) = match e.point {
                End::Use(u) => (u.after >= t.start, u.after >= t.start),
                End::Entry { turn: i, .. } => (i >= turn, i > turn),
            };
            ensure!(
                at == readers.is_some() && past == after.contains(&e.issue),
                "wrong demand at dispatch"
            );
            if at && !past {
                let End::Entry { departed, .. } = &e.point else {
                    bail!("missing entry end")
                };
                let due = readers.unwrap();
                ensure!(due.len() == departed.len(), "missing departing name");
                for (((slot, receipt), uses), r) in due.into_iter().zip(departed) {
                    ensure!(
                        (slot, receipt) == (r.slot, r.receipt) && uses.values().eq(&r.uses),
                        "wrong departing name or uses"
                    );
                }
            }
        }
        ensure!(before.is_empty(), "unaccounted incoming demand");
    }
    Ok(())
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
    for (v, (&h, c)) in m.visits.iter().zip(&m.contracts).enumerate() {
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
                        let event = &h.events[first.order];
                        let site = event.arm_value.context("missing initial supplier")?;
                        let region = t.fork.arms[t.arm].body.context("initial value on a skip")?;
                        ensure!(
                            matches!(event.action, Action::Write { target, .. }
                                if target.token == f.bindings[s].token)
                                && region.start <= site.start
                                && site.end <= region.end
                                && first.destruction.is_none()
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
        for (v, (&h, mut c)) in m
            .visits
            .iter()
            .zip(std::mem::take(&mut m.contracts))
            .enumerate()
        {
            let bit = 1 << v;
            check_departures(h, &m.visits)?;
            let geo = Geometry::new(width, h, &c)?;
            c.project(h)?;
            for k in c.printed.keys() {
                *family.glyphs.entry(*k).or_default() |= bit;
            }
            for (s, col) in c.columns.iter().enumerate() {
                if c.omitted.contains(&s) {
                    continue;
                }
                for (i, d) in col.changes.iter().enumerate() {
                    let word = d.words.last().context("missing change word")?.printed();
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
                for g in &col.intervals {
                    let Fact::Gap(k, _) = g.word.fact else {
                        bail!("missing interval")
                    };
                    let cut = &h.gaps[k];
                    let index = cut.active.binary_search(&s).ok().context("inactive gap")?;
                    let group = family.gaps.entry((s, g.first)).or_insert_with(|| Gap {
                        ways: 0,
                        first: g.first,
                        last: g.last,
                        state: g.state(),
                        loss: Losses::default(),
                        reasons: vec![],
                        alternative: None,
                    });
                    ensure!(
                        group.ways & bit == 0 && group.last == g.last && group.state == g.state(),
                        "inconsistent edits"
                    );
                    if reference(&f.bindings[s].ty) || !cut.slots[index].demands.is_empty() {
                        group.reasons.push((bit, g.word.clone()));
                    }
                    group.ways |= bit;
                    group.loss.observe(bit, h, s, cut.slots[index].state)?;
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
        Ok(family)
    }
}
