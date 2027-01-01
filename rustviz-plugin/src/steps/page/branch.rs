//! Factor a family of linear descriptions. Inside an arm a cursor
//! advances only in the histories visiting that arm. At its join those
//! cursors wait for the others. In particular the first mark after a
//! fork is shared even when different numbers of instructions preceded
//! it. A source span is never a substitute for an operand identity.
use super::{model::*, *};
use crate::steps::{
    paths::Paths,
    words::{Claim, Exit, Join, Line, Referent},
};
use history::{Action, Fork, Label, State};
use std::collections::{BTreeSet, VecDeque};

pub(super) type Ways = u64;

pub(super) struct Arm {
    pub word: Word,
    pub body: Option<Site>,
}

pub(super) struct Branches {
    pub root: Trail,
    // A change can wait on one visit and already be settled on
    // another. Each pair of dates keeps its own set of visits.
    pub changing: Vec<BTreeMap<(usize, usize), Ways>>,
    // First rows of names or literals in a particular alternative.
    pub code: BTreeSet<(usize, Ways)>,
    pub gaps: BTreeMap<usize, Ways>,
    pub drops: BTreeMap<(Slot, Fact), Ways>,
    pub legs: BTreeMap<Ways, Arm>,
    pub lost: BTreeMap<Fact, BTreeSet<Slot>>,
}

#[derive(Default)]
pub(super) struct Trail {
    pub ways: Ways,
    pub stages: Vec<Stage>,
    // Widths in lanes. Parallel widths add, successive ones take max.
    pub widths: BTreeMap<Slot, usize>,
}

pub(super) enum Stage {
    Point(Moment),
    Return {
        stem: Word,
        tips: Box<[(Ways, Moment); 2]>,
    },
    Split {
        fork: Fork,
        slots: Vec<Slot>,
        arms: Vec<Trail>,
    },
}

impl Trail {
    /// A column with a join already presents all the alternatives.
    /// A test with no such column needs a bare fork. Keep it connected
    /// through any intermediate choice on the way to another bare fork.
    fn control(&mut self, plan: &Plan, slot: Slot, incoming: bool) -> usize {
        let mut width = 0;
        for stage in &mut self.stages {
            let Stage::Split { fork, slots, arms } = stage else {
                continue;
            };
            // A tested temporary can end on *both* outgoing legs.
            let spent = plan.tested.get(&fork.extent.start).and_then(|t| t.slot);
            let bare = slots.iter().all(|&s| Some(s) == spent);
            let mut parallel = 0;
            let mut widest = 0;
            for arm in arms {
                let n = arm.control(plan, slot, incoming || bare);
                parallel += n.max(1);
                widest = widest.max(n);
            }
            if bare || (incoming && widest != 0) {
                slots.push(slot);
                width = width.max(parallel);
            } else {
                width = width.max(widest);
            }
        }
        if width != 0 {
            self.widths.insert(slot, width);
        }
        width
    }
}

enum Next {
    Mark(Moment),
    Open(Fork, usize),
    Join,
}

struct Visit<'a> {
    bit: Ways,
    h: &'a History,
    steps: VecDeque<Next>,
}

