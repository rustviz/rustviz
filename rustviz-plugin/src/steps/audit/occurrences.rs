//! Recover the support of a cited action without using the
//! painter's table, the support of an effect or the choice of
//! example. Compare positions within a visit, never across visits.
use super::*;
use crate::steps::{
    history::{Action, Mode, Position},
    words::{Act, Alternative, BorrowKind, Change, Extension, Other, Relative},
};

type Point = (Id, usize);

// The local proof accounts for the selected place and operation.
// For incidence count the source operation, including visits where
// this very action caused no loss.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Operation {
    Move,
    Read,
    Store,
    Shared,
    Borrow,
    Reserve,
    Activate,
    Close,
}

#[derive(Default)]
pub(super) struct Occurrences {
    // A read and a write can concern the same written place.
    // Different actions on a single row must stay distinct.
    actions: BTreeMap<((usize, usize), Operation), Vec<(usize, Point)>>,
    gaps: BTreeMap<Position, BTreeMap<usize, Point>>,
}

impl Occurrences {
    // A read that can prevent extending an exclusive loan.
    // The occurrence and its explanation must name the same
    // operand. An implicit read belongs to the update instead.
    pub fn read(action: &Action) -> Option<(crate::steps::written::Place, Id)> {
        match action {
            Action::Read {
                source,
                receipt,
                mode,
                ..
            } => match mode {
                Mode::Copy | Mode::Share | Mode::Discriminant => Some((*source, *receipt)),
                Mode::Update | Mode::Move => None,
            },
            Action::Load {
                source,
                receipt,
                implicit: false,
                ..
            } => Some((*source, *receipt)),
            _ => None,
        }
    }

