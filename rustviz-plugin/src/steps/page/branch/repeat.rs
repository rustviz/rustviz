//! The same factorization as a choice, with different continuations.
//! The test includes arrivals from both the prologue and the body.
//! Every failed test and every break reaches the common exit.
use super::*;
use crate::steps::{loops::Syntax, words::BorrowKind};

pub(in crate::steps::page) struct Repeat {
    pub keyword: Site,
    pub brace: Site,
    pub dispatch: Option<Dispatch>,
    pub leave: Option<Trail>,
    pub returns: BTreeMap<usize, BackEdge>,
    pub start: BTreeMap<Slot, Brush>,
    pub body: Trail,
}

/// All visits which pay the same arrow and just the entries to
/// which that arrow leads. A later read is dated on those entries.
#[derive(Default)]
pub(in crate::steps::page) struct BackEdge {
    pub ways: Ways,
    pub next: Ways,
    pub reasons: BTreeMap<Slot, Word>,
}

pub(in crate::steps::page) struct Dispatch {
    pub row: usize,
    pub test: Trail,
    pub skip: Ways,
}

impl Repeat {
    pub(in crate::steps::page) fn parts(&self) -> impl Iterator<Item = &Trail> {
        [
            self.dispatch.as_ref().map(|d| &d.test),
            Some(&self.body),
            self.leave.as_ref(),
        ]
        .into_iter()
        .flatten()
    }
    pub(in crate::steps::page) fn parts_mut(&mut self) -> impl Iterator<Item = &mut Trail> {
        [
            self.dispatch.as_mut().map(|d| &mut d.test),
            Some(&mut self.body),
            self.leave.as_mut(),
        ]
        .into_iter()
        .flatten()
    }
}