// End of a block precedes the next instruction. Several empty
// scopes and choices can all share the same instruction cut.
fn steps(
    h: &History,
    moments: Vec<Moment>,
    columns: &[Column],
    lost: &mut BTreeMap<Fact, BTreeSet<Slot>>,
) -> VecDeque<Next> {
    let mut cuts = BTreeMap::<Fact, Vec<Slot>>::new();
    for (s, c) in columns.iter().enumerate() {
        for &at in &c.invalid {
            cuts.entry(at).or_default().push(s);
        }
    }
    let mut sequence = vec![];
    for turn in &h.turns {
        sequence.push((
            (turn.start, turn.fork.test.end, 1),
            Next::Open(turn.fork.clone(), turn.arm),
        ));
    }
    for turn in h.turns.iter().rev() {
        sequence.push(((turn.end, turn.fork.extent.end, 2), Next::Join));
    }
    let mut closes = h.departures();
    for mut m in moments {
        let fact = if let Some(a) = &m.arrow {
            a.word.fact
        } else if let Some(d) = m.dots.first() {
            d.payment()
        } else {
            m.signs[0].words[0].fact
        };
        let index = match fact {
            Fact::End(_) => {
                let c = closes.next().unwrap();
                (c.cut, c.block.end, 0)
            }
            Fact::TestEnd(..) => (m.dots[0].drop.expect("end of a temporary"), usize::MAX, 0),
            Fact::Element(id, n) => {
                let Action::Build { fields, .. } = &h.events[id].action else {
                    unreachable!()
                };
                let part = &fields[n];
                let history::Element::Constant { cut, .. } = part.element else {
                    unreachable!()
                };
                (cut, part.field.expression.end, 1)
            }
            Fact::Event(k) | Fact::Direct(k, _) => (k, usize::MAX, 0),
            Fact::Release(r) => {
                let (k, byte) = h.shared.ends[r].at(&h.turns);
                (k, byte, 2)
            }
            _ => unreachable!("no other producers in a branch"),
        };
        let mut word = |w: &mut Word| {
            let at = w.pieces[0].start;
            w.fact = match w.fact {
                Fact::Event(_) if matches!(w.claim, Claim::Replaced(..)) => Fact::Prior(at),
                Fact::Event(k) => {
                    use history::Input;
                    let op = &h.events[k].action;
                    let source = match op {
                        Action::Write { input, .. }
                        | Action::Return { input }
                        | Action::Save { input, .. } => match input {
                            Input::Computed(j) => &h.events[*j].action,
                            _ => op,
                        },
                        _ => op,
                    };
                    match source {
                        Action::Lend { value, .. } | Action::EndTemporary { value, .. } => {
                            let token = match &h.events[*value].action {
                                Action::Build { shape, .. } => shape.head,
                                Action::Call { path, .. } => *path,
                                _ => unreachable!("temporary producer"),
                            };
                            Fact::Temporary(token.start, matches!(op, Action::EndTemporary { .. }))
                        }
                        Action::Store { target, .. } => Fact::StoreAt(target.token.start),
                        Action::Write { target, .. }
                            if matches!(w.claim, Claim::SavedCopy { .. }) =>
                        {
                            Fact::StoreAt(target.token.start)
                        }
                        // The same initial byte can also select the
                        // receiver, e.g. in r.len() + 1.
                        Action::Compute { site, .. } if *site == w.pieces[0] => {
                            Fact::Calculated(at, site.end)
                        }
                        _ => Fact::At(at),
                    }
                }
                Fact::Direct(..) => Fact::DirectAt(at),
                Fact::Release(r) => {
                    let Action::Borrow { source, .. } = h.events[h.shared.ends[r].issue].action
                    else {
                        unreachable!("end without a borrow")
                    };
                    Fact::ReleaseAt(source.token.start, at)
                }
                Fact::Storage(i, n) => {
                    Fact::StorageAt(h.shared.loans[&h.shared.ends[i].issue].owner, n)
                }
                Fact::Function(_) => Fact::Function(at),
                Fact::ResultType(_) => Fact::ResultType(at),
                Fact::Element(id, n) => {
                    let Action::Build { shape, .. } = &h.events[id].action else {
                        unreachable!()
                    };
                    Fact::Element(shape.head.start, n)
                }
                other => other,
            };
        };
        if let Some(a) = &mut m.arrow {
            word(&mut a.word);
            a.from = port(h, a.from);
            a.to = port(h, a.to);
        }
        for d in &mut m.dots {
            // Keep the actual loss point on this visit. After the
            // fold only the main caption is present on every way.
            let mut expired = BTreeSet::new();
            for at in d.dates() {
                if let Some(stale) = cuts.remove(&at) {
                    expired.extend(stale);
                }
            }
            d.words.iter_mut().for_each(&mut word);
            if !expired.is_empty() {
                lost.entry(d.payment()).or_default().extend(expired);
            }
        }
        for s in &mut m.signs {
            s.words.iter_mut().for_each(&mut word);
            s.port = port(h, s.port);
        }
        sequence.push((index, Next::Mark(m)));
    }
    debug_assert!(closes.next().is_none() && cuts.is_empty());
    sequence.sort_by_key(|(at, _)| *at);
    sequence.into_iter().map(|(_, e)| e).collect()
}

fn port(h: &History, port: Port) -> Port {
    if let Port::Function(i) = port {
        let Action::Call { path, .. } = h.events[i].action else {
            unreachable!()
        };
        Port::Function(path.start)
    } else if let Port::Build(i, n) = port {
        let Action::Build { shape, .. } = &h.events[i].action else {
            unreachable!()
        };
        Port::Build(shape.head.start, n)
    } else {
        port
    }
}

// Explanations are about the last unsupplied loss on each visit.
// An earlier move followed by a refill has no place in this set.
#[derive(Default)]
struct States {
    full: bool,
    empty: bool,
    selected: Option<Slot>,
    losses: BTreeMap<usize, Site>,
    // One incoming address, or the one address a name is
    // keeping alive on this owner. Keep written order.
    addresses: BTreeMap<usize, Site>,
}

impl States {
    fn add(&mut self, h: &History, state: State) {
        match state {
            State::Full(_) => self.full = true,
            State::Empty => self.empty = true,
            State::Moved(k) => {
                let Action::Read { source, .. } = h.events[k].action else {
                    unreachable!()
                };
                self.losses.insert(source.token.start, source.token);
            }
        }
    }

    fn at_gap(&mut self, h: &History, a: &history::Answer) {
        self.add(h, a.state);
        self.selected = a.hidden_by;
        let State::Full(receipt) = a.state else {
            return;
        };
        let id = if let Some(r) = h.shared.references.get(&receipt) {
            let history::Origin::Issue(k) = r.origin else {
                return;
            };
            k
        } else if let [history::Demand {
            issue,
            by: history::Holder::Named { .. },
        }] = a.demands.as_slice()
        {
            *issue
        } else {
            return;
        };
        let Action::Borrow { source, .. } = h.events[id].action else {
            unreachable!()
        };
        self.addresses.insert(source.token.start, source.token);
    }

