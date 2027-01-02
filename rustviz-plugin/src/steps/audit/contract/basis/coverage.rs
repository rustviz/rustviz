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
    ) -> Result<()> {
        for (slot, changes) in s.changes.iter().enumerate() {
            if all[slot].is_empty() {
                continue;
            }
            if slot < b.f.parameters {
                let &boundary = s
                    .retired
                    .get(&slot)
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
                    let (start, owed) = if elements::copy(b.f, b.events, id)?.is_some() {
                        (source, BTreeMap::new())
                    } else {
                        Self::pending(b, s, all, source)?
                    };
                    ensure!(
                        owed.keys().all(|k| all[slot].contains(k)),
                        "missing inclusion for an installation"
                    );
                    for issue in owed.into_keys() {
                        self.charge(
                            issue,
                            Self::holder(s, id, slot, issue),
                            start,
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

    // A definition by a reference call follows its completion
    // marker. Its input lifetimes pass through that same marker.
    // Independently index possible sources by the issue they owe.
    fn pending(
        b: &Basis<'_>,
        s: &Sources,
        all: &family::Ancestors,
        value: Id,
    ) -> Result<(Id, BTreeMap<Id, (Slot, Id)>)> {
        let mut due = BTreeMap::new();
        let mut add = |k: Id| -> Result<()> {
            let (p, r) = match b.events[k].action {
                Borrow {
                    source, receipt, ..
                } => {
                    due.insert(k, (source.slot, receipt));
                    (source, receipt)
                }
                Read {
                    source, receipt, ..
                } => (source, receipt),
                _ => bail!("unknown contributor"),
            };
            for &i in all.get(p.slot).into_iter().flatten() {
                due.entry(i).or_insert((p.slot, r));
            }
            Ok(())
        };
        let mut start = value;
        if let Some(operands) = s.contributing.get(&value) {
            for &k in operands {
                add(k)?;
            }
            if !due.is_empty() {
                start = value.checked_sub(1).context("missing return boundary")?;
                ensure!(
                    matches!(b.events[start].action, Complete {call} if call == value),
                    "missing return boundary"
                );
            }
        } else {
            add(value)?;
        }
        Ok((start, due))
    }

    fn inputs(
        &mut self,
        b: &Basis<'_>,
        s: &Sources,
        turns: &[history::Turn],
        all: &family::Ancestors,
    ) -> Result<()> {
        for (call, e) in b.events.iter().enumerate() {
            if let Some((k, _)) = elements::copy(b.f, b.events, call)? {
                ensure!(s.results.contains_key(&k), "unproved element result");
                let (start, required) = Self::pending(b, s, all, k)?;
                for issue in required.into_keys() {
                    self.charge(issue, Holder::Element { call: k }, start, operation(call));
                }
            }
            let Call {
                args,
                format,
                views,
                ..
            } = &e.action
            else {
                continue;
            };
            for (position, arg) in args.iter().enumerate() {
                let Input::From(operand) = *arg.address(b.events) else {
                    continue;
                };
                ensure!(operand < call, "argument position");
                let (token, issues) = match b.events[operand].action {
                    Borrow {
                        source, receipt, ..
                    } => {
                        let mut issues = vec![operand];
                        if format.is_some()
                            || matches!(views.get(&position), Some(history::View::Pointer))
                        {
                            if let Some(r) = s.references.get(&receipt) {
                                issues.extend_from_slice(chains::heads(&s.results, &r.origin)?);
                            }
                        }
                        (source.token, issues)
                    }
                    Read {
                        source,
                        receipt,
                        mode: Mode::Move | Mode::Copy | Mode::Share,
                    } => {
                        let Some(r) = s.references.get(&receipt) else {
                            continue;
                        };
                        (source.token, chains::heads(&s.results, &r.origin)?.to_vec())
                    }
                    Call { path, .. } if s.results.contains_key(&operand) => {
                        (path, s.results[&operand].clone())
                    }
                    _ => continue,
                };
                let (start, required) = Self::pending(b, s, all, operand)?;
                if required.is_empty() {
                    ensure!(issues.is_empty(), "untracked reference argument");
                    continue;
                }
                let after = b.completion(call).context("missing call completion")?;
                ensure!(
                    operand < after && matches!(b.events[after].action,Complete{call:k} if k==call),
                    "missing call completion"
                );
                // On this visit the argument belongs to the
                // surrounding call, beyond every intervening arm.
                // The sweep below holds it across the whole interval.
                ensure!(
                    turns
                        .iter()
                        .filter(|t| operand < t.start && t.start <= after)
                        .all(|t| t.end <= after),
                    "call in only one arm after saving an address"
                );
                let actual = issues
                    .iter()
                    .flat_map(|head| s.paths[head].iter().copied())
                    .collect::<BTreeSet<_>>();
                ensure!(
                    actual.iter().all(|k| required.contains_key(k)),
                    "unrelated argument supplier"
                );
                if !issues.is_empty() {
                    ensure!(
                        self.arguments
                            .insert(operand, Waiting { issues, call })
                            .is_none(),
                        "repeated argument"
                    );
                }
                for (issue, (slot, receipt)) in required {
                    let by = if actual.contains(&issue) {
                        self.held
                            .entry((call, issue))
                            .or_default()
                            .push((operand, token));
                        Holder::Argument { operand, call }
                    } else {
                        Holder::Lifetime {
                            slot,
                            receipt: Some(receipt),
                            argument: Some((operand, call)),
                        }
                    };
                    self.charge(issue, by, start, operation(after));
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
    fn sweep(&mut self, issue: Id, mut needs: Vec<Need>) -> Result<EndPoint> {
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
            // A still earlier receipt can bridge the gap after this
            // one. Only the completed component dates the issue.
            runs.push(Run {
                start: n.from,
                right,
            });
        }
        let run = runs
            .iter()
            .find(|r| r.start <= issue && operation(issue) < r.right.0)
            .context("issue with no connected demand")?;
        for mut n in needs {
            if operation(n.from) >= run.right.0 || n.until <= operation(issue) {
                continue;
            }
            ensure!(n.until <= run.right.0, "partial lifetime overlap");
            n.from = n.from.max(issue);
            // An earlier interval can still lengthen this component
            // (a list accepting a result after it was installed).
            self.through.insert((issue, n.demand.by), run.right.0);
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
        positions: &BTreeMap<Id, history::Held>,
        recipients: &BTreeMap<Id, Option<Id>>,
    ) -> Result<Coverage> {
        let mut reasons = Reasons::default();
        reasons.names(self, s, later, all)?;
        reasons.inputs(self, s, turns, all)?;
        // Outer addresses and interior references can pass a
        // requirement to one another. Put the corresponding uses
        // into the same inventory before asking about connectivity.
        let mut product_holders = BTreeSet::new();
        for (&id, held) in positions {
            let from = self.operand_start(id);
            let until = later.get(&id).map_or(operation(held.last), |edge| {
                edge.at.max(operation(held.last))
            });
            for &issue in &held.issues {
                ensure!(s.loans.contains_key(&issue), "foreign lifetime source");
                if until <= operation(issue) || until <= operation(from) {
                    continue;
                }
                product_holders.insert((issue, held.by));
                reasons.charge(issue, held.by, from, until);
            }
        }
        let Reasons {
            per_issue,
            arguments,
            mut held,
        } = reasons;
        ensure!(
            per_issue.keys().eq(s
                .loans
                .keys()
                .filter(|&&k| !s.returned.contains(&k) || arguments.contains_key(&k))),
            "missing final demand"
        );
        let spans = edits::spans(&per_issue);
        let actual = self.descendant_uses(s, &arguments, later)?;
        let mut checked = Checked {
            ends: vec![],
            keepers: vec![],
            through: BTreeMap::new(),
        };
        for (issue, needs) in per_issue {
            let slot = s.loans[&issue].owner;
            let (when, _, by) = checked.sweep(issue, needs)?;
            if s.returned.contains(&issue) {
                // The operand lasts through the operation. Its result
                // then carries the loan out of this function.
                let Holder::Argument { operand, call } = by else {
                    bail!("returned loan without an argument")
                };
                ensure!(
                    arguments
                        .get(&operand)
                        .is_some_and(|w| w.call == call && w.issues.contains(&issue))
                        && when == operation(call - 1)
                        && matches!(recipients.get(&call), Some(Some(id))
                            if matches!(self.events[*id].action,
                                Return { input: Input::From(k) } if k == call)),
                    "wrong last local demand on a returned borrow"
                );
                continue;
            }
            let last = if when.1 == usize::MAX {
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
            // A borrowed temporary has an owner number but no binding.
            let next = s
                .changes
                .get(slot)
                .into_iter()
                .flatten()
                .find_map(|&(id, state)| {
                    (s.references.contains_key(&id)
                        && matches!(state, State::Full(_))
                        && issue < id
                        && operation(id) <= when)
                        .then_some(id)
                });
            let end = if let Some(at) = next {
                LoanEnd::used(issue, at, Holder::Replaced { slot, last })
            } else if let Some(&at) = s.retired.get(&slot).filter(|&&at| operation(at) < when) {
                LoanEnd::used(issue, at, Holder::Storage { slot, last })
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
                departed.dedup();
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
            if product_holders.contains(&(d.issue, d.by)) {
                if let Holder::Argument { operand, call } = d.by {
                    let source = match self.events[operand].action {
                        Save {
                            input: Input::From(k),
                            ..
                        } if k < operand => k,
                        _ => operand,
                    };
                    let token = match self.events[source].action {
                        Borrow { source, .. } | Read { source, .. } | Load { source, .. } => {
                            source.token
                        }
                        Lend { site, .. } => site,
                        Call { path, .. } => path,
                        Build { ref shape, .. } => shape.head,
                        ref a @ Compute { .. } => {
                            let k = elements::operand(a).context("missing element argument")?;
                            let Call { path, .. } = self.events[k].action else {
                                bail!("missing brackets")
                            };
                            path
                        }
                        Save {
                            input: Input::Constant,
                            ..
                        } => self.events[source]
                            .arm_value
                            .context("missing literal source")?,
                        _ => bail!("argument without a source"),
                    };
                    held.entry((call, d.issue))
                        .or_default()
                        .push((operand, token));
                }
            } else if !matches!(d.by, Holder::Lifetime { .. } | Holder::Parameter { .. }) {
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
        // A result sent back to the caller has no local end.
        for n in &mut keepers {
            if !s.returned.contains(&n.demand.issue) {
                n.until = n
                    .until
                    .min(*stops.get(&n.demand.issue).context("missing local end")?);
            }
        }
        keepers.retain(|n| operation(n.from) < n.until);
        ends.sort_by_key(|e| (e.at(turns), e.issue));
        keepers.sort_by_key(|n| (n.demand.by, std::cmp::Reverse(n.demand.issue)));
        for operands in held.values_mut() {
            operands.sort_by_key(|&(id, _)| id);
            operands.dedup();
        }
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
