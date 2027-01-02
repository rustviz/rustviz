//! The support of a single reason for an answer. Some reasons
//! are consequences of actions on *more* rows. A failed edit can
//! even have its witness on a different row from every arrival.
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{KeptBy, Need},
};
use history::{Access, Answer, BorrowKind, Demand, Holder, Interference, Origin, State};

#[derive(Default)]
pub(super) struct Questions<'h>(pub BTreeMap<(Date, Slot), Question<'h>>);

/// Keep the occurrence across a boundary even if the application
/// belongs to an earlier piece. Only the caller can identify two
/// such witnesses or give an earlier action its domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum When {
    Here(Date),
    Before(Row, Id),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Target {
    Name(Slot),
    Literal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Reason {
    pub access: Access,
    pub by: KeptBy,
    pub input: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Support {
    pub need: Need,
    pub witnesses: Vec<Demand>,
}

pub(super) struct Question<'h> {
    pub answers: On<&'h Answer>,
    pub rights: Permissions,
    pub hidden: Option<Slot>,
    pub extension: Option<Interference>,
    pub empty: Ways,
    pub moves: BTreeMap<When, On<Id>>,
    pub targets: BTreeMap<Target, On<Id>>,
    // Subject, occurrence of the conflicting operation. The
    // receipt leads to both the loss and the obstructed issue.
    pub losses: BTreeMap<(Slot, When), On<Id>>,
    pub holders: BTreeMap<Reason, On<Support>>,
    pub several: Ways,
    pub last: BTreeMap<Date, On<Id>>,
}

fn keeper(
    f: &Function,
    h: &History,
    gap: &history::Gap,
    d: Demand,
) -> Result<(Access, KeptBy, Need)> {
    let Action::Borrow { access, .. } = h.events[d.issue].action else {
        bail!("keeper without issue")
    };
    let argument = |k: Id| -> Result<_> {
        let Action::Call { path, .. } = h.events[k].action else {
            bail!("missing call")
        };
        Ok(KeptBy::Call(path.start))
    };
    let access = h.shared.at_cut(access, d.issue, gap.cut);
    let mutable = access.kind == BorrowKind::Mutable;
    let (by, need) = match d.by {
        Holder::Parameter { slot } => (KeptBy::Name(slot), Need::Input),
        Holder::Result => (KeptBy::Result, Need::Input),
        Holder::Lifetime {
            slot,
            argument: None,
            ..
        } => (KeptBy::Name(slot), Need::Lifetime),
        Holder::Lifetime {
            argument: Some((_, call)),
            ..
        } => (argument(call)?, Need::Lifetime),
        Holder::Contribution { build, .. } => {
            let Action::Build { ref shape, .. } = h.events[build].action else {
                bail!("missing construction")
            };
            (KeptBy::Construction(shape.head.start), Need::Enclosed)
        }
        Holder::Named { slot, receipt } => {
            let i = gap
                .active
                .binary_search(&slot)
                .ok()
                .context("keeper out of scope")?;
            let need = if matches!(gap.slots[i].state, State::Moved(_)) {
                Need::Lifetime
            } else if mutable
                && (!f.bindings[slot].ty.is_mutable_reference()
                    || h.shared
                        .references
                        .get(&receipt)
                        .is_none_or(|r| r.origin != Origin::Issue(d.issue)))
            {
                Need::Derived
            } else {
                Need::Address
            };
            (KeptBy::Name(slot), need)
        }
        Holder::Argument { operand, call } => {
            let derived = mutable && (operand != d.issue || h.shared.weakens(operand));
            (
                argument(call)?,
                if derived {
                    Need::Derived
                } else {
                    Need::Address
                },
            )
        }
        Holder::Tested { .. }
        | Holder::Element { .. }
        | Holder::Storage { .. }
        | Holder::Replaced { .. } => {
            bail!("a payment is not a keeper")
        }
    };
    let carried = h
        .shared
        .enclosed
        .values()
        .any(|p| p.by == d.by && p.issues.contains(&d.issue));
    Ok((access, by, if carried { Need::Enclosed } else { need }))
}

impl<'h> Questions<'h> {
    pub fn collect(f: &Function, t: &Table<'h>) -> Result<Self> {
        let mut result = Questions::default();
        let ends = &t.payments.until;
        for (date, c) in t.columns.iter().enumerate() {
            if !matches!(c.position.role, Operation::Question(_)) {
                continue;
            }
            let gaps = c.visits.map(|r, &k| {
                let Local::Question(i) = k else {
                    unreachable!()
                };
                &t.history(r).gaps[i]
            });
            let slots = gaps.partition(|_, &g| g.active.iter().copied().zip(&g.slots))?;
            for (slot, answers) in slots {
                ensure!(
                    answers.ways == gaps.ways,
                    "different scopes at one question"
                );
                let (rights, hidden, extension) = answers
                    .unanimous(|r, a| {
                        Some((
                            a.permissions(t.history(r).shared.caller_bound.contains(&slot)),
                            a.hidden_by,
                            a.interference.as_deref().copied(),
                        ))
                    })
                    .context("different answers for one edit")?;
                let mut q = Question {
                    rights,
                    hidden,
                    extension,
                    empty: answers.supporting(|_, a| a.state == State::Empty),
                    moves: BTreeMap::new(),
                    targets: BTreeMap::new(),
                    losses: BTreeMap::new(),
                    holders: BTreeMap::new(),
                    several: 0,
                    last: BTreeMap::new(),
                    answers,
                };
                for (row, &a) in q.answers.iter() {
                    let h = t.history(row);
                    match a.state {
                        State::Empty => {}
                        State::Moved(k) => {
                            let at = if k < t.arrivals[row.0].first {
                                When::Before(row, k)
                            } else {
                                When::Here(t.date(row, Local::Event(k))?)
                            };
                            q.moves.entry(at).or_default().put(row, k)?;
                        }
                        State::Full(k) if a.invalid.is_some() => {
                            let issue = loss::obstruction(h, k)
                                .context("invalid receipt without a cause")?
                                .issue;
                            let owner = h.shared.loans[&issue].owner;
                            let at = match t.payments.obstacles.get(&(row, k)) {
                                Some(&d) => When::Here(d),
                                None if k < t.arrivals[row.0].first => When::Before(row, k),
                                None => bail!("missing loss payment"),
                            };
                            q.losses.entry((owner, at)).or_default().put(row, k)?;
                        }
                        State::Full(k)
                            if f.bindings[slot].ty.is_reference() && hidden.is_none() =>
                        {
                            let target = match h.shared.references[&k].origin {
                                Origin::Literal => Target::Literal,
                                _ => Target::Name(h.shared.referent(k).context("missing address")?),
                            };
                            q.targets.entry(target).or_default().put(row, k)?;
                        }
                        State::Full(_) => {}
                    }
                    let mut reasons = BTreeMap::new();
                    let mut last = None;
                    let owed = a
                        .demands
                        .iter()
                        .any(|d| h.shared.returned.contains(&d.issue));
                    for &d in &a.demands {
                        let (access, by, need) = keeper(f, h, gaps.get(row).unwrap(), d)?;
                        let support = reasons.entry((access, by)).or_insert_with(|| Support {
                            need,
                            witnesses: vec![],
                        });
                        support.witnesses.push(d);
                        support.need = support.need.max(need);
                        if d.issue != a.demands[0].issue {
                            q.several |= row.bit();
                        }
                        // A storage end need not be the final demand.
                        if owed {
                            continue;
                        }
                        let end = ends[row.0][&d.issue];
                        let when = h.shared.ends[end].demand(&h.turns);
                        if last.is_none_or(|(prior, _)| prior < when) {
                            last = Some((when, end));
                        }
                    }
                    if let Some((_, id)) = last {
                        let local = match h.shared.ends[id].requirement() {
                            history::Requirement::Use(i) => Local::Event(i),
                            history::Requirement::Caller => {
                                bail!("local date on a return lifetime")
                            }
                            history::Requirement::Entrance { turn } => Local::Entrance(turn),
                        };
                        q.last
                            .entry(t.date(row, local)?)
                            .or_default()
                            .put(row, id)?;
                    }
                    for ((access, by), s) in reasons {
                        let reason = Reason {
                            access,
                            by,
                            input: s.need == Need::Input,
                        };
                        q.holders.entry(reason).or_default().put(row, s)?;
                    }
                }
                result.0.insert((date, slot), q);
            }
        }
        Ok(result)
    }
}

pub(super) type Clause = incidence::Group<Access, (KeptBy, Need)>;

impl Question<'_> {
    /// Read demands as conjunctions only on equal domains, in
    /// declaration and call order within each access mode.
    pub fn clauses(&self) -> Vec<Clause> {
        self.on(self.answers.ways)
    }

    pub fn on(&self, rows: Ways) -> Vec<Clause> {
        conjoin(self.holders.iter().filter_map(|(key, reasons)| {
            let strength = reasons
                .iter()
                .filter(|(r, _)| r.bit() & rows != 0)
                .map(|(_, s)| s.need)
                .max()?;
            Some((key.access, reasons.ways & rows, (key.by, strength)))
        }))
    }
}