    fn addresses(&self, word: &mut Word) {
        for &site in self.addresses.values() {
            if !word.pieces.contains(&site) {
                word.pieces.push(site)
            }
        }
    }

    fn dates(&self) -> Vec<usize> {
        let mut dates: Vec<_> = self.losses.values().map(|s| s.first).collect();
        dates.dedup();
        dates
    }

    fn link(&self, mut word: Word) -> Word {
        word.pieces.extend(self.losses.values().copied());
        word
    }

    fn answer(&self, s: Slot, f: &Function, intervals: &mut [Interval]) {
        // Crossing a choice can change the end of an open loan,
        // or leave an old reference unusable on just some arrivals.
        // In the latter case it is still initialized on every one.
        let (interval, rest) = intervals.split_first_mut().unwrap();
        let fact = Fact::Gap(interval.first, s);
        interval.word.fact = fact;
        // The answers carry the intersection at this particular break.
        // The reasons, including which value is absent, are per visit.
        let Claim::AtBreak(_, rights) = interval.word.claim else {
            unreachable!("statement interval")
        };
        let at = |line| Claim::AtBreak(line, rights);
        // Lookup is lexical. On a hidden column it is the occupant,
        // or what has happened to its referent, that can vary.
        let b = &f.bindings[s];
        let selected = self.selected.map(|by| &f.bindings[by]);
        let joined = |form| {
            at(Line::Joined(
                form,
                selected.map(|v| (b.spelling.clone(), v.label.clone())),
            ))
        };
        for i in &*rest {
            interval.brush = interval.brush.meet(i.brush);
        }
        if let [other] = &*rest {
            let a = &interval.word;
            let b = &other.word;
            // Only one returning borrow. Its two issuing sites
            // can even name the same owner.
            if let (
                2,
                Claim::AtBreak(Line::Reference(name, Referent::Local(left)), _),
                Claim::AtBreak(Line::Reference(_, Referent::Local(right)), _),
            ) = (self.addresses.len(), &a.claim, &b.claim)
            {
                let mut word = a.clone();
                for &site in &b.pieces {
                    word = word.also(site)
                }
                if left != right {
                    word.claim = joined(Join::EitherOwner {
                        name: name.clone(),
                        first: left.clone(),
                        second: right.clone(),
                    });
                }
                self.addresses(&mut word);
                interval.word = word;
                return;
            }
            let borrowed =
                |word: &Word| matches!(word.claim, Claim::AtBreak(Line::Borrowed { .. }, _));
            let plain = |word: &Word| {
                matches!(
                    word.claim,
                    Claim::AtBreak(Line::Full(..) | Line::Lost { .. } | Line::Shadow { .. }, _)
                )
            };
            if borrowed(a) && plain(b) || plain(a) && borrowed(b) {
                let w = if borrowed(a) { a } else { b };
                let Claim::AtBreak(
                    Line::Borrowed {
                        owner,
                        holders,
                        until,
                        ..
                    },
                    _,
                ) = &w.claim
                else {
                    unreachable!()
                };
                let mut word = Word {
                    fact,
                    pieces: w.pieces.clone(),
                    claim: joined(Join::MaybeBorrowed {
                        owner: owner.clone(),
                        holder: holders[0].clone(),
                        until: until[0],
                        moved: self.dates().first().copied(),
                    }),
                };
                self.addresses(&mut word);
                interval.word = self.link(word);
                return;
            }
        }
        if let Claim::AtBreak(
            Line::Borrowed {
                until, restriction, ..
            },
            _,
        ) = &mut interval.word.claim
        {
            for i in rest {
                let Claim::AtBreak(
                    Line::Borrowed {
                        until: ends,
                        restriction: others,
                        ..
                    },
                    _,
                ) = &i.word.claim
                else {
                    unreachable!("one supplier")
                };
                restriction.lifetime |= others.lifetime;
                until.extend(ends);
                for &piece in &i.word.pieces {
                    if !interval.word.pieces.contains(&piece) {
                        interval.word.pieces.push(piece);
                    }
                }
            }
            until.sort_unstable();
            until.dedup();
            if self.addresses.len() == 2 {
                self.addresses(&mut interval.word);
            }
            return;
        }
        if b.ty.has_lifetimes() {
            use crate::steps::words::Obstruction;
            let mut groups = Vec::<(Obstruction, usize, Vec<Site>)>::new();
            let mut pieces = vec![];
            let mut result = None;
            let count = 1 + rest.len();
            for i in std::iter::once(&*interval).chain(rest.iter()) {
                let Claim::AtBreak(
                    Line::Invalid {
                        cause,
                        via,
                        line,
                        owner,
                        through,
                        ..
                    },
                    _,
                ) = &i.word.claim
                else {
                    continue;
                };
                if let Some(supplier) = via {
                    result.get_or_insert_with(|| supplier.clone());
                }
                for &site in &i.word.pieces {
                    if !pieces.contains(&site) {
                        pieces.push(site);
                    }
                }
                let index = groups
                    .iter()
                    .position(|(g, ..)| g.owner == *owner && g.through == *through)
                    .unwrap_or_else(|| {
                        groups.push((
                            Obstruction {
                                owner: owner.clone(),
                                through: *through,
                                causes: vec![],
                                possible: false,
                            },
                            0,
                            Vec::new(),
                        ));
                        groups.len() - 1
                    });
                let (o, n, evidence) = &mut groups[index];
                // Each reason starts with its own declaration and
                // borrow, even if only another arm needs a call.
                for &s in &i.word.pieces[i.word.pieces.len() - 3..] {
                    if !evidence.contains(&s) {
                        evidence.push(s);
                    }
                }
                *n += 1;
                let cause = cause.phrase_key();
                if let Some((_, dates)) = o.causes.iter_mut().find(|(k, _)| k == cause) {
                    dates.push(*line);
                } else {
                    o.causes.push((cause.clone(), vec![*line]));
                }
            }
            if !groups.is_empty() {
                pieces.retain(|s| !groups.iter().any(|(_, _, group)| group.contains(s)));
                for (_, _, evidence) in &groups {
                    pieces.extend_from_slice(evidence);
                }
                let obstacles = groups
                    .into_iter()
                    .map(|(mut o, n, _)| {
                        o.possible = n < count;
                        for (_, lines) in &mut o.causes {
                            lines.sort_unstable();
                            lines.dedup();
                        }
                        o.causes.sort_by_key(|(_, dates)| dates[0]);
                        o
                    })
                    .collect();
                let claim = joined(Join::InvalidOnWays {
                    name: b.label.clone(),
                    via: result,
                    obstacles,
                    moves: self.dates(),
                    empty: self.empty,
                });
                interval.word = self.link(Word {
                    fact,
                    claim,
                    pieces,
                });
                return;
            }
            if self.losses.is_empty() && !self.empty {
                return;
            }
        }
        let name = b.label.clone();
        let claim = if !self.losses.is_empty() {
            joined(Join::Unavailable {
                name,
                lines: self.dates(),
                possible: self.full,
                empty: self.empty,
            })
        } else if self.full && self.empty {
            joined(Join::MaybeEmpty(name))
        } else if selected.is_some() {
            // Every visit has the same hidden full (or empty) slot.
            return;
        } else if self.empty {
            at(Line::Empty(name))
        } else {
            at(Line::Full(name, b.ty.clone()))
        };
        let mut word = Word::new(fact, claim, b.token);
        if let Some(v) = selected {
            word = word.also(v.token);
        }
        interval.word = self.link(word);
    }
}

