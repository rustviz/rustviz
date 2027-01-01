//! Check a continuous restriction separately from membership in a
//! lifetime. Work back from the latest possible uses. At the end of
//! the sweep, keep the one component containing actual generation.
use super::*;
use chains::{Coverage, Need, Sources};
use family::{operation, When};
use history::{Action::*, Requirement};

#[derive(Default)]
struct Reasons {
    per_issue: BTreeMap<Id, Vec<Need>>,
    arguments: BTreeMap<Id, Waiting>,
    held: Held,
}

impl Reasons {
    fn charge(&mut self, issue: Id, by: Holder, from: Id, until: When) {
        self.per_issue.entry(issue).or_default().push(Need {
            from,
            until,
            demand: Demand { issue, by },
        });
    }

    fn holder(s: &Sources, id: Id, slot: Slot, issue: Id) -> Holder {
        let mut receipt = None;
        if let Some(r) = s.references.get(&id) {
            if s.obligations(r).contains(&issue) {
                return Holder::Named { slot, receipt: id };
            }
            receipt = Some(id);
        }
        Holder::Lifetime {
            slot,
            receipt,
            argument: None,
        }
    }

    // Only an address actually supplied can justify a delivery
    // arrow. The reverse inclusion relation independently gives
    // every issue whose lifetime is required by a slot or operand.
    fn names(
        &mut self,
        b: &Basis<'_>,
        s: &Sources,
        later: &family::Later,
        all: &family::Ancestors,
        future: &family::Future,
    ) -> Result<()> {
        for (slot, changes) in s.changes.iter().enumerate() {
            if all[slot].is_empty() {
                continue;
            }
            if slot < b.f.parameters {
                let boundary = s
                    .retired
                    .get(&slot)
                    .and_then(|v| v.first())
                    .copied()
                    .or_else(|| b.part.to.map(|_| b.events.len()))
                    .context("loan into input without return")?;
                for &issue in &all[slot] {
                    self.charge(
                        issue,
                        Holder::Parameter { slot },
                        issue,
                        operation(boundary),
                    );
                }
            }
            for &(id, state) in changes {
                if matches!(state, State::Moved(_)) {
                    continue;
                }
                if let Write {
                    input: Input::From(source),
                    ..
                } = b.events[id].action
                {
                    let mut owed = BTreeSet::new();
                    match b.events[source].action {
                        Borrow {
                            source: place,
                            access,
                            ..
                        } => {
                            owed.insert(source);
                            if access.through {
                                owed.extend(&all[place.slot])
                            }
                        }
                        Read { source: place, .. } => owed.extend(&all[place.slot]),
                        _ => bail!("wrong pending address"),
                    }
                    ensure!(
                        owed.is_subset(&all[slot]),
                        "missing inclusion for an installation"
                    );
                    for issue in owed {
                        self.charge(
                            issue,
                            Self::holder(s, id, slot, issue),
                            source,
                            operation(id),
                        );
                    }
                }
                let last = s
                    .last
                    .get(&id)
                    .map(|&k| operation(k))
                    .into_iter()
                    .chain(later.get(&id).map(|e| e.at))
                    .chain(future.get(&id).map(|_| operation(b.events.len())))
                    .max();
                if let Some(at) = last {
                    for &issue in &all[slot] {
                        self.charge(issue, Self::holder(s, id, slot, issue), id, at);
                    }
                }
            }
        }
        Ok(())
    }

