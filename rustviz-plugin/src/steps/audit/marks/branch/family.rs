//! Obligations before looking at the figure. Partition by what is owed
//! at a particular column and occurrence, then require every marked
//! group to account for exactly the contributing local event IDs.
use super::*;
use crate::steps::{
    history::{Action, Label, Mode, Selector, State},
    words::Exit,
};

pub(super) struct Visit<'a> {
    pub history: &'a History,
    pub c: Contract,
    pub geo: Geometry,
    pub stops: Vec<Vec<lane::Stop>>,
}

pub(super) struct Fork {
    pub syntax: history::Fork,
    pub ways: Ways,
    pub choices: Vec<Ways>,
    pub columns: BTreeSet<Slot>,
    /// If present this column begins separately on each arm.
    pub fresh: Option<Slot>,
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

    fn dates(&self, grid: &Grid) -> Vec<usize> {
        let lines: BTreeSet<_> = self.sites.values().map(|s| grid.visible(s.first)).collect();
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
        grid: &Grid,
        s: Slot,
        fact: Fact,
    ) -> Result<(usize, Vec<Sentence>)> {
        let b = &f.bindings[s];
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
            if fact == Fact::End(s) {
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
            let empty = exits.empty | exits.moved;
            let owed = if b.ty.needs_drop() {
                self.ways & !empty
            } else {
                0
            };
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
                Exit::Moved(exits.dates(grid)[0])
            } else {
                Exit::Departed {
                    lines: exits.dates(grid),
                    possible: exits.moved != self.ways,
                }
            };
            word.claim = Claim::Leaves(b.label.clone(), b.ty.clone(), why);
            vec![exits.link(word)]
        } else if let Some(mut old) = before {
            if self.destroyed == self.ways {
                vec![old, word]
            } else {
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
                vec![word, old]
            }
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
}

impl Gap {
    pub fn word(&self, grid: &Grid, f: &Function, slot: Slot) -> Sentence {
        let b = &f.bindings[slot];
        let name = b.label.clone();
        let loss = &self.loss;
        let claim = match (loss.moved, loss.empty) {
            (0, 0) => Claim::Full(name, b.ty.clone()),
            (0, k) if k == self.ways => Claim::Empty(name),
            (0, _) => Claim::MaybeEmpty(name),
            (m, e) => Claim::Unavailable {
                name,
                lines: loss.dates(grid),
                possible: (m | e) != self.ways,
                empty: e != 0,
                mutable: b.mutable,
            },
        };
        loss.link(Sentence::at(Fact::Gap(self.first, slot), claim, b.token))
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
}

impl<'a> Family<'a> {
    pub fn derive(file: &File, grid: &Grid, m: &Member<'a>, width: Px) -> Result<Self> {
        let mut family = Self::default();
        let f = m.f;
        let neutral = f.bindings.len();
        for (v, &h) in m.visits.iter().enumerate() {
            let bit = 1 << v;
            let mut c = Contract::derive(file, f, h, grid)?;
            let geo = Geometry::new(width, h, &c)?;
            c.project()?;
            for k in c.printed.keys() {
                *family.glyphs.entry(*k).or_default() |= bit;
            }
            for t in &h.turns {
                let fork = family
                    .forks
                    .entry(t.fork.test.start)
                    .or_insert_with(|| Fork {
                        syntax: t.fork.clone(),
                        ways: 0,
                        choices: vec![0; t.fork.arms.len()],
                        columns: BTreeSet::new(),
                        fresh: None,
                    });
                ensure!(
                    fork.syntax == t.fork && fork.ways & bit == 0,
                    "repeated or inconsistent fork"
                );
                let mut fresh = None;
                for (s, col) in c.columns.iter().enumerate() {
                    // A previously written name with a change in an
                    // arm either continues or receives its first value.
                    if f.bindings[s].token.start < t.fork.extent.start
                        && col
                            .changes
                            .iter()
                            .any(|d| d.after.is_some() && (t.start..t.end).contains(&d.order))
                    {
                        fork.columns.insert(s);
                        let first = &col.changes[0];
                        if first.order >= t.start {
                            let event = &h.events[first.order];
                            let site = event.arm_value.context("missing initial supplier")?;
                            let region =
                                t.fork.arms[t.arm].body.context("initial value on a skip")?;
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
            for (s, col) in c.columns.iter().enumerate() {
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
                        state: g.state,
                        loss: Losses::default(),
                    });
                    ensure!(
                        group.ways & bit == 0 && group.last == g.last && group.state == g.state,
                        "inconsistent edits"
                    );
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
        let empty: Vec<_> = family
            .forks
            .values()
            .filter(|b| b.columns.iter().all(|s| Some(*s) == b.fresh))
            .map(|b| b.syntax.extent)
            .collect();
        for (&key, fork) in &mut family.forks {
            let span = fork.syntax.extent;
            if empty
                .iter()
                .any(|e| span.start <= e.start && e.end <= span.end)
            {
                fork.columns.insert(neutral);
            }
            for (i, (&ways, a)) in fork.choices.iter().zip(&fork.syntax.arms).enumerate() {
                let (claim, site) = match (a.label, a.body) {
                    (Label::Case { pattern, .. }, Some(s)) => {
                        ensure!(
                            pattern.start >= fork.syntax.test.end && pattern.end <= s.start,
                            "bad pattern range"
                        );
                        (Claim::Arm(i + 1), pattern)
                    }
                    (Label::Let { pattern, selector }, Some(s)) => {
                        ensure!(
                            i == 0
                                && selector != Selector::Rest
                                && span.start < pattern.start
                                && pattern.end < fork.syntax.test.start
                                && fork.syntax.test.end <= s.start
                                && file.snippet(s).starts_with('{'),
                            "bad if let pattern"
                        );
                        (Claim::Then, pattern)
                    }
                    (Label::Then, Some(s)) => {
                        ensure!(file.snippet(s).starts_with('{'), "no then block");
                        (
                            Claim::Then,
                            Site {
                                first: s.first,
                                last: s.first,
                                start: s.start,
                                end: s.start + 1,
                            },
                        )
                    }
                    (Label::Else, Some(s)) => {
                        let first = fork.syntax.arms[0].body.context("no preceding arm")?;
                        (Claim::Else, grid.control(file, first.end, s.start, "else")?)
                    }
                    (Label::Skip, None) => {
                        (Claim::Skip, grid.control(file, span.start, key, "if")?)
                    }
                    _ => bail!("wrong arm anchor"),
                };
                let word = Sentence::at(Fact::Way(key, i), claim, site);
                ensure!(
                    ways != 0 && family.arms.insert(ways, (key, word)).is_none(),
                    "unidentifiable arm"
                );
            }
        }
        Ok(family)
    }
}