/// A result can wait in a column that stays empty throughout
/// evaluation. Otherwise reserve a separate column, even on the
/// visits where the old occupant goes before the new value arrives.
#[derive(Clone, Copy)]
pub(super) struct ResultSlot {
    pub slot: Slot,
    pub token: Site,
    pub keyword: &'static str,
}

#[derive(Clone, Copy)]
pub(super) struct TestSlot {
    pub slot: Option<Slot>,
    pub keyword: &'static str,
    pub anchor: Site,
}

pub(super) struct ResultColumn {
    pub choice: Site,
    pub label: String,
    pub heading: Word,
}

/// Information that needs all visits before drawing any one of them.
#[derive(Default)]
pub(super) struct Plan {
    pub last_read: BTreeMap<Slot, usize>,
    // A read in arithmetic gets a dot when it is the first
    // conflict on any visit. Use its token, never a row or
    // a visit's local event number.
    pub marked_reads: BTreeSet<(Slot, usize)>,
    pub columns: Vec<ResultColumn>,
    // Closing byte -> column for a borrowed temporary on any visit.
    pub lent: BTreeMap<usize, (Slot, crate::steps::Kind)>,
    pub places: BTreeMap<usize, ResultSlot>,
    pub tested: BTreeMap<usize, TestSlot>,
}