    pub fn collect(file: &Listing, all: &[Facts<'_>]) -> Result<Self> {
        let mut result = Self::default();
        for (v, h) in all.iter().enumerate() {
            for gap in &h.gaps {
                result
                    .gaps
                    .entry(gap.key())
                    .or_default()
                    .insert(v, (gap.cut, gap.byte(&file.lines)));
            }
            for (i, event) in h.events.iter().enumerate() {
                let (site, what) = match event.action {
                    Action::Read {
                        source,
                        mode: Mode::Move,
                        ..
                    } => (source.token, Operation::Move),
                    Action::Read { .. } | Action::Load { .. } => {
                        let Some((source, _)) = Self::read(&event.action) else {
                            continue;
                        };
                        (source.token, Operation::Read)
                    }
                    Action::WriteField { target, .. }
                    | Action::Store { target, .. }
                    | Action::Write { target, .. } => (target.token, Operation::Store),
                    Action::Borrow { source, access, .. } => (
                        source.token,
                        match access.kind {
                            BorrowKind::Shared => Operation::Shared,
                            BorrowKind::Mutable => Operation::Borrow,
                            BorrowKind::Reserved => Operation::Reserve,
                        },
                    ),
                    Action::Complete { call } => {
                        let Action::Call { path, .. } = h.events[call].action else {
                            bail!("missing call")
                        };
                        (path, Operation::Activate)
                    }
                    _ => continue,
                };
                let site = event.action.receiver().unwrap_or(site);
                result
                    .actions
                    .entry((site.bounds(), what))
                    .or_default()
                    .push((v, (i, usize::MAX)));
            }
            for c in &h.closes {
                let at = file.final_token(c.block).start;
                result
                    .actions
                    .entry(((at, c.block.end), Operation::Close))
                    .or_default()
                    .push((v, (c.cut, at)));
            }
        }
        Ok(result)
    }

    /// The last unsupplied loss identifies a token. Count *every*
    /// visit containing that move, including arrivals with a later
    /// assignment. Check the event census against the enclosing arms.
    pub fn moved(
        &self,
        token: Site,
        n: usize,
        forks: &BTreeMap<usize, marks::Fork>,
    ) -> Result<u64> {
        let hits = self
            .actions
            .get(&(token.bounds(), Operation::Move))
            .context("missing move")?;
        let actual = hits.iter().fold(0, |mask, (i, _)| mask | (1 << i));
        ensure!(
            actual != 0 && actual == domain(token.start, n, forks),
            "wrong visits for a move"
        );
        Ok(actual)
    }

    /// The local contract proves the name, meaning and date. The
    /// action at that token is the same operation on every visit
    /// containing it. A replacement names the installation even
    /// when there is a drop immediately before it.
    pub fn cite(
        &self,
        owner: &crate::steps::written::Binding,
        through: bool,
        change: Change,
        site: Site,
        line: usize,
        gap: Option<Position>,
    ) -> Result<Act> {
        let operation = match &change {
            Change::Formatting(_) | Change::SharedBorrow(_) => Operation::Shared,
            Change::Activation { .. } => Operation::Activate,
            Change::Update(_) | Change::Assignment(_) => Operation::Store,
            Change::Borrow(_) => Operation::Borrow,
            Change::Reservation(_) => Operation::Reserve,
            Change::Read(_) => Operation::Read,
            Change::Move(_) => Operation::Move,
            Change::End => Operation::Close,
        };
        let hits = self
            .actions
            .get(&(site.bounds(), operation))
            .context("absent action")?;
        let mut visits = 0;
        let mut order = None;
        for &(v, point) in hits {
            visits |= 1u64 << v;
            let relation = if let Some(key) = gap {
                let Some(cut) = self.gaps[&key].get(&v) else {
                    continue;
                };
                if point < *cut {
                    Relative::Before
                } else {
                    Relative::After
                }
            } else {
                Relative::Before
            };
            ensure!(
                *order.get_or_insert(relation) == relation,
                "action on both sides of a break"
            );
        }
        Ok(Act {
            owner: owner.label.clone(),
            declaration: owner.token.start,
            through,
            change,
            site: site.start,
            line,
            visits,
            order: order.unwrap_or(Relative::Apart),
        })
    }
}

/// A single written fork must separate a disjoint act from this
/// proposed operation. Identify it by the checked partitions of
/// the words, without relying on a parent or an order of forks.
pub(super) fn scope(e: &Extension, forks: &BTreeMap<usize, marks::Fork>) -> Result<Option<Other>> {
    ensure!(
        e.issue.order == Relative::Before && e.witnesses != 0 && e.witnesses & !e.issue.visits == 0,
        "missing extended issue"
    );
    let Some(act) = &e.conflict else {
        ensure!(e.witnesses & !e.arrivals == 0, "unvisited edit");
        return Ok(None);
    };
    ensure!(e.witnesses & !act.visits == 0, "missing conflicting action");
    if act.order != Relative::Apart {
        return Ok(None);
    }
    let mut result = None;
    for fork in forks.values() {
        let arm = |visits| fork.choices.iter().position(|w| visits & !w == 0);
        if let (Some(i), Some(j)) = (arm(e.arrivals), arm(act.visits)) {
            if i == j {
                continue;
            }
            let kind = if matches!(fork.syntax.arms[j].label, history::Label::Case { .. }) {
                Alternative::Arm
            } else {
                Alternative::Branch
            };
            ensure!(
                result
                    .replace(Other {
                        kind,
                        entrances: fork.choices[j]
                    })
                    .is_none(),
                "two separating choices"
            );
        }
    }
    ensure!(result.is_some(), "no other arm");
    Ok(result)
}

// Independently, a written action must run on all and only the
// visits entering its containing arms. A disjunction can cover a
// whole question even when each of its alternatives is conditional.
fn domain(site: usize, n: usize, forks: &BTreeMap<usize, marks::Fork>) -> u64 {
    let mut expected = u64::MAX >> (64 - n);
    for fork in forks.values() {
        for (arm, mask) in fork.syntax.arms.iter().zip(&fork.choices) {
            let pattern = match arm.label {
                history::Label::Case { pattern, .. } | history::Label::Let { pattern, .. } => {
                    Some(pattern)
                }
                _ => None,
            };
            if arm
                .body
                .into_iter()
                .chain(pattern)
                .any(|b| (b.start..b.end).contains(&site))
            {
                expected &= *mask;
            }
        }
    }
    expected
}

pub(super) fn verify(
    act: &Act,
    arrivals: u64,
    n: usize,
    forks: &BTreeMap<usize, marks::Fork>,
) -> Result<()> {
    let expected = domain(act.site, n, forks);
    ensure!(
        act.visits == expected && expected != 0,
        "wrong witnesses for an action"
    );
    ensure!(
        (expected & arrivals == 0) == (act.order == Relative::Apart),
        "wrong relation to an action"
    );
    Ok(())
}