impl Fold {
    pub(super) fn repeated(
        &mut self,
        visits: &mut [Visit<'_>],
        f: &Function,
        file: &File,
        s: &Syntax,
        paths: &Paths<History>,
    ) -> Trail {
        let (mut incoming, mut heads): (Vec<_>, Vec<_>) = visits
            .iter_mut()
            .partition(|v| v.h.piece.as_ref().unwrap().from.is_none());
        let mut root = self.trail(&mut incoming, f, file);
        let mut start = BTreeMap::new();
        for v in &mut heads {
            let h = v.h;
            for (slot, b) in f.bindings.iter().enumerate() {
                if b.scope != f.body.block || b.token.start >= s.statement.start {
                    continue;
                }
                let last = state(h, slot, h.first());
                if last != State::Empty {
                    *self.supplied.entry(slot).or_default() |= v.bit;
                }
                let mut ink = match last {
                    State::Full(k)
                        if h.shared
                            .references
                            .get(&k)
                            .is_some_and(|r| r.lost.is_some_and(|l| l.before(h.first()))) =>
                    {
                        Brush::Missing
                    }
                    State::Full(_) if b.mutable => Brush::Full,
                    State::Full(_) => Brush::Double,
                    _ => Brush::Missing,
                };
                for k in h
                    .shared
                    .ends
                    .iter()
                    .map(|e| e.issue)
                    .chain(h.shared.suspended.keys().copied())
                    .filter(|&k| k < h.first())
                {
                    if let Action::Borrow { source, access, .. } = h.events[k].action {
                        if source.slot == slot {
                            ink = ink.meet(if access.kind == BorrowKind::Mutable {
                                Brush::Missing
                            } else {
                                Brush::Double
                            });
                        }
                    }
                }
                v.strokes[slot] = Some(ink);
                let brush = start.entry(slot).or_insert(Brush::Full);
                *brush = brush.meet(ink);
            }
            let Some(test) = s.test else {
                continue;
            };
            // The two sentinels delimit the test, its selected arm
            // and the continuation. There is no common join.
            let boundary = v
                .steps
                .iter()
                .position(|n| matches!(n,Next::Open(t,_) if t.test==test))
                .unwrap();
            v.steps[boundary] = Next::Join;
            let mut depth = 0;
            let last = v
                .steps
                .iter()
                .enumerate()
                .skip(boundary + 1)
                .find_map(|(i, x)| {
                    match x {
                        Next::Open(..) => depth += 1,
                        Next::Join if depth == 0 => return Some(i),
                        Next::Join => depth -= 1,
                        Next::Mark(_) | Next::Jump(_) => (),
                    }
                    None
                })
                .expect("end of while");
            v.steps.remove(last);
        }
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        let mut returns = BTreeMap::<usize, BackEdge>::new();
        let mut range = 0;
        let entries: Vec<Ways> = paths
            .entries()
            .map(|(tree, _)| {
                let start = range;
                range += tree.len();
                (start..range).fold(0, |bits, i| bits | (1 << i))
            })
            .collect();
        let destinations: Vec<_> = paths.entries().flat_map(|(_, exits)| exits).collect();
        for v in &heads {
            let Some(to) = destinations[v.bit.trailing_zeros() as usize] else {
                continue;
            };
            let token =
                v.h.piece
                    .as_ref()
                    .unwrap()
                    .departure
                    .map_or(brace, |d| d.site);
            let arrow = returns.entry(token.start).or_default();
            arrow.ways |= v.bit;
            arrow.next |= entries[*to];
        }
        for token in s.continues.iter().chain([&brace]) {
            if let Some(arrow) = returns.get_mut(&token.start) {
                arrow.reasons = reasons(f, s, &heads, *token, arrow);
            }
        }
        let dispatch = s.test.map(|at| Dispatch {
            row: at.last,
            test: self.trail(&mut heads, f, file),
            skip: heads
                .iter()
                .filter(|v| v.h.turns[0].arm == 1)
                .fold(0, |a, v| a | v.bit),
        });
        // Both jumps interrupt any enclosing arms. Discard their
        // remaining delimiters before selecting the actual exits.
        let skip = dispatch.as_ref().map_or(0, |d| d.skip);
        let mut enter: Vec<_> = heads
            .iter_mut()
            .filter(|v| v.bit & skip == 0)
            .map(|v| &mut **v)
            .collect();
        let body = self.trail(&mut enter, f, file);
        for v in &mut heads {
            if v.departed {
                v.departed = false;
                let site = v.h.piece.as_ref().unwrap().departure.unwrap().site;
                for _ in v.h.turns.iter().filter(|t| {
                    Some(t.fork.test) != s.test
                        && t.fork.extent.start < site.start
                        && site.end <= t.fork.extent.end
                }) {
                    assert!(matches!(v.steps.pop_front(), Some(Next::Join)));
                }
            }
        }
        let mut leaving: Vec<_> = heads
            .into_iter()
            .filter(|v| v.h.piece.as_ref().unwrap().to.is_none())
            .collect();
        let leave = (!leaving.is_empty()).then(|| self.trail(&mut leaving, f, file));
        let repeat = Repeat {
            keyword: s.keyword,
            brace,
            start,
            returns,
            dispatch,
            leave,
            body,
        };
        for strip in repeat.parts() {
            for (&slot, &width) in &strip.widths {
                let n = root.widths.entry(slot).or_default();
                *n = (*n).max(width);
            }
        }
        root.stages.push(Stage::Repeat(Box::new(repeat)));
        root
    }
}

// Each cut carries the whole set of counterexamples for its spelling.
// The state above is still the conclusion over all its arrivals.
pub(super) fn qualify(
    file: &File,
    s: &Syntax,
    histories: &[&History],
    (v, k): (usize, usize),
    slot: Slot,
    name: &str,
    mut word: Word,
) -> Word {
    use crate::steps::{
        loops::{Demand, Leg},
        words::{NextNeed, UseTime},
    };
    let h = histories[v];
    let p = h.piece.as_ref().unwrap();
    let g = &h.gaps[k];
    let b = p
        .cuts
        .iter()
        .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
        .unwrap();
    let Some(witnesses) = b.failures.get(&slot) else {
        return word;
    };
    if let Claim::AtBreak(Line::Joined(Join::Unavailable { earlier, .. }, _), _) = &mut word.claim {
        let incoming = witnesses
            .iter()
            .filter(|w| matches!(w.lost, Demand::Written(_)) && w.needed == Demand::Edit);
        *earlier = (p.to.is_some() || (p.departure.is_some() && s.in_body(b.before)))
            && p.from.is_some()
            && incoming.clone().next().is_some()
            && incoming
                .into_iter()
                .all(|w| w.route.contains(&Leg::Back) && !w.route.contains(&Leg::Entry));
        if *earlier {
            word = word.also(s.keyword);
        }
        return word;
    }
    // An immediate obstruction already explains the refusal. A
    // later use explains why a readable occupant cannot be taken.
    if !g.slots[g.active.binary_search(&slot).unwrap()].read {
        return word;
    }
    let Some(w) = witnesses
        .iter()
        .filter(|w| w.lost == Demand::Edit)
        .min_by_key(|w| {
            (
                w.route.contains(&Leg::Back),
                match w.needed {
                    Demand::Written(p) => p,
                    Demand::Edit => usize::MAX,
                },
            )
        })
    else {
        return word;
    };
    // A traversal of the brace can lead to a test operand, an
    // operation in the body or the rest of the function.
    let later = w.route.contains(&Leg::Back);
    let when = if later {
        match w.route.last() {
            _ if matches!(w.needed,Demand::Written(byte) if byte>=s.expression.end) => {
                UseTime::AfterLoop
            }
            Some(Leg::Enter) => UseTime::NextBody,
            Some(Leg::Leave) => UseTime::AfterLoop,
            _ if s.test.is_none() => UseTime::NextBody,
            _ => UseTime::NextTest,
        }
    } else {
        UseTime::Direct
    };
    let need = match w.needed {
        Demand::Edit => NextNeed::SameMove,
        Demand::Written(byte) => {
            use crate::steps::history::{Action, Input};
            let (i, h, token) = histories
                .iter()
                .find_map(|h| {
                    h.events
                        .iter()
                        .enumerate()
                        .skip(h.first())
                        .find_map(|(i, e)| {
                            let source = match e.action {
                                Action::Read { source, .. }
                                | Action::Load { source, .. }
                                | Action::Borrow { source, .. }
                                | Action::DropThrough { target: source, .. }
                                | Action::Store { target: source, .. } => source,
                                _ => return None,
                            };
                            (source.slot == slot && source.token.start == byte).then_some((
                                i,
                                *h,
                                source.token,
                            ))
                        })
                })
                .expect("next use");
            let call = h.events[i + 1..].iter().find_map(|e| match &e.action {
                Action::Call {
                    path,
                    args,
                    format: None,
                    ..
                } if matches!(&args[..],[Input::From(k)] if *k==i)
                    && matches!(h.events[i].action, Action::Read { .. }) =>
                {
                    Some(*path)
                }
                _ => None,
            });
            if let Some(path) = call {
                word = word.also(path);
            }
            word = word.also(token);
            let line = token.first;
            // A consumer which forms the condition still has an
            // underline. Naming the line avoids repeating the test.
            let named = call.filter(|path| {
                !h.turns.iter().any(|t| {
                    let test = t.fork.test;
                    test.start <= path.start && token.end <= test.end
                })
            });
            if matches!(when, UseTime::NextBody | UseTime::NextTest)
                && matches!(
                    h.events[i].action,
                    Action::Read {
                        mode: history::Mode::Move,
                        ..
                    }
                )
            {
                NextNeed::Move {
                    line,
                    at_test: when == UseTime::NextTest,
                }
            } else if let Some(path) = named {
                NextNeed::Call {
                    function: describe::path(file, path),
                    line,
                    when,
                }
            } else {
                NextNeed::Use { line, when }
            }
        }
    };
    if later {
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        word = word.also(brace).also(s.keyword);
    }
    let Claim::AtBreak(state, allowed) = word.claim else {
        unreachable!()
    };
    word.claim = Claim::CannotMove {
        state: Box::new(state),
        allowed,
        name: name.into(),
        need,
    };
    word
}

// Between operations a faded line has an occupant, but offers no edit.
// Its origin is the actual boundary, even without a dot. The two
// continuations of a test can have different sets of arriving rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::steps::page) enum StrokeStart {
    Head,
    Enter,
    Leave,
    Join(usize),
    Mark(Fact),
}