impl Plan {
    pub(super) fn new(file: &File, f: &Function, paths: &Paths<History>) -> Self {
        let mut result = Self::default();
        let mut sites = BTreeMap::new();
        let mut tests = BTreeMap::new();
        // Being occupied on entry and receiving a first value inside
        // the expression are distinct witnesses for a separate column.
        let mut occupied = BTreeSet::new();
        let mut supplied = BTreeMap::<usize, BTreeMap<usize, Site>>::new();
        for path in paths.iter() {
            let h = &path.value;
            for e in &h.events {
                if let Action::Lend { site, value, .. } = e.action {
                    let kind = h.supplied(f, value).expect("borrowed temporary");
                    result
                        .lent
                        .entry(site.end)
                        .or_insert_with(|| (0, kind.clone()));
                }
            }
            let losses = h
                .shared
                .references
                .values()
                .filter_map(|r| r.lost)
                .chain(h.shared.blocked.values().map(|b| b.cause));
            for cause in losses {
                if let history::Loss::Read(id) = cause {
                    if let Action::Read { source, .. } = h.events[id].action {
                        result
                            .marked_reads
                            .insert((source.slot, source.token.start));
                    }
                }
            }
            if h.turns.is_empty() {
                continue;
            }
            for t in &h.turns {
                let history::Input::From(value) = t.input else {
                    continue;
                };
                if let Action::Call {
                    path,
                    result: ref kind,
                    ..
                } = h.events[value].action
                {
                    if kind.marked_result() {
                        tests.entry(t.fork.extent.start).or_insert((
                            &t.fork,
                            path,
                            kind.needs_drop(),
                        ));
                    }
                }
            }
            for e in &h.events {
                if let Action::Read { source, .. }
                | Action::Borrow { source, .. }
                | Action::Mention { source, .. }
                | Action::Load { source, .. }
                | Action::Store { target: source, .. }
                | Action::DropThrough { target: source, .. } = e.action
                {
                    let last = result.last_read.entry(source.slot).or_default();
                    *last = (*last).max(source.token.first);
                }
                let Action::Write {
                    target,
                    input: history::Input::From(k),
                } = e.action
                else {
                    continue;
                };
                let Action::Save { choice, .. } = h.events[k].action else {
                    continue;
                };
                let slot = target.slot;
                // Walk back through changes inside the choice before
                // asking the last change on its approach. If it was
                // empty then, only a write can make the name necessary.
                let before = h.events[..k]
                    .iter()
                    .rev()
                    .find_map(|e| match e.action {
                        Action::Write { target, .. } if target.slot == slot => {
                            if target.token.start < choice.start {
                                Some(true)
                            } else {
                                supplied
                                    .entry(choice.start)
                                    .or_default()
                                    .insert(target.token.start, target.token);
                                None
                            }
                        }
                        Action::Read {
                            source,
                            mode: history::Mode::Move,
                            ..
                        } if source.slot == slot && source.token.start < choice.start => {
                            Some(false)
                        }
                        Action::Enter { slot: s } if s == slot => Some(true),
                        Action::Empty { slot: s } if s == slot => Some(false),
                        _ => None,
                    })
                    .expect("declared before assignment");
                if before {
                    occupied.insert(choice.start);
                }
                sites.entry(choice.start).or_insert_with(|| {
                    let t = h.turns.iter().find(|t| t.fork.extent == choice).unwrap();
                    let keyword = if matches!(t.fork.arms[0].label, Label::Case { .. }) {
                        "match"
                    } else {
                        "if"
                    };
                    let token = file
                        .keyword(choice.start, t.fork.test.start, keyword)
                        .expect("keyword of a checked choice");
                    (
                        choice,
                        target,
                        ResultSlot {
                            slot,
                            token,
                            keyword,
                        },
                    )
                });
            }
        }
        for (start, (choice, target, mut place)) in sites {
            let still = occupied.contains(&start);
            if still || supplied.contains_key(&start) {
                let i = result.columns.len();
                let mut label = format!("{} result", place.keyword);
                if i > 0 {
                    label.push_str(&crate::steps::words::number(i + 1));
                }
                place.slot = f.bindings.len() + i;
                let claim = Claim::ResultColumn {
                    name: f.bindings[target.slot].label.clone(),
                    keyword: place.keyword,
                    still,
                };
                let mut heading =
                    Word::new(Fact::ResultColumn(start), claim, target.token).also(place.token);
                if !still {
                    heading.pieces.extend(supplied[&start].values().copied());
                }
                result.columns.push(ResultColumn {
                    choice,
                    label,
                    heading,
                });
            }
            result.places.insert(start, place);
        }
        let mut number = 0;
        for (start, (fork, path, dropped)) in tests {
            let choice = fork.extent;
            let pattern = match fork.arms[0].label {
                Label::Let { pattern, .. } => Some(pattern),
                _ => None,
            };
            let token = file
                .keyword(
                    start,
                    fork.test.start,
                    if pattern.is_some() { "if" } else { "match" },
                )
                .expect("test keyword");
            let slot = dropped.then_some(f.bindings.len() + result.columns.len());
            let keyword = if pattern.is_some() { "if let" } else { "match" };
            result.tested.insert(
                start,
                TestSlot {
                    slot,
                    keyword,
                    anchor: pattern.unwrap_or(token),
                },
            );
            if !dropped {
                continue;
            }
            number += 1;
            let call = describe::path(file, path, f);
            let mut label = format!("{call} result");
            if number > 1 {
                label.push_str(&crate::steps::words::number(number));
            }
            let heading = Word::new(
                Fact::TestColumn(start),
                Claim::TestColumn { call, keyword },
                path,
            )
            .also(token);
            result.columns.push(ResultColumn {
                choice,
                label,
                heading,
            });
        }
        let first = f.bindings.len()
            + result.columns.len()
            + f.discards.iter().filter(|(_, k)| k.needs_drop()).count();
        for (i, (slot, _)) in result.lent.values_mut().enumerate() {
            *slot = first + i;
        }
        result
    }
}

