//! Obligations before looking at the figure. Partition by what is owed
//! at a particular column and occurrence, then require every marked
//! group to account for exactly the contributing local event IDs.
mod fresh;
mod gaps;
pub(in crate::steps::audit::marks) use gaps::Gap;
mod payments;
mod remaining;
mod storage;
use super::*;
use crate::steps::{
    answer::Permissions,
    history::{Action, Mode, State},
    words::{Exit, Join, Line, Movement},
};

pub(super) struct Visit<'a> {
    pub history: Facts<'a>,
    pub c: Contract,
    // Expected public text and links for each local release.
    returns: BTreeMap<Id, (Sentence, Sentence)>,
    pub geo: Geometry,
    pub losses: BTreeMap<Slot, BTreeMap<Px, Px>>,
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

impl Fork {
    pub(super) fn starts(&self, family: &Family<'_>, s: Slot) -> bool {
        self.fresh == Some(family.visits[0].c.places.place(s).slot)
    }
}

#[derive(Default)]
pub(super) struct Losses {
    moved: Ways,
    empty: Ways,
    sites: BTreeMap<(usize, usize), crate::steps::written::Place>,
}

impl Losses {
    pub(super) fn observe(
        &mut self,
        bit: Ways,
        h: &Facts<'_>,
        slot: Slot,
        state: State,
    ) -> Result<()> {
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
                    source.slot == slot && h.events[k].row == source.date().first,
                    "wrong loss source"
                );
                self.moved |= bit;
                self.sites.insert(source.occurrence().bounds(), source);
            }
            State::Full(_) | State::Partial(_) => {}
        }
        Ok(())
    }

    pub(super) fn moves(
        &self,
        arrivals: Ways,
        n: usize,
        forks: &BTreeMap<usize, Fork>,
        occurrences: &Occurrences,
    ) -> Result<Option<Movement>> {
        if self.moved == 0 {
            return Ok(None);
        }
        let mut actual = 0;
        let mut lines = BTreeSet::new();
        for site in self.sites.values() {
            actual |= occurrences.moved(site.occurrence(), n, forks)?;
            lines.insert(site.date().first);
        }
        let on = actual & arrivals;
        ensure!(
            self.moved & !on == 0 && self.empty & on == 0,
            "loss without the cited move"
        );
        Ok(Some(Movement {
            lines: lines.into_iter().collect(),
            occurred: crate::steps::words::Coverage { arrivals, on },
            vacant: self.moved,
        }))
    }

    fn link(&self, word: Sentence) -> Sentence {
        self.sites.values().fold(word, |w, &s| {
            w.to(Some(s.token))
                .to(s.receiver.filter(|_| s.arrival.is_some()))
        })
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
        family: &Family<'_>,
        f: &Function,
        s: Slot,
        fact: Fact,
    ) -> Result<(usize, Vec<Sentence>)> {
        let visits = &family.visits;
        let mut before = None;
        let mut intact = self.destroyed == self.ways;
        let mut last_field: Option<Option<Sentence>> = None;
        let mut balance = vec![];
        let mut storage = Vec::<(usize, Sentence)>::new();
        let mut main: Option<(usize, Sentence)> = None;
        let mut exits = Losses::default();
        for &(v, i) in &self.changes {
            let visit = &visits[v];
            let change = &visit.c.columns[s].changes[i];
            let mut iter = change.words.iter().rev().peekable();
            let left = iter
                .next_if(|w| matches!(w.fact, Fact::Remaining(_)))
                .map(|w| w.printed(&visit.history));
            balance.push(left);
            if fact == Fact::End(s) {
                let remains = iter
                    .next_if(|w| matches!(w.fact, Fact::Storage(..)))
                    .map(|w| w.printed(&visit.history));
                if let Some(w) = remains {
                    storage.push((v, w));
                }
            }
            let word = visit.caption(s, iter.next().context("empty change")?)?;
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
                        && change.destruction == Some(change.order)
                        && matches!(
                            visit.history.events[change.order].action,
                            Action::Drop {
                                cause: history::Cause::Discard,
                                ..
                            }
                        ),
                    "wrong end of discarded result"
                );
            } else if visit.c.columns[s].result() {
                let installed = matches!(
                    word.claim,
                    Claim::Install { .. }
                        | Claim::IndirectWrite(_, _, crate::steps::words::WriteFrom::Choice(_))
                );
                ensure!(
                    change.destruction.is_none()
                        && word.claim == common.claim
                        && change.after == (!installed).then_some(Access::Waiting)
                        && match visit.history.events[change.order].action {
                            Action::Write { .. }
                            | Action::WriteField { .. }
                            | Action::Store { .. } => installed,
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
                if change.destruction.is_some()
                    && !change.through(&visit.history, &visit.c.places, s)
                {
                    let old = iter
                        .next()
                        .context("replacement text")?
                        .printed(&visit.history);
                    ensure!(matches!(old.fact, Fact::Prior(_)), "wrong replaced value");
                    intact &= matches!(
                        visit.history.events[change.order].action,
                        Action::WriteField { .. }
                    ) && matches!(old.claim, Claim::Replaced(..));
                    if let Some(prior) = &before {
                        let earlier: &Sentence = prior;
                        ensure!(
                            earlier.fact == old.fact && earlier.sites == old.sites,
                            "different prior locations"
                        );
                        if intact {
                            ensure!(prior.claim == old.claim, "different intact destinations");
                        }
                    }
                    before = Some(old);
                }
            }
            ensure!(iter.next().is_none(), "extra obligations at branch dot");
        }
        let (row, mut word) = main.context("no change")?;
        let mut words = if fact == Fact::End(s) {
            let b = f.bindings.get(s).context("ending an unnamed result")?;
            let why = if let Some(bill) = self.variants(visits, s, true)? {
                Exit::Cases(bill)
            } else if self.partial(visits, s) {
                self.departure(f, visits, s)?
            } else {
                let empty = exits.empty | exits.moved;
                let owed = if drops(&b.ty) { self.ways & !empty } else { 0 };
                ensure!(owed == self.destroyed, "wrong destruction at scope end");
                let moves =
                    exits.moves(self.ways, visits.len(), &family.forks, &family.occurrences)?;
                if owed != 0 {
                    if owed == self.ways {
                        Exit::Dropped
                    } else {
                        Exit::MaybeDropped {
                            still: exits.empty == 0,
                            moves,
                        }
                    }
                } else if let Some(m) = moves {
                    if exits.moved == self.ways && exits.sites.len() == 1 {
                        Exit::Moved(m.lines[0])
                    } else {
                        Exit::Departed(m)
                    }
                } else {
                    Exit::Plain
                }
            };
            let Claim::Leaves(_, _, departure) = &mut word.claim else {
                bail!("missing scope end")
            };
            *departure = why;
            let mut wording = vec![exits.link(word)];
            wording.extend(storage::survivors(f, s, self.ways, &storage, visits)?);
            wording
        } else if let Some(mut old) = before {
            if let Some(bills) = self.variants(visits, s, false)? {
                old.claim = Claim::OldCases(bills);
            } else if self.field_charges(f, visits, s)? {
                ensure!(
                    matches!(old.claim, Claim::Replaced(..) | Claim::ReplacedParts(_)),
                    "invalid old field"
                );
                let list = self.costs(f, visits, s)?;
                if !intact {
                    old.claim = Claim::OldParts(list);
                }
            } else {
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
            }
            vec![old, word]
        } else if let Some(Some(field)) = last_field {
            vec![field, word]
        } else {
            vec![word]
        };
        words.extend(self.balance(f, visits, s, balance)?);
        Ok((row, words))
    }
}

