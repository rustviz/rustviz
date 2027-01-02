//! Recover the support of a cited action without using the
//! painter's table, the support of an effect or the choice of
//! example. Compare positions within a visit, never across visits.
use super::*;
use crate::steps::{
    history::{Action, Mode, Position},
    words::{Act, Alternative, BorrowKind, Change, Extension, Other, Relative},
};

type Point = (Id, usize);

#[derive(Default)]
pub(super) struct Occurrences {
    // A read and a write can concern the same written place.
    // Different actions on a single row must stay distinct.
    // Independent written ranges visited by each piece. A body
    // read cannot be paid on a skipped turn or beyond a jump.
    ranges: Vec<(usize, usize, u64)>,
    // The entry to each compiler word and the entry it supplies.
    routes: Vec<(usize, Option<usize>)>,
    prefixes: BTreeMap<((usize, usize), Change), u64>,
    actions: BTreeMap<((usize, usize), Change), Vec<(usize, Point)>>,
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
            } => match mode {
                Mode::Copy | Mode::Share | Mode::Discriminant => Some((*source, *receipt)),
                Mode::Update | Mode::Move | Mode::Field(_) => None,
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

    pub fn collect(file: &Listing, f: &Function, all: &[Facts<'_>]) -> Result<Self> {
        let mut result = Self::default();
        for (v, h) in all.iter().enumerate() {
            let bit = 1 << v;
            result.routes.push((h.entry, h.to));
            if let Some(s) = &f.iteration {
                if h.entry == 0 {
                    result.ranges.push((0, s.statement.start, bit));
                } else {
                    let enters = if let Some(test) = s.test {
                        let active = h
                            .turns
                            .iter()
                            .find(|t| t.fork.test == test)
                            .context("no loop dispatch")?;
                        result.ranges.push((test.start, test.end, bit));
                        active.arm == 0
                    } else {
                        true
                    };
                    if enters {
                        let end = h.departure.map_or(s.body.end, |d| d.site.end);
                        result.ranges.push((s.body.start, end, bit));
                    }
                    if h.to.is_none() {
                        result.ranges.push((s.expression.end, usize::MAX, bit));
                    }
                }
            } else {
                result.ranges.push((0, usize::MAX, bit));
            }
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
                    } => (source.token, Change::Move),
                    Action::Read { .. } | Action::Load { .. } => {
                        let Some((source, _)) = Self::read(&event.action) else {
                            continue;
                        };
                        (source.token, Change::Read)
                    }
                    Action::Store { target, .. } | Action::Write { target, .. } => {
                        (target.token, Change::Assignment)
                    }
                    Action::Borrow { source, access, .. } => (
                        source.token,
                        match access.kind {
                            BorrowKind::Shared => Change::SharedBorrow,
                            BorrowKind::Mutable => Change::Borrow,
                            BorrowKind::Reserved => Change::Reservation,
                        },
                    ),
                    Action::Complete { call } => {
                        let Action::Call { path, .. } = h.events[call].action else {
                            bail!("missing call")
                        };
                        (path, Change::Activation(None))
                    }
                    _ => continue,
                };
                if i < h.first {
                    *result.prefixes.entry((site.bounds(), what)).or_default() |= bit;
                    continue;
                }
                result
                    .actions
                    .entry((site.bounds(), what))
                    .or_default()
                    .push((v, (i, usize::MAX)));
            }
            for end in &h.earlier {
                *result
                    .prefixes
                    .entry((end.token.bounds(), Change::End))
                    .or_default() |= bit;
            }
            for end in &h.leaving {
                result
                    .actions
                    .entry((end.token.bounds(), Change::End))
                    .or_default()
                    .push((v, (end.cut, end.token.start)));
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
            .get(&(token.bounds(), Change::Move))
            .context("missing move")?;
        let actual = hits.iter().fold(0, |mask, (i, _)| mask | (1 << i));
        ensure!(
            actual != 0 && actual == self.domain(token.start, n, forks),
            "wrong visits for a move"
        );
        Ok(actual)
    }

    /// Could the current receipt have been reached without a
    /// cited move? Search the incoming edges, stopping at any
    /// word that pays such a move. Only a path to entry counts.
    pub fn before_installation(
        &self,
        sites: &BTreeSet<(usize, usize)>,
        carries: bool,
        row: usize,
        installed: Id,
    ) -> bool {
        let mut stopped = 0u64;
        for &site in sites {
            if let Some(hits) = self.actions.get(&(site, Change::Move)) {
                for &(v, (k, _)) in hits {
                    if v == row && k < installed {
                        return true;
                    }
                    stopped |= 1 << v;
                }
            }
        }
        if !carries {
            return false;
        }
        let mut pending = vec![self.routes[row].0];
        let mut seen = BTreeSet::new();
        while let Some(target) = pending.pop() {
            if target == 0 {
                return false;
            }
            if !seen.insert(target) {
                continue;
            }
            for (i, &(from, to)) in self.routes.iter().enumerate() {
                if to == Some(target) && stopped & (1 << i) == 0 {
                    pending.push(from);
                }
            }
        }
        true
    }

    // A prefix may repeat an occurrence, but every contributor
    // must owe it on a paid path to the header. Use the actual
    // destination of that path to exclude exits.
    fn incoming(&self, site: (usize, usize), change: Change) -> Result<(u64, Relative)> {
        let key = (site, change);
        let support = self
            .prefixes
            .get(&key)
            .context("unwitnessed earlier action")?;
        let hits = self.actions.get(&key).context("no paid action")?;
        let mut origin = None;
        for &(v, _) in hits {
            let (entry, to) = self.routes[v];
            if to.is_some() {
                let from = if entry == 0 {
                    Relative::Prelude
                } else {
                    Relative::Earlier
                };
                ensure!(*origin.get_or_insert(from) == from, "ambiguous prefix");
            }
        }
        Ok((*support, origin.context("only on an exit")?))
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
        prior: bool,
    ) -> Result<Act> {
        let operation = match &change {
            Change::Formatting => Change::SharedBorrow,
            Change::Activation(_) => Change::Activation(None),
            Change::Update => Change::Assignment,
            other => other.clone(),
        };
        if prior {
            let (visits, order) = self.incoming(site.bounds(), operation)?;
            return Ok(Act {
                owner: owner.label.clone(),
                declaration: owner.token.start,
                through,
                change,
                site: site.bounds(),
                line,
                visits,
                order,
            });
        }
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
            site: site.bounds(),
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
        (e.issue.order == Relative::Before) == e.loop_at.is_none()
            && e.witnesses != 0
            && e.witnesses & !e.issue.visits == 0,
        "missing extended issue"
    );
    let Some(act) = &e.conflict else {
        ensure!(e.witnesses & !e.arrivals == 0, "unvisited edit");
        return Ok(None);
    };
    ensure!(e.witnesses & !act.visits == 0, "missing conflicting action");
    if e.loop_at.is_some() || act.order != Relative::Apart {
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
impl Occurrences {
    fn domain(&self, site: usize, n: usize, forks: &BTreeMap<usize, marks::Fork>) -> u64 {
        let mut expected = self
            .ranges
            .iter()
            .filter(|&&(a, b, _)| a <= site && site < b)
            .fold(0, |bits, &(_, _, bit)| bits | bit);
        debug_assert_eq!(expected & (u64::MAX >> (64 - n)), expected);
        for fork in forks.values() {
            for (arm, mask) in fork.syntax.arms.iter().zip(&fork.choices) {
                if arm.body.is_some_and(|b| (b.start..b.end).contains(&site)) {
                    expected &= *mask;
                }
            }
        }
        expected
    }
}

pub(super) fn verify(
    occurrences: &Occurrences,
    act: &Act,
    arrivals: u64,
    n: usize,
    forks: &BTreeMap<usize, marks::Fork>,
) -> Result<()> {
    let expected = if act.order.inherited() {
        let kind = match &act.change {
            Change::Activation(_) => Change::Activation(None),
            Change::Formatting => Change::SharedBorrow,
            Change::Update => Change::Assignment,
            k => k.clone(),
        };
        let (on, relation) = occurrences.incoming(act.site, kind)?;
        ensure!(act.order == relation, "wrong earlier visit");
        on
    } else {
        occurrences.domain(act.site.0, n, forks)
    };
    ensure!(
        act.visits == expected && expected != 0,
        "wrong witnesses for an action"
    );
    ensure!(
        act.order.inherited() || (expected & arrivals == 0) == (act.order == Relative::Apart),
        "wrong relation to an action"
    );
    Ok(())
}

#[test]
fn a_paid_action_on_an_exit_cannot_explain_an_earlier_loss() {
    let mut o = Occurrences::default();
    o.routes = vec![(0, Some(1)), (1, Some(2)), (1, None)];
    let key = ((42, 49), Change::Read);
    o.prefixes.insert(key.clone(), 2);
    // Same start, but one is the operand of the other.
    o.actions
        .insert(((42, 44), Change::Read), vec![(1, (1, 44))]);
    o.actions
        .insert(((42, 49), Change::Move), vec![(1, (2, 49))]);
    let prior = |o: &Occurrences| o.incoming((42, 49), Change::Read);
    assert!(prior(&o).is_err());
    o.actions.insert(key.clone(), vec![(2, (1, 49))]);
    assert!(prior(&o).is_err());
    o.actions.insert(key.clone(), vec![(0, (1, 49))]);
    assert_eq!(prior(&o).unwrap(), (2, Relative::Prelude));
    o.actions.insert(key, vec![(1, (1, 49))]);
    assert_eq!(prior(&o).unwrap(), (2, Relative::Earlier));
}