#[derive(Default)]
struct Fold {
    plan: Plan,
    code: BTreeSet<(usize, Ways)>,
    // Paths on which the column has held a value at least once.
    supplied: BTreeMap<Slot, Ways>,
    gaps: BTreeMap<(Slot, usize), (Vec<Interval>, States)>,
    gap_paths: BTreeMap<usize, Ways>,
    drops: BTreeMap<(Slot, Fact), Ways>,
    legs: BTreeMap<Ways, Arm>,
    lost: BTreeMap<Fact, BTreeSet<Slot>>,
}

pub(super) fn entrance(file: &File, fork: &Fork, i: usize) -> (Claim, Site) {
    let a = &fork.arms[i];
    match a.label {
        Label::Case { pattern, .. } => (Claim::Arm(i + 1), pattern),
        Label::Let { pattern, .. } => (Claim::Then, pattern),
        Label::Then => {
            let s = a.body.unwrap();
            (
                Claim::Then,
                Site {
                    end: s.start + 1,
                    last: s.first,
                    ..s
                },
            )
        }
        Label::Else => (
            Claim::Else,
            file.keyword(
                fork.arms[0].body.unwrap().end,
                a.body.unwrap().start,
                "else",
            )
            .expect("else before alternative"),
        ),
        Label::Skip => (
            Claim::Skip,
            file.keyword(fork.extent.start, fork.test.start, "if")
                .expect("if before test"),
        ),
    }
}

impl Fold {
    // A word of another arm may share the last row of this
    // body. Count it even if this arm occupies the row start.
    fn body_rows(&mut self, file: &File, arm: &history::Arm, ways: Ways) {
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        let pattern = match arm.label {
            Label::Case { pattern, .. } => Some(pattern),
            _ => None,
        };
        for site in pattern.into_iter().chain(arm.body) {
            let mut row = site.first;
            let mut at = site.start;
            for token in tokenize(file.snippet(site), FrontmatterAllowed::No) {
                let end = at + token.len as usize;
                let word = &file.text[at..end];
                if matches!(token.kind, K::Ident | K::RawIdent | K::Literal { .. })
                    && word != "else"
                {
                    self.code.insert((row, ways));
                }
                row += word.matches('\n').count();
                at = end;
            }
        }
    }

    fn intervals(&mut self, h: &History, bit: Ways, columns: Vec<Vec<Interval>>) {
        for (slot, intervals) in columns.into_iter().enumerate() {
            for i in intervals {
                let Fact::Gap(k, _) = i.word.fact else {
                    unreachable!()
                };
                let g = &h.gaps[k];
                let answer = &g.slots[g.active.binary_search(&slot).unwrap()];
                *self.gap_paths.entry(i.first).or_default() |= bit;
                let (intervals, states) = self.gaps.entry((slot, i.first)).or_default();
                intervals.push(i);
                states.at_gap(h, answer);
            }
        }
    }