#[derive(Default)]
pub(super) struct Holdings {
    at: BTreeMap<(Slot, StrokeStart), States>,
    installing: BTreeMap<Slot, Id>,
}

impl Holdings {
    pub(super) fn control(&mut self, h: &History, at: StrokeStart, cut: Id) {
        for (s, _) in h.exit.iter().enumerate() {
            if let Some(value) = last_state(h, s, cut) {
                self.at.entry((s, at)).or_default().add(h, value);
            }
        }
    }

    pub(super) fn preparing(&mut self, mounts: &BTreeMap<Id, describe::construction::Mount>) {
        self.installing.clear();
        for &m in mounts.values() {
            if let describe::construction::Mount::Fresh(write, p) = m {
                self.installing.insert(p.slot, write);
            }
        }
    }

    pub(super) fn after(&mut self, h: &History, d: &Dot, cut: Id) {
        let s = d.slot;
        let occupant = if self.installing.get(&s).is_some_and(|&write| cut <= write) {
            State::Empty
        } else {
            state(h, s, cut)
        };
        self.at
            .entry((s, StrokeStart::Mark(d.payment())))
            .or_default()
            .add(h, occupant);
    }

    pub(super) fn words(self, f: &Function) -> BTreeMap<(Slot, StrokeStart), Word> {
        self.at
            .into_iter()
            .map(|(key, states)| {
                let s = key.0;
                let b = &f.bindings[s];
                let claim = if states.empty {
                    if states.full || !states.losses.is_empty() {
                        Claim::PossiblyEmpty {
                            name: b.label.clone(),
                            moves: states.dates(),
                        }
                    } else {
                        Claim::Empty(b.label.clone())
                    }
                } else if states.losses.is_empty() {
                    Claim::Occupant(b.label.clone(), b.ty.clone())
                } else {
                    Claim::PriorMove {
                        name: b.label.clone(),
                        lines: states.dates(),
                        possible: states.full,
                    }
                };
                let w = Word::new(Fact::State(s), claim, b.token);
                (key, states.losses.values().fold(w, |w, &t| w.also(t)))
            })
            .collect()
    }
}