    fn inputs(
        &mut self,
        b: &Basis<'_>,
        s: &Sources,
        turns: &[history::Turn],
        all: &family::Ancestors,
    ) -> Result<()> {
        for (call, e) in b.events.iter().enumerate() {
            let Call { args, format, .. } = &e.action else {
                continue;
            };
            for arg in args {
                let Input::From(operand) = *arg else { continue };
                ensure!(operand < call, "argument position");
                let (source, receipt, address) = match b.events[operand].action {
                    Borrow {
                        source, receipt, ..
                    } => (source, receipt, true),
                    Read {
                        source,
                        receipt,
                        mode: Mode::Move | Mode::Copy | Mode::Share,
                    } => (source, receipt, false),
                    _ => continue,
                };
                let inner = match s.references.get(&receipt).map(|r| r.origin) {
                    Some(Origin::Issue(i)) => Some(i),
                    _ => None,
                };
                let mut required = all[source.slot].clone();
                if address {
                    required.insert(operand);
                }
                if required.is_empty() {
                    ensure!(!address && inner.is_none(), "untracked reference argument");
                    continue;
                }
                let after = call - 1;
                ensure!(
                    operand < after && matches!(b.events[after].action,Complete{call:k} if k==call),
                    "missing call completion"
                );
                ensure!(
                    !turns.iter().any(|t| operand < t.start && t.start <= after),
                    "address held across a choice"
                );
                let first = if address { Some(operand) } else { inner };
                let through = if address && format.is_some() {
                    inner
                } else {
                    None
                };
                if let Some(issue) = first {
                    ensure!(
                        self.arguments
                            .insert(
                                operand,
                                Waiting {
                                    issue,
                                    call,
                                    through
                                }
                            )
                            .is_none(),
                        "repeated argument"
                    );
                }
                let actual = first
                    .into_iter()
                    .chain(through)
                    .flat_map(|head| s.paths[&head].iter().copied())
                    .collect::<BTreeSet<_>>();
                ensure!(actual.is_subset(&required), "unrelated argument supplier");
                for issue in required {
                    let by = if actual.contains(&issue) {
                        self.held
                            .entry((call, issue))
                            .or_default()
                            .push((operand, source.token));
                        Holder::Argument { operand, call }
                    } else {
                        Holder::Lifetime {
                            slot: source.slot,
                            receipt: Some(receipt),
                            argument: Some((operand, call)),
                        }
                    };
                    self.charge(issue, by, operand, operation(after));
                }
            }
        }
        Ok(())
    }
}

type EndPoint = (When, Id, Holder);

struct Run {
    start: Id,
    right: EndPoint,
}

struct Checked {
    ends: Vec<LoanEnd>,
    keepers: Vec<Need>,
    through: BTreeMap<(Id, Holder), When>,
}

impl Checked {
    fn sweep(&mut self, issue: Id, mut needs: Vec<Need>, resume: Option<Id>) -> Result<EndPoint> {
        let mut runs = Vec::<Run>::new();
        needs.sort_by_key(|n| std::cmp::Reverse(n.from));
        // The stack contains disjoint runs of later requirements.
        // Attaching to their left ends cannot uncover an earlier
        // hole. Retain the far end available through each keeper.
        for n in &needs {
            let mut right = (n.until, n.from, n.demand.by);
            ensure!(operation(n.from) < n.until, "backwards lifetime");
            while runs.last().is_some_and(|r| operation(r.start) <= right.0) {
                right = right.max(runs.pop().context("missing continuation")?.right);
            }
            let date = self.through.entry((issue, n.demand.by)).or_insert(right.0);
            *date = (*date).max(right.0);
            runs.push(Run {
                start: n.from,
                right,
            });
        }
        let run = runs
            .iter()
            .find(|r| match resume {
                // Each span is open at its definition. To be a
                // continuation, demand must straddle the initial cut.
                Some(first) => r.start < first && r.right.0 .0 >= first,
                None => r.start <= issue && operation(issue) < r.right.0,
            })
            .context("issue with no connected demand")?;
        for mut n in needs {
            if operation(n.from) >= run.right.0
                || n.until <= operation(issue)
                || resume.is_some_and(|k| n.until.0 < k)
            {
                continue;
            }
            ensure!(n.until <= run.right.0, "partial lifetime overlap");
            n.from = n.from.max(issue);
            self.keepers.push(n);
        }
        Ok(run.right)
    }
}