    // End anchors agree at the return of the common call. The
    // issuing occurrences, and only those, select the two tips.
    fn either(visits: &mut [&mut Visit<'_>]) -> Option<Stage> {
        let [a, b] = visits else { return None };
        let end = |v: &Visit<'_>| {
            let Next::Mark(m) = v.steps.front()? else {
                return None;
            };
            let t = m.arrow.as_ref()?;
            let Fact::ReleaseAt(issue, anchor) = t.word.fact else {
                return None;
            };
            let Claim::Returned { call, .. } = &t.word.claim else {
                return None;
            };
            Some((issue, anchor, call.clone()))
        };
        let (left, anchor, call) = end(a)?;
        let (right, other, _) = end(b)?;
        if left == right || anchor != other {
            return None;
        }
        let tip = |v: &mut Visit<'_>| {
            let Some(Next::Mark(mut m)) = v.steps.pop_front() else {
                unreachable!()
            };
            let word = &mut m.arrow.as_mut().unwrap().word;
            let Claim::Returned { owner, .. } = &word.claim else {
                unreachable!()
            };
            word.claim = Claim::SelectedEnd(owner.clone());
            m.dots[0].words[0] = word.clone();
            (v.bit, m)
        };
        let tips = Box::new([tip(a), tip(b)]);
        let links = |i: usize| &tips[i].1.arrow.as_ref().unwrap().word.pieces;
        let stem = Word::new(
            Fact::OneEnd(anchor, left, right),
            Claim::OneReturn(call),
            links(0)[0],
        )
        .also(links(0)[2])
        .also(links(0)[1])
        .also(links(1)[1]);
        Some(Stage::Return { stem, tips })
    }

    fn common(&mut self, visits: &mut [&mut Visit<'_>], ways: Ways) -> Moment {
        let mut points = visits
            .iter_mut()
            .map(|v| {
                let Some(Next::Mark(m)) = v.steps.pop_front() else {
                    unreachable!("different continuations")
                };
                (v.bit, v.h, m)
            })
            .collect::<Vec<_>>();
        let (bit, history, mut first) = points.swap_remove(0);
        for (i, d) in first.dots.iter_mut().enumerate() {
            let slot = d.slot;
            let key = d.payment();
            let mut destroyed = if d.drop.is_some() { bit } else { 0 };
            let mut older = d
                .drop
                .take()
                .and_then(|_| (d.install.is_some() && !d.through).then(|| d.words.remove(0)));
            for (bit, _, m) in &points {
                let other = &m.dots[i];
                debug_assert_eq!((slot, key), (other.slot, other.payment()));
                if let Some(brush) = &mut d.after {
                    *brush = brush.meet(other.after.expect("ongoing column"));
                } else {
                    debug_assert!(other.after.is_none());
                }
                if other.drop.is_some() {
                    destroyed |= *bit;
                    if other.install.is_some() && !other.through && older.is_none() {
                        older = Some(other.words[0].clone());
                    }
                }
            }
            if destroyed != 0 {
                self.drops.insert((slot, key), destroyed);
            }
            if let Some(mut old) = older {
                let Claim::Replaced(name, ty) = old.claim else {
                    unreachable!()
                };
                // This dot gives the old and the new receipt in time
                // order, even when the old one exists on just one way.
                let incoming = d.words.last_mut().unwrap();
                let result = matches!(incoming.claim, Claim::Install { .. });
                if result {
                    debug_assert!(ty.moves() && ty.needs_drop());
                    incoming.claim = Claim::AfterDrop(name.clone());
                } else if let Claim::Finish { number, .. } = &incoming.claim {
                    // Order the old drop before the installation.
                    // Private packing can be on either side of it.
                    incoming.claim = Claim::Move(
                        format!("◇{number}"),
                        crate::steps::words::To::Named(name.clone()),
                    );
                }
                old.claim = if destroyed != ways {
                    Claim::MaybeReplaced {
                        name,
                        ty,
                        still: self
                            .supplied
                            .get(&slot)
                            .is_some_and(|&seen| seen & ways == ways),
                    }
                } else if result {
                    Claim::OldValue(name, ty)
                } else {
                    Claim::Replaced(name, ty)
                };
                d.words.insert(0, old);
            } else if matches!(key, Fact::End(_)) {
                let mut states = States::default();
                states.add(history, history.exit[slot]);
                for (_, h, _) in &points {
                    states.add(h, h.exit[slot]);
                }
                let word = &mut d.words[0];
                let Claim::Leaves(_, _, why) = &mut word.claim else {
                    unreachable!()
                };
                *why = if destroyed == ways {
                    Exit::Dropped
                } else if destroyed != 0 {
                    Exit::MaybeDropped {
                        still: !states.empty,
                    }
                } else if states.losses.is_empty() {
                    Exit::Plain
                } else if !states.empty && !states.full && states.losses.len() == 1 {
                    Exit::Moved(states.dates()[0])
                } else {
                    Exit::Departed {
                        lines: states.dates(),
                        possible: states.full || states.empty,
                    }
                };
                word.pieces.extend(states.losses.values().copied());
            }
            if matches!(d.after, Some(Brush::Full | Brush::Double)) {
                *self.supplied.entry(slot).or_default() |= ways;
            }
        }
        first
    }

    fn trail(&mut self, visits: &mut [&mut Visit<'_>], f: &Function, file: &File) -> Trail {
        let ways = visits.iter().fold(0, |n, v| n | v.bit);
        let mut out = Trail {
            ways,
            ..Trail::default()
        };
        loop {
            match visits[0].steps.front() {
                None => break,
                Some(Next::Join) => {
                    for v in &mut *visits {
                        let Some(Next::Join) = v.steps.pop_front() else {
                            unreachable!("unbalanced choice")
                        };
                    }
                    break;
                }
                Some(Next::Mark(_)) => {
                    if let Some(ret) = Self::either(visits) {
                        out.stages.push(ret);
                        continue;
                    }
                    let m = self.common(visits, ways);
                    for d in &m.dots {
                        out.widths.entry(d.slot).or_insert(1);
                        for w in &d.words {
                            if let Some(lost) = self.lost.get(&w.fact) {
                                for &s in lost {
                                    out.widths.entry(s).or_insert(1);
                                }
                            }
                        }
                    }
                    // Show possible destructions at a common brace
                    // in their prescribed reverse declaration order.
                    if m.dots
                        .first()
                        .is_some_and(|d| matches!(d.words[0].fact, Fact::End(_)))
                    {
                        let mut track = vec![];
                        let mut paid = false;
                        for d in m.dots.into_iter().rev() {
                            // A storage kill dates a loan end as well as
                            // the closing name. Give it its own track.
                            if d.words
                                .iter()
                                .any(|w| matches!(w.fact, Fact::StorageAt(..)))
                            {
                                if !track.is_empty() {
                                    out.stages.push(Stage::Point(Moment::dots(
                                        m.row,
                                        std::mem::take(&mut track),
                                    )));
                                }
                                out.stages.push(Stage::Point(Moment::dots(m.row, vec![d])));
                                paid = false;
                                continue;
                            }
                            if self.drops.contains_key(&(d.slot, Fact::End(d.slot))) {
                                if paid {
                                    out.stages.push(Stage::Point(Moment::dots(
                                        m.row,
                                        std::mem::take(&mut track),
                                    )));
                                }
                                paid = true;
                            }
                            track.push(d);
                        }
                        if !track.is_empty() {
                            out.stages.push(Stage::Point(Moment::dots(m.row, track)));
                        }
                    } else {
                        out.stages.push(Stage::Point(m));
                    }
                }
                Some(Next::Open(fork, _)) => {
                    let fork = fork.clone();
                    let mut branches: Vec<Vec<&mut Visit<'_>>> =
                        (0..fork.arms.len()).map(|_| Vec::new()).collect();
                    for v in &mut *visits {
                        let Some(Next::Open(_, arm)) = v.steps.pop_front() else {
                            unreachable!("choice missing")
                        };
                        branches[arm].push(v);
                    }
                    let mut arms = vec![];
                    let mut split = BTreeSet::new();
                    for (i, group) in branches.iter_mut().enumerate() {
                        let arm = self.trail(group, f, file);
                        self.body_rows(file, &fork.arms[i], arm.ways);
                        let (claim, token) = entrance(file, &fork, i);
                        self.legs.insert(
                            arm.ways,
                            Arm {
                                word: Word::new(Fact::Way(fork.test.start, i), claim, token),
                                body: fork.arms[i].body,
                            },
                        );
                        for (&s, &width) in &arm.widths {
                            let before = if let Some(b) = f.bindings.get(s) {
                                b.token.start < fork.extent.start
                            } else {
                                // A discarded result is received after its
                                // operands, and ends in the same statement.
                                // Only saved or tested results can span a fork.
                                self.plan
                                    .columns
                                    .get(s - f.bindings.len())
                                    .is_some_and(|p| p.choice.start <= fork.extent.start)
                            };
                            if before {
                                split.insert(s);
                            } else {
                                out.widths.insert(s, width);
                            }
                        }
                        arms.push(arm);
                    }
                    for &slot in &split {
                        let sum = arms
                            .iter()
                            .map(|a| a.widths.get(&slot).copied().unwrap_or(1))
                            .sum();
                        let width = out.widths.entry(slot).or_default();
                        *width = (*width).max(sum);
                    }
                    out.stages.push(Stage::Split {
                        fork,
                        slots: split.into_iter().collect(),
                        arms,
                    });
                }
            }
        }
        out
    }
}

pub(super) fn describe(
    file: &File,
    owner: u32,
    heading: Site,
    f: &Function,
    paths: &Paths<History>,
    products: Vec<BTreeMap<Id, describe::construction::Mount>>,
) -> Body {
    let mut common: Option<Body> = None;
    let mut request = None;
    let mut tokens = BTreeMap::new();
    let mut calls = BTreeMap::new();
    let mut fold = Fold {
        plan: Plan::new(file, f, paths),
        ..Fold::default()
    };
    let mut visits = vec![];
    let mut changing = vec![];
    for (i, (path, builds)) in paths.iter().zip(products).enumerate() {
        let bit = 1 << i;
        let h = &path.value;
        let mut b = describe::body(file, owner, heading, f, h, &fold.plan, builds);
        if common.is_none() {
            request = project::Request::new(file, f, &b);
            // The whole list is shared, including empty columns
            // for discarded results on a different visit. They
            // have no editable name even on their own visit.
            changing.resize_with(b.columns.len(), BTreeMap::new);
        }
        debug_assert_eq!(changing.len(), b.columns.len());
        if let Some(q) = &mut request {
            q.observe(h, &b);
        }
        for (calendar, col) in changing.iter_mut().zip(&b.columns) {
            for &dates in &col.unsettled {
                *calendar.entry(dates).or_insert(0) |= bit;
            }
        }
        for (site, p) in b.tokens.drain(..) {
            tokens.insert((site.start, site.end), (site, port(h, p)));
        }
        for (_, pair) in std::mem::take(&mut b.calls) {
            calls.insert(pair.1.start, pair);
        }
        fold.intervals(h, bit, std::mem::take(&mut b.intervals));
        visits.push(Visit {
            bit,
            h,
            steps: steps(
                h,
                std::mem::take(&mut b.moments),
                &b.columns,
                &mut fold.lost,
            ),
        });
        common.get_or_insert(b);
    }
    let mut b = common.unwrap();
    let mut root = fold.trail(&mut visits.iter_mut().collect::<Vec<_>>(), f, file);
    root.control(&fold.plan, b.columns.len(), false);
    debug_assert!(visits.iter().all(|v| v.steps.is_empty()));
    b.tokens = tokens.into_values().collect();
    b.calls = calls;
    b.intervals.resize_with(b.columns.len(), Vec::new);
    for ((slot, _), (mut intervals, states)) in fold.gaps {
        states.answer(slot, f, &mut intervals);
        b.intervals[slot].push(intervals.swap_remove(0));
    }
    b.branches = Some(Branches {
        root,
        changing,
        code: fold.code,
        drops: fold.drops,
        gaps: fold.gap_paths,
        legs: fold.legs,
        lost: fold.lost,
    });
    if let Some(request) = request {
        request.apply(&mut b);
    }
    b
}