fn state(h: &History, s: Slot, cut: Id) -> State {
    last_state(h, s, cut).expect("visible binding")
}
fn last_state(h: &History, s: Slot, cut: Id) -> Option<State> {
    h.events[..cut]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(id, e)| match e.action {
            Action::Read {
                source,
                mode: history::Mode::Move,
                ..
            } if source.slot == s => Some(State::Moved(id)),
            Action::Enter { slot } if slot == s => Some(State::Full(id)),
            Action::Write { target, .. } if target.slot == s => Some(State::Full(id)),
            Action::Empty { slot } if slot == s => Some(State::Empty),
            _ => None,
        })
}

fn part(s: &Syntax, site: Site) -> crate::steps::words::UseTime {
    use crate::steps::words::UseTime;
    if site.start < s.body.start {
        UseTime::NextTest
    } else if site.end <= s.body.end {
        UseTime::NextBody
    } else {
        UseTime::AfterLoop
    }
}

// Explain the *owner's* restriction at the brace. The future uses
// belong to the carriers, including those keeping only the lifetime.
// No one path has to contain all of the named uses.
fn reasons(
    f: &Function,
    s: &Syntax,
    heads: &[&mut Visit<'_>],
    token: Site,
    arrow: &BackEdge,
) -> BTreeMap<Slot, Word> {
    use crate::steps::words::FutureUse;
    use history::Input;
    let mut calls = BTreeMap::new();
    let mut held = BTreeMap::<Slot, BTreeMap<usize, FutureUse>>::new();
    let mut support = BTreeMap::<Slot, Ways>::new();
    let mut sites = BTreeMap::<Slot, BTreeMap<usize, Site>>::new();
    let mut indirect = BTreeSet::new();
    let mut ways = 0;
    let mut arriving = 0;
    let mut reads = BTreeMap::new();
    for v in heads {
        let h = v.h;
        let later = arrow.next & v.bit != 0;
        if later {
            arriving |= v.bit;
        }
        let mut written = BTreeSet::new();
        for e in &h.events[h.first()..] {
            // Only a use of the incoming value can justify
            // certainty about its date. An assignment on this
            // very row can put a different receipt in the slot.
            if later {
                match e.action {
                    Action::Enter { slot } | Action::Empty { slot } => {
                        written.insert(slot);
                    }
                    Action::Write { target, .. } => {
                        written.insert(target.slot);
                    }
                    Action::Read { source, .. }
                    | Action::Borrow { source, .. }
                    | Action::Load { source, .. }
                    | Action::Mention { source, .. }
                    | Action::Store { target: source, .. }
                    | Action::DropThrough { target: source, .. }
                        if !written.contains(&source.slot) =>
                    {
                        let site = source.token;
                        *reads
                            .entry((source.slot, site.first, part(s, site)))
                            .or_insert(0) |= v.bit;
                    }
                    _ => {}
                }
            }
            let Action::Call {
                path,
                args,
                format: None,
                ..
            } = &e.action
            else {
                continue;
            };
            if let [Input::From(k)] = &args[..] {
                if let Action::Read { source, .. } = h.events[*k].action {
                    calls.insert(source.token.start, *path);
                }
            }
        }
    }
    for v in heads.iter().filter(|v| arrow.ways & v.bit != 0) {
        ways |= v.bit;
        let h = v.h;
        for (&issue, debts) in &h.shared.suspended {
            let Action::Borrow { source, access, .. } = h.events[issue].action else {
                unreachable!()
            };
            let owner = source.slot;
            let links = sites.entry(owner).or_default();
            links.insert(source.token.start, source.token);
            if access.through {
                indirect.insert(owner);
            }
            *support.entry(owner).or_default() |= v.bit;
            let reasons = held.entry(owner).or_default();
            for debt in debts {
                let b = &f.bindings[debt.slot];
                let name = &b.label;
                links.insert(b.token.start, b.token);
                if debt.uses.is_empty() {
                    reasons.insert(b.token.start, FutureUse::Input(name.clone()));
                }
                for &at in &debt.uses {
                    links.insert(at.start, at);
                    let holder = name.clone();
                    let line = at.first;
                    let when = part(s, at);
                    if when != crate::steps::words::UseTime::NextTest {
                        if let Some(&site) = calls.get(&at.start) {
                            links.insert(site.start, site);
                        }
                    }
                    let certain = reads.get(&(debt.slot, line, when)) == Some(&arriving);
                    let usage = FutureUse::Read {
                        holder,
                        line,
                        when,
                        certain,
                    };
                    reasons.insert(at.start, usage);
                }
            }
        }
    }
    held.into_iter()
        .map(|(slot, uses)| {
            let claim = Claim::AcrossTest {
                owner: f.bindings[slot].label.clone(),
                uses: uses.into_values().collect(),
                through: indirect.contains(&slot),
                possible: support[&slot] != ways,
            };
            let mut word = Word::new(Fact::At(token.start), claim, token).also(s.keyword);
            for &t in sites[&slot].values() {
                word = word.also(t)
            }
            (slot, word)
        })
        .collect()
}
