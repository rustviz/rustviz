//! Draw one family from its ordered operation table. The table
//! decides which marks exist, which belong together and which
//! visits support each part. The trail gives the layout its widths.
mod earlier;
use earlier::Earlier;
mod order;
mod repeat;
pub(super) use repeat::Repeat;
mod strokes;
mod table;
pub(super) use strokes::Walk;
use table::Labels;
pub(super) use table::{Item, Table, View};

use super::{model::*, *};
use crate::steps::{paths::Paths, words::Claim};
use history::{Action, Fork, Label};
use std::collections::BTreeSet;

pub(super) type Ways = u64;

pub(super) struct Arm {
    pub word: Word,
    pub body: Option<Site>,
}

pub(super) struct Branches {
    earlier: Earlier,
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
}

pub(super) enum Stage {
    Repeat(Box<Repeat>),
    Jump(Site),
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
        // The loop already supplies control at a dispatch. Only
        // the true arm can feed the return at the body brace.
        dispatch: bool,
        fork: Fork,
        slots: Vec<Slot>,
        arms: Vec<Trail>,
    },
}

impl Trail {
    pub(super) fn departures(&self) -> usize {
        self.stages
            .iter()
            .map(|s| match s {
                Stage::Jump(_) => 1,
                Stage::Split { arms, .. } => arms.iter().map(Self::departures).sum(),
                _ => 0,
            })
            .sum()
    }
    /// A column with a join already presents all the alternatives.
    /// A test with no such column needs a bare fork. Keep it connected
    /// through any intermediate choice on the way to another bare fork.
    fn control(&mut self, plan: &Labels, slot: Slot, incoming: bool) -> usize {
        let mut width = 0;
        for stage in &mut self.stages {
            if let Stage::Repeat(r) = stage {
                if r.start.is_empty() {
                    width = width.max(1);
                }
                for arm in r.parts_mut() {
                    width = width.max(arm.control(plan, slot, incoming));
                }
                continue;
            }
            let Stage::Split {
                fork,
                slots,
                arms,
                dispatch,
            } = stage
            else {
                continue;
            };
            // A tested temporary can end on *both* outgoing legs.
            let spent = plan.tested.get(&fork.extent.bounds()).and_then(|t| t.slot);
            let bare = !*dispatch && slots.iter().all(|&s| Some(s) == spent);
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
    let header = file.keyword(fork.extent.start, fork.test.start, "while");
    let yes = if header.is_some() {
        Claim::LoopBody
    } else {
        Claim::Then
    };
    match a.label {
        Label::Case { pattern, .. } => (Claim::Arm(i + 1), pattern),
        Label::Let { pattern, .. } => (yes, pattern),
        Label::Then => {
            let s = a.body.unwrap();
            (
                yes,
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
            if header.is_some() {
                Claim::LoopExit
            } else {
                Claim::Skip
            },
            header
                .or_else(|| file.keyword(fork.extent.start, fork.test.start, "if"))
                .expect("keyword before test"),
        ),
    }
}
