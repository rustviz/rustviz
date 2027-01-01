//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! requires each link. Taking the last endpoint gives a loan end.
//! The intervals containing a break give all its keepers.
use super::*;
use history::{Action::*, Subject};

pub(super) struct Sources {
    pub references: BTreeMap<Id, Reference>,
    pub loans: BTreeMap<Id, Loan>,
    pub paths: BTreeMap<Id, Vec<Id>>,
    pub last: BTreeMap<Id, Id>,
    pub changes: Vec<Vec<(Id, State)>>,
    pub exit: Vec<State>,
    pub displaced: BTreeMap<(Id, Subject), Id>,
    pub retired: BTreeMap<Slot, Id>,
}

pub(super) struct Need {
    pub demand: Demand,
    pub from: Id,
    pub until: Id,
}

pub(super) struct Coverage {
    pub arguments: BTreeMap<Id, Waiting>,
    pub held: Held,
    pub ends: Vec<LoanEnd>,
    pub keepers: Vec<Need>,
}

impl Basis<'_> {
    pub(super) fn sources(&self, children: &[Vec<members::Child>]) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut last = BTreeMap::new();
        let mut retired = BTreeMap::new();
        let mut destruction = BTreeMap::new();
        let mut displaced = BTreeMap::new();
        let mut replaced = BTreeMap::new();
        for (id, Event { row: _, action }) in self.events.iter().enumerate() {
            // Require the actual receipt on every use, including an
            // unnamed inspection. A destructor is not an extra use.
            let mut require = |slot: Slot, receipt: Id, selected: bool| -> Result<Id> {
                let root = match changes[slot].last().copied() {
                    Some((_, State::Full(k))) => k,
                    Some((_, State::Partial(k))) if selected => k,
                    _ => bail!("use of unavailable root"),
                };
                // Selected operands are checked against their own
                // position in members(). Packed printing uses the root.
                ensure!(
                    (selected && !children[slot].is_empty()) || root == receipt,
                    "wrong reaching receipt"
                );
                last.insert(root, id);
                Ok(root)
            };
            // Keep this match exhaustive. New operations have to say
            // which installations they use, displace or produce.
            let (slot, state) = match *action {
                Enter { slot } => (slot, State::Full(id)),
                Empty { slot } => (slot, State::Empty),
                Write { target, input: _ } => {
                    let slot = target.slot;
                    if let Some(&(_, state @ (State::Full(value) | State::Partial(value)))) =
                        changes[slot].last()
                    {
                        // A replacement first touches the old value at
                        // its destruction, or at the store if none is
                        // due. For a partial value members() proves
                        // the exact bill, down to its last child.
                        let paid = destruction.remove(&value);
                        if let State::Full(_) = state {
                            ensure!(
                                paid.is_some() == drops(&f.bindings[slot].ty),
                                "wrong destruction at replacement"
                            );
                        } else {
                            ensure!(!f.bindings[slot].members.is_empty(), "partial scalar");
                        }
                        let at = paid.unwrap_or(id);
                        displaced.insert((at, Subject::root(slot)), value);
                        for (index, child) in children[slot].iter().enumerate() {
                            if let State::Full(k) = child.before(at)? {
                                displaced.insert((at, Subject::member(slot, index)), k);
                            }
                        }
                    }
                    (slot, State::Full(id))
                }
                WriteField {
                    target,
                    ref field,
                    input: _,
                } => {
                    let slot = target.slot;
                    let root = match changes[slot].last().copied() {
                        Some((_, State::Full(k) | State::Partial(k))) => k,
                        _ => bail!("field written without an owner"),
                    };
                    last.insert(root, id);
                    let addr = Subject::member(slot, field.index);
                    let at = replaced.remove(&addr).unwrap_or(id);
                    for (i, c) in children[slot].iter().enumerate() {
                        let other = &f.bindings[slot].members[i].path;
                        if field.path.iter().zip(other).all(|(x, y)| x == y) {
                            if let State::Full(k) = c.before(at)? {
                                displaced.insert((at, Subject::member(slot, i)), k);
                            }
                        }
                    }
                    displaced.insert((at, Subject::root(slot)), root);
                    let mut state = State::Full(root);
                    for c in &children[slot] {
                        if !matches!(c.before(id + 1)?, State::Full(_)) {
                            state = State::Partial(root)
                        }
                    }
                    (slot, state)
                }
                Drop {
                    value: _,
                    cause: Cause::Field { slot, index },
                } => {
                    ensure!(
                        children[slot].get(index).is_some()
                            && replaced.insert(Subject::member(slot, index), id).is_none(),
                        "invalid or repeated old field"
                    );
                    continue;
                }
                Read {
                    source,
                    receipt,
                    ref mode,
                    ref field,
                } => {
                    let root = require(source.slot, receipt, field.is_some())?;
                    if field.is_some() && reference(&f.bindings[source.slot].ty) {
                        ensure!(
                            matches!(f.bindings[source.slot].ty, Kind::Shared(_))
                                && *mode == Mode::Share,
                            "moving a field through a reference"
                        );
                    }
                    if *mode != Mode::Move {
                        continue;
                    }
                    (
                        source.slot,
                        if field.is_some() {
                            State::Partial(root)
                        } else {
                            State::Moved(id)
                        },
                    )
                }
                Load {
                    source,
                    receipt,
                    result: _,
                    field: _,
                    implicit: _,
                    direct: _,
                }
                | Store {
                    target: source,
                    field: _,
                    receipt,
                    input: _,
                }
                | DropThrough {
                    target: source,
                    field: _,
                    receipt,
                } => {
                    require(source.slot, receipt, false)?;
                    continue;
                }
                Borrow {
                    source,
                    receipt,
                    access,
                    ref field,
                } => {
                    ensure!(
                        field.is_none()
                            || (access.through == reference(&f.bindings[source.slot].ty)
                                && (access.kind == history::BorrowKind::Shared
                                    || access.through
                                    || f.bindings[source.slot].mutable)),
                        "wrong field access"
                    );
                    let owner = source.slot;
                    require(owner, receipt, field.is_some())?;
                    let parent = if access.through {
                        ensure!(
                            matches!(f.bindings[owner].ty, Kind::Mutable(_)),
                            "wrong pointer"
                        );
                        let r = references
                            .get(&receipt)
                            .context("missing reborrow supplier")?;
                        match r.origin {
                            Origin::Issue(k) => Some(k),
                            Origin::Parameter(_) => None,
                            Origin::Literal => bail!("reborrow from literal"),
                        }
                    } else {
                        None
                    };
                    let mut path = if let Some(k) = parent {
                        paths.get(&k).context("no prior parent")?.clone()
                    } else {
                        vec![]
                    };
                    path.push(id);
                    paths.insert(id, path);
                    loans.insert(
                        id,
                        Loan {
                            owner,
                            field: field.as_ref().map(|s| s.index),
                            receipt,
                            parent,
                        },
                    );
                    continue;
                }
                Inspect { slot, receipt } => {
                    ensure!(
                        references.contains_key(&receipt),
                        "inspection of non-reference"
                    );
                    require(slot, receipt, false)?;
                    continue;
                }
                Retire { slot } => {
                    ensure!(retired.insert(slot, id).is_none(), "repeated retirement");
                    continue;
                }
                Drop {
                    value,
                    cause: Cause::Replace(slot) | Cause::Exit(slot),
                } => {
                    ensure!(
                        matches!(changes[slot].last(), Some((_,State::Full(k) | State::Partial(k))) if *k==value),
                        "wrong departing receipt"
                    );
                    if matches!(
                        action,
                        Drop {
                            cause: Cause::Replace(_),
                            ..
                        }
                    ) {
                        ensure!(
                            destruction.insert(value, id).is_none(),
                            "repeated destruction"
                        );
                    }
                    continue;
                }
                Complete { call } => {
                    ensure!(
                        id + 1 == call
                            && matches!(
                                self.events.get(call).map(|e| &e.action),
                                Some(Call { .. })
                            ),
                        "missing call"
                    );
                    continue;
                }
                Compute {
                    site: _,
                    operator: _,
                    kind: _,
                    args: _,
                    result: _,
                }
                | Call {
                    path: _,
                    definition: _,
                    format: _,
                    args: _,
                    result: _,
                }
                | Build {
                    site: _,
                    shape: _,
                    fields: _,
                    result: _,
                }
                | Unused { value: _ }
                | Return { input: _ }
                | Drop {
                    value: _,
                    cause: Cause::Discard,
                } => continue,
            };
            if state == State::Full(id) && reference(&f.bindings[slot].ty) {
                ensure!(
                    changes[slot].iter().all(|&(_, s)| s == State::Empty),
                    "second pointer installation"
                );
                let origin = match *action {
                    Enter { .. } => Origin::Parameter(slot),
                    Write {
                        input: Input::Constant,
                        ..
                    } if f.bindings[slot].ty == Kind::STR => Origin::Literal,
                    Write {
                        input: Input::From(k),
                        ..
                    } if k < id => match self.events[k].action {
                        Borrow { .. } => Origin::Issue(k),
                        Read { receipt, .. } => {
                            references
                                .get(&receipt)
                                .context("missing reference source")?
                                .origin
                        }
                        _ => bail!("not a pointer supplier"),
                    },
                    _ => bail!("missing pointer supplier"),
                };
                references.insert(
                    id,
                    Reference {
                        slot,
                        origin,
                        lost: None,
                        ancestor: None,
                    },
                );
            }
            changes[slot].push((id, state));
        }
        ensure!(
            destruction.is_empty() && replaced.is_empty(),
            "destruction without replacement"
        );
        let exit = changes
            .iter()
            .map(|v| v.last().map(|p| p.1).context("missing declaration"))
            .collect::<Result<_>>()?;
        Ok(Sources {
            references,
            loans,
            paths,
            last,
            changes,
            exit,
            displaced,
            retired,
        })
    }

    // A second route to the date in a sentence. Follow deliveries
    // between holders, without consulting issues, paths or storage
    // ends. Each operand is a leaf. Each named receipt can supply
    // later receipts, so propagate their dates in reverse order.
    pub(super) fn through_use(
        &self,
        s: &Sources,
        arguments: &BTreeMap<Id, Waiting>,
    ) -> Result<BTreeMap<Holder, Id>> {
        let mut dates = BTreeMap::new();
        let mut last = s.last.clone();
        let extend = |last: &mut BTreeMap<Id, Id>, source: Id, date| -> Result<()> {
            let (Read { receipt, .. } | Borrow { receipt, .. }) = self.events[source].action else {
                bail!("not a reference operand");
            };
            if s.references.contains_key(&receipt) {
                let end = last.get_mut(&receipt).context("missing pointer use")?;
                *end = (*end).max(date);
            }
            Ok(())
        };
        for (&operand, &Waiting { call, .. }) in arguments {
            let end = call - 1; // Complete, checked by coverage
            dates.insert(Holder::Argument { operand, call }, end);
            extend(&mut last, operand, end)?;
        }
        for (&receipt, r) in s.references.iter().rev() {
            let end = last.get(&receipt).copied().unwrap_or(receipt);
            dates.insert(
                Holder::Named {
                    slot: r.slot,
                    receipt,
                },
                end,
            );
            if let Write {
                input: Input::From(source),
                ..
            } = self.events[receipt].action
            {
                extend(&mut last, source, end)?;
            }
        }
        Ok(dates)
    }

    pub(super) fn coverage(&self, s: &Sources) -> Result<Coverage> {
        let mut held = Held::new();
        let mut arguments = BTreeMap::new();
        let mut keepers = Vec::new();
        let mut final_use = BTreeMap::new();
        let mut owe = |issue, by, from, until| {
            keepers.push(Need {
                demand: Demand { issue, by },
                from,
                until,
            });
            let end = final_use.entry(issue).or_insert((until, by));
            // At the same call take the last contributing operand.
            *end = (*end).max((until, by));
        };
        for (&receipt, r) in &s.references {
            let Origin::Issue(head) = r.origin else {
                continue;
            };
            let by = Holder::Named {
                slot: r.slot,
                receipt,
            };
            // Even without an inspection, assigning the pointer to
            // the slot requires it up to that installation.
            let last = s.last.get(&receipt).copied().unwrap_or(receipt);
            for &issue in &s.paths[&head] {
                owe(issue, by, receipt, last);
            }
        }
        for (call, e) in self.events.iter().enumerate() {
            let Call { args, format, .. } = &e.action else {
                continue;
            };
            for arg in args {
                let Input::From(operand) = *arg else { continue };
                ensure!(operand < call, "argument position");
                let (source, receipt, address) = match self.events[operand].action {
                    Borrow {
                        source, receipt, ..
                    } => (source, receipt, true),
                    Read {
                        source,
                        receipt,
                        mode: Mode::Move | Mode::Copy | Mode::Share,
                        field: _,
                    } => (source, receipt, false),
                    _ => continue,
                };
                let inner = match s.references.get(&receipt).map(|r| r.origin) {
                    Some(Origin::Issue(i)) => Some(i),
                    _ => None,
                };
                // Only formatting takes the address of a slot and
                // needs the pointer in it on a second, distinct path.
                let (issue, through) = if address {
                    (
                        operand,
                        if s.loans[&operand].field.is_some() {
                            None
                        } else {
                            format.as_ref().and(inner)
                        },
                    )
                } else if let Some(head) = inner {
                    (head, None)
                } else {
                    continue;
                };
                let after = call - 1;
                ensure!(
                    operand < after
                        && matches!(self.events[after].action, Complete{call:k} if k==call),
                    "missing call completion"
                );
                let by = Holder::Argument { operand, call };
                ensure!(
                    arguments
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
                for head in std::iter::once(issue).chain(through) {
                    for &k in &s.paths[&head] {
                        owe(k, by, operand, after);
                        held.entry((call, k))
                            .or_default()
                            .push((operand, source.token));
                    }
                }
            }
        }
        ensure!(final_use.keys().eq(s.loans.keys()), "missing final demand");
        // A retirement cuts just the restriction on that pointer.
        // Earlier links can still be needed after it leaves scope.
        let mut ends = Vec::new();
        for (issue, (after, by)) in final_use {
            let slot = s.loans[&issue].owner;
            let (after, by) = match s.retired.get(&slot) {
                Some(&at) if at < after => (at, Holder::Storage { slot, last: after }),
                _ => (after, by),
            };
            ends.push(LoanEnd { issue, after, by });
        }
        ends.sort_by_key(|e| (e.after, e.issue));
        keepers.sort_by_key(|n| n.demand.by);
        Ok(Coverage {
            arguments,
            held,
            ends,
            keepers,
        })
    }
}
