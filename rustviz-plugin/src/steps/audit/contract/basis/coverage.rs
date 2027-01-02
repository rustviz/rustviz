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
                    let (start, due) = Self::pending(b, s, all, source)?;
                    let mut owed: BTreeSet<_> = due.into_keys().collect();
                    if let Call { path, .. } = b.events[source].action {
                        for input in b.f.result_places.inputs(path) {
                            owed.extend(&all[input]);
                        }
                    }
                    ensure!(
                        owed.is_subset(&all[slot]),
                        "missing inclusion for an installation"
                    );
                    for issue in owed {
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
            // Even a literal result can meet a non-contributing
            // input at completion through the receiving place.
            if value > 0 && matches!(b.events[value-1].action, Complete {call} if call == value) {
                start = value - 1;
            } else {
                ensure!(due.is_empty(), "missing return boundary");
            }
        } else {
            add(value)?;
        }
        Ok((start, due))
    }

    // Follow whole arguments in the event graph, backwards in
    // evaluation order. Only a save in this subtree can account
    // for a fork while an earlier reference waits at the call.
    fn supplies(b: &Basis<'_>, t: &history::Turn, before: Id, args: &[Input]) -> bool {
        args.iter().any(|arg| {
            let Input::From(k) = *arg else { return false };
            if !(t.start..before).contains(&k) {
                return false;
            }
            match &b.events[k].action {
                Save { choice, .. } => {
                    choice.start <= t.fork.extent.start && t.fork.extent.end <= choice.end
                }
                Call { args, .. } if t.end <= k => Self::supplies(b, t, k, args),
                _ => false,
            }
        })
    }

    fn inputs(
        &mut self,
        b: &Basis<'_>,
        s: &Sources,
        turns: &[history::Turn],
        all: &family::Ancestors,
    ) -> Result<()> {
        for (call, e) in b.events.iter().enumerate() {
            if let Write {
                target,
                input: Input::From(k),
                ..
            } = e.action
            {
                let binding = &b.f.bindings[target.slot];
                if !reference(&binding.ty) && s.results.contains_key(&k) {
                    ensure!(
                        k + 1 == call
                            && target.token == binding.token
                            && matches!((&b.events[k].action, &binding.ty),
                            (Call{result:Kind::Shared(t),..},Kind::Value(value)) if t == value),
                        "wrong element delivery"
                    );
                    let (start, required) = Self::pending(b, s, all, k)?;
                    for issue in required.into_keys() {
                        self.charge(issue, Holder::Element { call: k }, start, operation(call));
                    }
                }
            }
            let Call { args, format, .. } = &e.action else {
                continue;
            };
            let mut paid = BTreeSet::new();
            for (position, arg) in args.iter().enumerate() {
                let Input::From(place) = *arg else { continue };
                let operand = match *arg.address(b.events) {
                    Input::From(k) => k,
                    Input::Constant => place,
                    _ => continue,
                };
                ensure!(operand < call, "argument position");
                let (token, issues) = match b.events[operand].action {
                    Borrow {
                        source, receipt, ..
                    } => {
                        let mut issues = vec![operand];
                        if format.is_some() {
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
                    Save {
                        choice,
                        result: Kind::Shared(_),
                        input: Input::Constant,
                    } => (choice, vec![]),
                    _ => continue,
                };
                let (start, required) = if matches!(b.events[operand].action, Save { .. }) {
                    (operand, BTreeMap::new())
                } else {
                    Self::pending(b, s, all, operand)?
                };
                paid.extend(required.keys().copied());
                let mut anonymous = BTreeMap::new();
                if let Save { choice, .. } = b.events[place].action {
                    for slot in b.f.result_places.choice(choice) {
                        for &i in &all[slot] {
                            anonymous.insert(i, place);
                        }
                    }
                }
                if let Call { path, .. } = b.events[operand].action {
                    for slot in b.f.result_places.inputs(path) {
                        for &i in &all[slot] {
                            anonymous.insert(i, start);
                        }
                    }
                }
                anonymous.retain(|&i, _| paid.insert(i));
                if required.is_empty() && anonymous.is_empty() {
                    ensure!(issues.is_empty(), "untracked reference argument");
                    continue;
                }
                let after = call - 1;
                ensure!(
                    operand < after && matches!(b.events[after].action,Complete{call:k} if k==call),
                    "missing call completion"
                );
                // Each intervening fork must be inside a later
                // argument delivered to this call on the same way.
                for t in turns
                    .iter()
                    .filter(|t| operand < t.start && t.start <= after)
                {
                    ensure!(
                        t.end <= after && Self::supplies(b, t, after, &args[position + 1..]),
                        "unrelated choice between argument and call"
                    );
                }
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
                for (i, from) in anonymous {
                    self.charge(
                        i,
                        Holder::Temporary {
                            operand: place,
                            call,
                        },
                        from,
                        operation(after),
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
            // At generation all the requirements already in force
            // meet. Even the issuing operand can continue through
            // a lifetime whose current receipt is older than the
            // issue. The reverse sweep saw those starts last.
            if n.from == issue {
                self.through.insert((issue, n.demand.by), run.right.0);
            }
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
        recipients: &BTreeMap<Id, Option<Id>>,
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
        ensure!(
            per_issue.keys().eq(s
                .loans
                .keys()
                .filter(|&&k| Some(k) != s.returned || arguments.contains_key(&k))),
            "missing final demand"
        );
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
            if s.returned == Some(issue) {
                // The operand lasts through the operation. Its result
                // then carries the loan out of this function.
                let Holder::Argument { operand, call } = by else {
                    bail!("returned loan without an argument")
                };
                ensure!(
                    operand == issue
                        && when == operation(call - 1)
                        && matches!(recipients.get(&call), Some(Some(id))
                            if matches!(self.events[*id].action,
                                Return { input: Input::From(k) } if k == call)),
                    "wrong last local demand on a returned borrow"
                );
                continue;
            }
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
            if !matches!(
                d.by,
                Holder::Lifetime { .. } | Holder::Parameter { .. } | Holder::Temporary { .. }
            ) {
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
            if Some(n.demand.issue) != s.returned {
                n.until = n
                    .until
                    .min(*stops.get(&n.demand.issue).context("missing local end")?);
            }
        }
        keepers.retain(|n| operation(n.from) < n.until);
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
