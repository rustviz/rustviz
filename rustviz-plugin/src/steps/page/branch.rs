//! Factor a family of linear descriptions. Inside an arm a cursor
//! advances only in the histories visiting that arm. At its join those
//! cursors wait for the others. In particular the first mark after a
//! fork is shared even when different numbers of instructions preceded
//! it. A source span is never a substitute for an operand identity.
mod after;
mod gaps;
mod incoming;
mod inputs;
mod order;
mod qualifications;
mod releases;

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
    // Only where restricting the incident visits matters.
    pub incoming: BTreeMap<Slot, Brush>,
}

pub(super) enum Stage {
    Point(Moment, Ways),
    Return {
        stem: Word,
        tips: Box<[(Ways, Moment); 2]>,
    },
    Split {
        fork: Fork,
        slots: Vec<Slot>,
        bare: bool,
        arms: Vec<Trail>,
    },
}

impl Trail {
    /// A column with a join already presents all the alternatives.
    /// A test with no such column needs a bare fork. Keep it connected
    /// through any intermediate choice on the way to another bare fork.
    fn control(&mut self, slot: Slot, incoming: bool) -> usize {
        let mut width = 0;
        for stage in &mut self.stages {
            let Stage::Split {
                slots, bare, arms, ..
            } = stage
            else {
                continue;
            };
            let bare = *bare;
            let mut parallel = 0;
            let mut widest = 0;
            for arm in arms {
                let n = arm.control(slot, incoming || bare);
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
    strokes: Vec<Option<Brush>>,
    losses: BTreeMap<Fact, BTreeSet<Slot>>,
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
        for &at in c.invalid.values() {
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
            // A literal has no producer event. Put it before the
            // first intervening close or join, like a named supply.
            Fact::Event(k)
                if h.events[k].arm_value.is_some()
                    && h.shared.references.contains_key(&k)
                    && matches!(
                        h.events[k].action,
                        Action::Write {
                            input: history::Input::Constant,
                            ..
                        }
                    ) =>
            {
                let leaf = h.events[k].arm_value.unwrap();
                let contains = |s: Site| s.start <= leaf.start && leaf.end <= s.end;
                let cut = h
                    .closes
                    .iter()
                    .filter(|c| contains(c.block))
                    .map(|c| c.cut)
                    .chain(
                        h.turns
                            .iter()
                            .filter(|t| contains(t.fork.extent))
                            .map(|t| t.end),
                    )
                    .fold(k, usize::min);
                (cut, leaf.end, 1)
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
                        Action::Complete { .. } => Fact::StartAt(at),
                        Action::Lend { site, .. } => Fact::LentAt(site.end),
                        Action::EndTemporary { value, end, .. } => {
                            let Action::Lend { site, .. } = h.events[*value + 1].action else {
                                unreachable!("temporary without an owner")
                            };
                            let leg = h
                                .turns
                                .iter()
                                .find(|t| *value < t.start && (t.start..t.end).contains(&k))
                                .map(|t| t.arm);
                            Fact::EndAt(site.end, *end, leg)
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
            for w in &mut s.words {
                let prior = w.fact;
                word(w);
                if matches!(w.fact, Fact::StartAt(_)) {
                    if let Some(expired) = cuts.remove(&prior) {
                        lost.entry(w.fact).or_default().extend(expired);
                    }
                }
            }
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
    losses: BTreeMap<usize, Site>,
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

    fn dates(&self) -> Vec<usize> {
        let mut dates: Vec<_> = self.losses.values().map(|s| s.first).collect();
        dates.dedup();
        dates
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
    pub after: after::After,
    end_order: BTreeMap<usize, usize>,
    stem: bool,
    // A read in arithmetic gets a dot when it is the first
    // conflict or a later change would hide the old input
    // on any visit. Use its token, never a row or
    // a visit's local event number.
    pub marked_reads: BTreeSet<(Slot, usize)>,
    // Some receipt needs the activation date after a change
    // of base. The date belongs to every visit to that call.
    pub starts: BTreeSet<usize>,
    // All destinations visible at a single starred operation.
    pub objects: BTreeMap<usize, BTreeSet<Slot>>,
    // At the same call, an argument can carry a different loan
    // on each arrival. Retain sets of joint requirements.
    pub inputs: BTreeMap<usize, Vec<Vec<String>>>,
    // A mark joined to another one requires a clear interval
    // on every visit, including any release after an input.
    ends: BTreeSet<usize>,
    // Completion in the source determines numbering, even on
    // a visit that never starts evaluation of the producer.
    pub temporaries: BTreeMap<usize, (Site, Kind, bool)>,
    pub columns: Vec<ResultColumn>,
    pub places: BTreeMap<usize, ResultSlot>,
    pub tested: BTreeMap<usize, TestSlot>,
}

impl Plan {
    pub(super) fn end_after(&self, h: &History, i: Id) -> bool {
        match h.events[i].action {
            Action::Load { source, .. }
            | Action::Read { source, .. }
            | Action::Borrow { source, .. } => self.ends.contains(&source.token.start),
            _ => false,
        }
    }

    pub(super) fn rank(&self, h: &History, issue: Id) -> usize {
        self.end_order[&order::token(h, issue)]
    }

    pub(super) fn new(file: &File, f: &Function, paths: &Paths<History>) -> Self {
        let mut result = Self {
            end_order: order::ranks(paths),
            after: after::After::new(paths),
            stem: releases::stem(paths),
            ..Self::default()
        };
        for (site, kind) in &f.discards {
            if kind.needs_drop() {
                result
                    .temporaries
                    .insert(site.end, (*site, kind.clone(), false));
            }
        }
        let mut sites = BTreeMap::new();
        let mut tests = BTreeMap::new();
        // Being occupied on entry and receiving a first value inside
        // the expression are distinct witnesses for a separate column.
        let mut occupied = BTreeSet::new();
        let mut supplied = BTreeMap::<usize, BTreeMap<usize, Site>>::new();
        for path in paths.iter() {
            let h = &path.value;
            result.calculated_inputs(h);
            for (id, e) in h.events.iter().enumerate() {
                if let Action::Lend { value, site, .. } = e.action {
                    let kind = h.supplied(f, value).expect("temporary production");
                    result
                        .temporaries
                        .insert(site.end, (site, kind.clone(), true));
                }
                if let Action::Call { path, .. } = e.action {
                    if h.shared.results.contains_key(&id) {
                        let sets = result.inputs.entry(path.start).or_default();
                        let owners = describe::result_owners(f, h, id);
                        if !sets.contains(&owners) {
                            sets.push(owners);
                        }
                    }
                }
                if let Action::Store { target: source, .. } | Action::Load { source, .. } = e.action
                {
                    result
                        .objects
                        .entry(source.token.start)
                        .or_default()
                        .insert(h.shared.contents[&id].root);
                }
                if let Action::Load { source, .. }
                | Action::Read { source, .. }
                | Action::Borrow { source, .. } = e.action
                {
                    if h.ends_after(id) {
                        result.ends.insert(source.token.start);
                    }
                }
            }
            let losses = h
                .shared
                .references
                .values()
                .filter_map(|r| Some((r.obstacle()?, r.lost?)))
                .chain(h.shared.blocked.values().map(|b| (b.issue, b.cause)));
            for (issue, cause) in losses {
                if let history::Loss::Activation(call) = cause {
                    let slot = h.shared.loans[&issue].owner;
                    if let Fact::Event(_) = describe::loss::activation(h, slot, call).0 {
                        let Action::Call { path, .. } = h.events[call].action else {
                            unreachable!()
                        };
                        result.starts.insert(path.start);
                    }
                }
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
        result
    }
}

#[derive(Default)]
struct Fold {
    plan: Plan,
    code: BTreeSet<(usize, Ways)>,
    // Paths on which the column has held a value at least once.
    supplied: BTreeMap<Slot, Ways>,
    gaps: BTreeMap<(Slot, usize), Vec<(usize, Interval)>>,
    gap_paths: BTreeMap<usize, Ways>,
    drops: BTreeMap<(Slot, Fact), Ways>,
    legs: BTreeMap<Ways, Arm>,
    lost: BTreeMap<Fact, BTreeSet<Slot>>,
}

pub(super) fn entrance(file: &File, fork: &Fork, i: usize) -> (Claim, Site) {
    let a = &fork.arms[i];
    if let Label::Right(op) = fork.arms[0].label {
        return match a.body {
            Some(right) => (Claim::RightSide(op), right),
            None => (Claim::SkipSide(op), fork.test),
        };
    }
    match a.label {
        Label::Right(_) => unreachable!(),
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

    fn intervals(&mut self, index: usize, columns: Vec<Vec<Interval>>) {
        for (s, items) in columns.into_iter().enumerate() {
            for i in items {
                *self.gap_paths.entry(i.first).or_default() |= 1 << index;
                self.gaps.entry((s, i.first)).or_default().push((index, i));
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
            v.observe(&m);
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
                v.observe(&m);
                (v.bit, v.h, m)
            })
            .collect::<Vec<_>>();
        let (bit, history, mut first) = points.remove(0);
        qualifications::call(&mut first, &points);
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
                qualifications::storage(d, i, bit, &points, ways);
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
            if self.plan.stem {
                if let Some(ret) = Self::either(visits) {
                    out.stages.push(ret);
                    continue;
                }
            }
            releases::pay(visits, &mut out);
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
                    let m = self.common(visits, ways);
                    for d in &m.dots {
                        out.widths.entry(d.slot).or_insert(1);
                    }
                    for w in m.words() {
                        if let Some(lost) = self.lost.get(&w.fact) {
                            for &s in lost {
                                out.widths.entry(s).or_insert(1);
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
                            if d.words.iter().any(|w| {
                                matches!(w.fact, Fact::StorageAt(..) | Fact::StorageOn(..))
                            }) {
                                if !track.is_empty() {
                                    out.stages.push(Stage::Point(
                                        Moment::dots(m.row, std::mem::take(&mut track)),
                                        ways,
                                    ));
                                }
                                out.stages
                                    .push(Stage::Point(Moment::dots(m.row, vec![d]), ways));
                                paid = false;
                                continue;
                            }
                            if self.drops.contains_key(&(d.slot, Fact::End(d.slot))) {
                                if paid {
                                    out.stages.push(Stage::Point(
                                        Moment::dots(m.row, std::mem::take(&mut track)),
                                        ways,
                                    ));
                                }
                                paid = true;
                            }
                            track.push(d);
                        }
                        if !track.is_empty() {
                            out.stages
                                .push(Stage::Point(Moment::dots(m.row, track), ways));
                        }
                    } else {
                        out.stages.push(Stage::Point(m, ways));
                    }
                }
                Some(Next::Open(fork, _)) => {
                    let fork = fork.clone();
                    let prior = visits[0].strokes.clone();
                    let mut branches: Vec<Vec<&mut Visit<'_>>> =
                        (0..fork.arms.len()).map(|_| Vec::new()).collect();
                    for v in &mut *visits {
                        let Some(Next::Open(_, arm)) = v.steps.pop_front() else {
                            unreachable!("choice missing")
                        };
                        branches[arm].push(v);
                    }
                    let arrivals = incoming::separate(&branches, f);
                    let mut arms = vec![];
                    let mut split = BTreeSet::new();
                    for (group, incoming) in branches.iter_mut().zip(arrivals) {
                        let mut arm = self.trail(group, f, file);
                        arm.incoming = incoming;
                        for (&s, &width) in &arm.widths {
                            let before = if let Some(b) = f.bindings.get(s) {
                                b.token.start < fork.extent.start
                            } else {
                                // Every live anonymous owner also
                                // participates if touched on an arm.
                                prior[s].is_some()
                                    || self
                                        .plan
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
                    // A calculation can be completely silent. An
                    // insertion in a block still has a support even
                    // if neither arm has a dot, sign or arrow.
                    if matches!(fork.arms[0].label, Label::Right(_))
                        && arms.iter().all(|arm| arm.stages.is_empty())
                    {
                        let right = fork.arms[0].body.unwrap();
                        // An insertion above the whole statement can
                        // have the very same row as the right side.
                        if !self
                            .gap_paths
                            .range(right.first..=right.last)
                            .any(|(_, &at)| at & !arms[0].ways == 0)
                        {
                            continue;
                        }
                    }
                    for (i, arm) in arms.iter().enumerate() {
                        split.extend(arm.incoming.keys().copied());
                        self.body_rows(file, &fork.arms[i], arm.ways);
                        let (claim, token) = entrance(file, &fork, i);
                        self.legs.insert(
                            arm.ways,
                            Arm {
                                word: Word::new(Fact::Way(fork.test.start, i), claim, token),
                                body: fork.arms[i].body,
                            },
                        );
                    }
                    for &slot in &split {
                        let sum = arms
                            .iter()
                            .map(|a| a.widths.get(&slot).copied().unwrap_or(1))
                            .sum();
                        let width = out.widths.entry(slot).or_default();
                        *width = (*width).max(sum);
                    }
                    // If all the split columns end on the legs,
                    // there is still a join to show.
                    let bare = split.iter().all(|&s| {
                        prior[s].is_some() && visits.iter().all(|v| v.strokes[s].is_none())
                    });
                    out.stages.push(Stage::Split {
                        fork,
                        bare,
                        slots: split.into_iter().collect(),
                        arms,
                    });
                }
            }
        }
        out
    }
}

// An extra use can connect lifetime requirements even when
// the body has one visit. Use the very same test and links.
pub(super) fn extensions(file: &File, f: &Function, h: &History, b: &mut Body) {
    let access = gaps::Accesses::default();
    for (s, col) in b.intervals.iter_mut().enumerate() {
        if col.iter().any(|g| g.actual.is_some()) {
            *col = std::mem::take(col)
                .into_iter()
                .map(|g| {
                    if g.actual.is_some() {
                        let local = g.word.fact;
                        let mut answer = access.answer(file, f, &[h], s, vec![(0, g)]);
                        answer.word.fact = local;
                        answer
                    } else {
                        g
                    }
                })
                .collect();
        }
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
        fold.intervals(i, std::mem::take(&mut b.intervals));
        let mut losses = BTreeMap::new();
        let sequence = steps(h, std::mem::take(&mut b.moments), &b.columns, &mut losses);
        for (&fact, slots) in &losses {
            fold.lost.entry(fact).or_default().extend(slots);
        }
        visits.push(Visit {
            bit,
            h,
            steps: sequence,
            strokes: vec![None; b.columns.len()],
            losses,
        });
        common.get_or_insert(b);
    }
    let mut b = common.unwrap();
    let mut root = fold.trail(&mut visits.iter_mut().collect::<Vec<_>>(), f, file);
    root.control(b.columns.len(), false);
    debug_assert!(visits.iter().all(|v| v.steps.is_empty()));
    b.tokens = tokens.into_values().collect();
    b.calls = calls;
    b.intervals.resize_with(b.columns.len(), Vec::new);
    let access = gaps::Accesses::new(&visits);
    let histories: Vec<_> = visits.iter().map(|v| v.h).collect();
    for ((slot, _), intervals) in fold.gaps {
        b.intervals[slot].push(access.answer(file, f, &histories, slot, intervals));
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