impl Basis<'_> {
    pub(super) fn coverage(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        later: &family::Later,
        all: &family::Ancestors,
        future: &family::Future,
        parent: Option<&Facts<'_>>,
    ) -> Result<Coverage> {
        let mut reasons = Reasons::default();
        reasons.names(self, s, later, all, future)?;
        reasons.inputs(self, s, turns, all)?;
        let Reasons {
            per_issue,
            arguments,
            held,
        } = reasons;
        ensure!(per_issue.keys().eq(s.loans.keys()), "missing final demand");
        let spans = edits::spans(&per_issue);
        let actual = self.through_use(s, &arguments, later)?;
        let mut checked = Checked {
            ends: vec![],
            keepers: vec![],
            through: BTreeMap::new(),
        };
        for (issue, needs) in per_issue {
            let slot = s.loans[&issue].owner;
            let resume = parent
                .filter(|p| p.shared.suspended.contains_key(&issue))
                .map(|_| self.part.first);
            let (when, _, by) = checked.sweep(issue, needs, resume)?;
            let last = if when == operation(self.events.len()) {
                ensure!(self.part.to.is_some(), "demand after return");
                Requirement::Across { cut: when.0 }
            } else if when.1 == usize::MAX {
                Requirement::Use(when.0)
            } else {
                let turn = turns
                    .iter()
                    .position(|t| (t.start, t.fork.test.end) == when)
                    .context("missing dispatch")?;
                Requirement::Entrance { turn }
            };
            // Find the next definition on this word, even when
            // the old value was moved through another name.
            let next = s.changes[slot].iter().find_map(|&(id, state)| {
                (s.references.contains_key(&id)
                    && matches!(state, State::Full(_))
                    && issue < id
                    && operation(id) <= when)
                    .then_some(id)
            });
            // The same slot can open again on a later iteration.
            let death = s
                .retired
                .get(&slot)
                .into_iter()
                .flatten()
                .copied()
                .find(|&k| issue < k && operation(k) < when);
            let end = if let Some(at) = death.filter(|&k| next.is_none_or(|n| k < n)) {
                LoanEnd::used(issue, at, Holder::Storage { slot, last })
            } else if let Some(at) = next {
                LoanEnd::used(issue, at, Holder::Replaced { slot, last })
            } else if let Requirement::Entrance { turn } = last {
                let mut departed = vec![];
                for n in checked
                    .keepers
                    .iter()
                    .rev()
                    .take_while(|n| n.demand.issue == issue)
                {
                    if n.until != when {
                        continue;
                    }
                    let (slot, receipt) = match n.demand.by {
                        Holder::Named { slot, receipt } => (slot, Some(receipt)),
                        Holder::Lifetime {
                            slot,
                            receipt,
                            argument: None,
                        } => (slot, receipt),
                        _ => bail!("unnamed end at dispatch"),
                    };
                    let start = receipt.unwrap_or(s.changes[slot][0].0);
                    let edge = later.get(&start).context("no continuation at dispatch")?;
                    ensure!(edge.turn == turn, "wrong final dispatch");
                    departed.push(edge.departure(slot, receipt));
                }
                departed.sort_by_key(|d| d.slot);
                ensure!(!departed.is_empty(), "entry without readers");
                LoanEnd {
                    issue,
                    point: history::End::Entry { turn, departed },
                }
            } else {
                LoanEnd::used(issue, when.0, by)
            };
            checked.ends.push(end);
        }
        let Checked {
            mut ends,
            mut keepers,
            through,
        } = checked;
        // An independently traced chain of actual deliveries cannot
        // outrun this date. Additional obligations can extend it.
        for n in &keepers {
            let d = n.demand;
            if !matches!(d.by, Holder::Lifetime { .. } | Holder::Parameter { .. }) {
                let last = actual.get(&d.by).context("unknown actual keeper")?;
                ensure!(
                    *last <= through[&(d.issue, d.by)],
                    "lost a descendant's use"
                );
            }
        }
        // Further lifetime requirements must not restrict another
        // installation of the pointer. Keep their unclipped dates
        // for the object, its ancestors and the extra-use test.
        let stops = ends
            .iter()
            .map(|e| (e.issue, e.at(turns)))
            .collect::<BTreeMap<_, _>>();
        keepers.retain_mut(|n| {
            n.until = n.until.min(stops[&n.demand.issue]);
            operation(n.from) < n.until
        });
        ends.sort_by_key(|e| (e.at(turns), e.issue));
        keepers.sort_by_key(|n| (n.demand.by, std::cmp::Reverse(n.demand.issue)));
        Ok(Coverage {
            spans,
            arguments,
            held,
            ends,
            keepers,
            through,
        })
    }
}