#[derive(Default)]
pub(super) struct Family<'a> {
    pub visits: Vec<Visit<'a>>,
    pub occurrences: Occurrences,
    pub forks: BTreeMap<usize, Fork>,
    pub arms: BTreeMap<Ways, (usize, Sentence)>,
    pub dots: BTreeMap<(Slot, Fact, Ways), Dot>,
    pub(super) payments: payments::Payments,
    pub gaps: BTreeMap<(Slot, history::Position), Gap>,
    pub glyphs: BTreeMap<Fact, Ways>,
    pub paired: Option<fresh::Return>,
}

// A fresh column can first receive individual fields. They must
// precede the whole receipt in this arm, with no intervening effect.
fn first_receipt(col: &Column, inside: impl Fn(Id) -> bool) -> Result<&Change> {
    let mut prefix = false;
    for d in &col.changes {
        ensure!(
            inside(d.order) && d.destruction.is_none(),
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
                    .and_then(|p| p.slot)
                    .or_else(|| {
                        f.bindings.iter().enumerate().position(|(s, b)| {
                            !c.omitted.contains(&s)
                                && b.subject == Some(t.fork.test)
                                && t.fork.arms[0]
                                    .body
                                    .is_some_and(|yes| yes.end == b.scope.end)
                        })
                    }),
            });
            ensure!(
                fork.syntax == t.fork && fork.ways & bit == 0,
                "repeated or inconsistent fork"
            );
            let mut fresh = None;
            let inside = |i: &usize| (t.start..t.end).contains(i);
            let region = t.fork.extent;
            let during = |span: Site| region.start <= span.start && span.end <= region.end;
            let paid = |i: Id| {
                if c.deliveries.contains_key(&i) {
                    let leaf = h.events[i].arm_value.unwrap();
                    return t.fork.arms[t.arm]
                        .body
                        .is_some_and(|a| a.start <= leaf.start && leaf.end <= a.end);
                }
                inside(&i)
            };
            let released = |k: Id| match h.shared.ends[k].point {
                history::End::Entry { turn, .. } => during(h.turns[turn].fork.extent),
                history::End::Use(u) => inside(&u.after),
            };
            // A change to a product also cuts the strokes of its
            // surviving prefixes and descendants. A plain read
            // cuts only the column on which it has a dot.
            let mut affected = BTreeSet::new();
            let mut affect = |p: history::Subject| {
                if let Some(cols) = c.places.families.get(&p.slot) {
                    for &s in cols {
                        if p.overlaps(c.places.place(s), &f.bindings[p.slot].members) {
                            affected.insert(s);
                        }
                    }
                }
            };
            if !c.places.families.is_empty() {
                for (id, e) in h.events.iter().enumerate().filter(|(k, _)| paid(*k)) {
                    match &e.action {
                        Action::Enter { slot } | Action::Empty { slot } => {
                            affect(history::Subject::root(*slot))
                        }
                        Action::Write { target, .. } | Action::WriteField { target, .. } => {
                            affect(target.subject(e.action.destination_field()))
                        }
                        Action::Read {
                            source,
                            field,
                            mode: Mode::Move,
                            ..
                        } => affect(source.subject(field.as_ref())),
                        Action::Borrow { .. } => affect(h.shared.loans[&id].place()),
                        _ => {}
                    }
                }
                for (id, end) in h.shared.ends.iter().enumerate() {
                    if released(id)
                        && !matches!(
                            end.last().map(|u| u.by),
                            Some(history::Holder::Storage { .. })
                        )
                    {
                        affect(h.shared.loans[&end.issue].place());
                    }
                }
            }
            for (s, col) in c.columns.iter().enumerate() {
                // A previously written name with a change in an
                // arm either continues or receives its first value.
                let subject = c.places.place(s);
                let root = subject.slot;
                if c.omitted.contains(&s) {
                    continue;
                }
                let expires = h.shared.references.values().any(|r| {
                    r.slot == root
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
                let touched = affected.contains(&s)
                    || col.changes.iter().any(|d| {
                        d.after.is_some()
                            && match d.words[0].fact {
                                Fact::Release(k) => released(k),
                                _ => paid(d.order),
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
                } else if fork.spent == Some(s) {
                    ensure!(
                        col.changes.last().is_some_and(|c| c.after.is_none()
                            && t.start <= c.order
                            && c.order <= t.end),
                        "subject ends outside its leg"
                    );
                    fork.columns.insert(s);
                } else if (f.bindings[root].token.start < t.fork.extent.start
                    || f.bindings[root].subject == Some(t.fork.test))
                    && (touched || expires)
                {
                    fork.columns.insert(s);
                    if s == root
                        && col.changes.first().context("empty touched owner")?.order >= t.start
                    {
                        let receipt = first_receipt(col, paid)?;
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
            occurrences: std::mem::take(&mut m.occurrences),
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
            let stops = (0..=neutral).map(|_| vec![]).collect();
            family.visits.push(Visit {
                history: h,
                returns: BTreeMap::new(),
                losses: BTreeMap::new(),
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
                use history::{Label, Probe, Selector};
                let (ordinary, site) = arm_label(file, grid, &fork.syntax, i)?;
                let claim = match fork.syntax.arms[i].label {
                    Label::Let {
                        selector:
                            Selector::Range {
                                low: Some(_),
                                high: Some(_),
                                ..
                            },
                        ..
                    } => Claim::BothBounds(None),
                    Label::Case {
                        selector:
                            Selector::Range {
                                low: Some(_),
                                high: Some(_),
                                ..
                            },
                        ..
                    } => Claim::BothBounds(Some(i + 1)),
                    Label::Case {
                        selector: Selector::Bits(_),
                        ..
                    } => {
                        // Read the membership of this key from all
                        // visits through its table, failures too.
                        let mut table = None;
                        for t in family
                            .visits
                            .iter()
                            .flat_map(|v| &v.history.turns)
                            .filter(|t| t.fork.test.start == key)
                        {
                            let Some(trial) = &t.trial else { continue };
                            for test in &trial.tests {
                                if let Probe::Keys(group) = test {
                                    if group.contains(&i) {
                                        ensure!(
                                            table.replace(group).is_none_or(|g| g == group),
                                            "inconsistent key group"
                                        );
                                    }
                                }
                            }
                        }
                        match table {
                            Some(group) if group.len() > 1 => {
                                Claim::JointTest(i + 1, group.iter().map(|x| x + 1).collect())
                            }
                            _ => ordinary,
                        }
                    }
                    _ => ordinary,
                };
                let word = Sentence::at(Fact::Way(key, i), claim, site);
                ensure!(
                    ways != 0 && family.arms.insert(ways, (key, word)).is_none(),
                    "unidentifiable arm"
                );
            }
        }
        family.paired = fresh::derive(f, &mut family)?;
        family.collect_ends(f)?;
        family.calls(f)?;
        family.results(f)?;
        for (v, visit) in family.visits.iter().enumerate() {
            let bit = 1 << v;
            let c = &visit.c;
            for (s, col) in c.columns.iter().enumerate() {
                if c.omitted.contains(&s) {
                    continue;
                }
                for (i, d) in col.changes.iter().enumerate() {
                    let word = visit.caption(
                        s,
                        d.words
                            .iter()
                            .rev()
                            .find(|w| !matches!(w.fact, Fact::Storage(..) | Fact::Remaining(_)))
                            .context("missing change word")?,
                    )?;
                    let group = if word.fact.branch_end() {
                        family.payments.get(word.fact, bit)?.at(s)
                    } else if word.fact == Fact::End(s) {
                        family
                            .forks
                            .values()
                            .find(|fork| fork.spent == Some(s))
                            .map(|fork| {
                                fork.choices
                                    .iter()
                                    .copied()
                                    .find(|&ways| ways & bit != 0)
                                    .context("end outside alternatives")
                            })
                            .transpose()?
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    let dot = family.dots.entry((s, word.fact, group)).or_default();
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
        }
        let visits = family
            .visits
            .iter()
            .map(|v| (&v.history, &v.c))
            .collect::<Vec<_>>();
        family.gaps = Gap::collect(file, f, &visits, &family.forks, &family.occurrences)?;
        Ok(family)
    }
}
