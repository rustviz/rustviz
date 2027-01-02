//! Draw one family from its ordered operation table. The table
//! decides which marks exist, which belong together and which
//! visits support each part. The trail gives the layout its widths.
mod order;
mod strokes;
mod table;
pub(super) use strokes::Walk;
pub(super) use table::{Item, Table, View};

use super::{model::*, *};
use crate::steps::{paths::Paths, words::Claim};
use history::{Action, Fork, Label, State};
use std::collections::BTreeSet;

pub(super) type Ways = u64;

pub(super) struct Arm {
    pub word: Word,
    pub body: Option<Site>,
}

pub(super) struct Branches {
    pub walks: Vec<Walk>,
    pub root: Trail,
    // A change can wait on one visit and already be settled on
    // another. Each pair of dates keeps its own set of visits.
    pub changing: Vec<BTreeMap<(usize, usize), Ways>>,
    // First rows of names or literals in a particular alternative.
    pub code: BTreeSet<(usize, Ways)>,
    pub gaps: BTreeMap<history::Position, Ways>,
    pub drops: BTreeMap<(Slot, Fact), Ways>,
    pub legs: BTreeMap<Ways, Arm>,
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
    Edit {
        row: usize,
        byte: usize,
    },
    // The support of the principal mark, and the columns
    // whose strokes are cut by a cost at this very level.
    Point(Moment, Ways, Vec<Slot>),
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
