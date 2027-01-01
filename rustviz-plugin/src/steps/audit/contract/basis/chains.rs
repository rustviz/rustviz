//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! requires each link. Taking the last endpoint gives a loan end.
//! The intervals containing a break give all its keepers.
use super::*;
use family::operation;
use history::Action::*;

pub(super) struct Sources {
    pub references: BTreeMap<Id, Reference>,
    pub loans: BTreeMap<Id, Loan>,
    pub paths: BTreeMap<Id, Vec<Id>>,
    /// Last use that actually needs the value. The region can
    /// have a strictly later last use at a PlaceMention.
    pub value_last: BTreeMap<Id, Id>,
    pub last: BTreeMap<Id, Id>,
    pub changes: Vec<Vec<(Id, State)>>,
    pub exit: Vec<State>,
    pub retired: BTreeMap<Slot, Id>,
}

impl Sources {
    /// Public loans along the actual inputs to this receipt.
    /// The page reader obtains these paths from the operations.
    pub(super) fn obligations(&self, r: &Reference) -> &[Id] {
        match r.origin {
            Origin::Parameter(_) | Origin::Literal => &[],
            Origin::Issue(head) => &self.paths[&head],
        }
    }
}

pub(super) struct Need {
    pub demand: Demand,
    pub from: Id,
    pub until: family::When,
}

pub(super) struct Coverage {
    pub arguments: BTreeMap<Id, Waiting>,
    pub held: Held,
    pub ends: Vec<LoanEnd>,
    pub keepers: Vec<Need>,
}

impl Basis<'_> {
    pub(super) fn sources(&self) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut last = BTreeMap::new();
        let mut value_last = BTreeMap::new();
        let mut retired = BTreeMap::new();
        // Every named receipt with drop glue must leave exactly
        // once, by a move or by one of the two named destructions.
        let mut due = BTreeSet::new();
        for (
            id,
            Event {
                row: _,
                arm_value: _,
                action,
            },
        ) in self.events.iter().enumerate()
        {
            // Require the actual receipt on every use, including an
            // unnamed inspection. A destructor is not an extra use.
            let mut require = |slot: Slot, receipt: Id| -> Result<()> {
                ensure!(
                    matches!(changes[slot].last(), Some((_,State::Full(k))) if *k == receipt),
                    "wrong reaching receipt"
                );
                last.insert(receipt, id);
                value_last.insert(receipt, id);
                Ok(())
            };
            // Keep this match exhaustive. New operations have to say
            // which installations they use, displace or produce.
            let (slot, state) = match *action {
                Enter { slot } => (slot, State::Full(id)),
                Empty { slot } => (slot, State::Empty),
                Write { target, input: _ } => (target.slot, State::Full(id)),
                Mention {
                    source,
                    pattern: _,
                    receipt,
                    former,
                } => {
                    let slot = source.slot;
                    let ty = &f.bindings[slot].ty;
                    let actual = match changes[slot].as_slice() {
                        [.., (_, State::Full(k))] => (Some(*k), None),
                        [.., (_, State::Full(k)), (_, State::Moved(_))] if reference(ty) => {
                            (None, Some(*k))
                        }
                        [] => bail!("undeclared mention"),
                        _ => (None, None),
                    };
                    ensure!((receipt, former) == actual, "wrong mentioned receipt");
                    if let Some(k) = receipt.or(former).filter(|_| reference(ty)) {
                        last.insert(k, id);
                    }
                    continue;
                }
                Read {
                    source,
                    receipt,
                    ref mode,
                } => {
                    require(source.slot, receipt)?;
                    if *mode != Mode::Move {
                        continue;
                    }
                    if drops(&f.bindings[source.slot].ty) {
                        ensure!(due.remove(&receipt), "move of a departed value");
                    }
                    (source.slot, State::Moved(id))
                }
                Load {
                    source,
                    receipt,
                    result: _,
                    implicit: _,
                    direct: _,
                }
                | Store {
                    target: source,
                    receipt,
                    input: _,
                }
                | DropThrough {
                    target: source,
                    receipt,
                } => {
                    require(source.slot, receipt)?;
                    continue;
                }
                Borrow {
                    source,
                    receipt,
                    access,
                } => {
                    let owner = source.slot;
                    require(owner, receipt)?;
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
                    require(slot, receipt)?;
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
                        due.remove(&value)
                            && matches!(changes[slot].last(), Some((_,State::Full(k))) if *k==value),
                        "wrong departing receipt"
                    );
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
                | Save {
                    choice: _,
                    input: _,
                    result: _,
                }
                | Unused { value: _ }
                | Return { input: _ }
                | Drop {
                    value: _,
                    cause:
                        Cause::Discard
                        | Cause::Test {
                            turn: _,
                            completed: _,
                        },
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
            if state == State::Full(id) && drops(&f.bindings[slot].ty) {
                ensure!(
                    !matches!(changes[slot].last(),Some((_,State::Full(k))) if due.contains(k)),
                    "missing named destruction"
                );
                due.insert(id);
            }
            changes[slot].push((id, state));
        }
        ensure!(due.is_empty(), "missing named destruction");
        let exit = changes
            .iter()
            .map(|v| v.last().map_or(State::Empty, |p| p.1))
            .collect();
        Ok(Sources {
            references,
            loans,
            paths,
            value_last,
            last,
            changes,
            exit,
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
        later: &family::Later,
    ) -> Result<BTreeMap<Holder, family::When>> {
        let mut dates = BTreeMap::new();
        let mut last: BTreeMap<_, _> = s
            .last
            .iter()
            .map(|(&receipt, &use_at)| (receipt, operation(use_at)))
            .collect();
        // On this visit a demand can cease at dispatch. That is also
        // a use boundary for anyone who passed the address to us.
        for (&receipt, edge) in later {
            let at = last.entry(receipt).or_insert(edge.at);
            *at = (*at).max(edge.at);
        }
        let extend = |last: &mut BTreeMap<Id, family::When>, source: Id, date| -> Result<()> {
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
            let end = operation(call - 1); // Complete, checked by coverage
            dates.insert(Holder::Argument { operand, call }, end);
            extend(&mut last, operand, end)?;
        }
        for (&receipt, r) in s.references.iter().rev() {
            let end = last.get(&receipt).copied().unwrap_or(operation(receipt));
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

    pub(super) fn coverage(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        later: &family::Later,
    ) -> Result<Coverage> {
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
            let by = Holder::Named {
                slot: r.slot,
                receipt,
            };
            // Even without an inspection, assigning the pointer to
            // the slot requires it up to that installation.
            let actual = operation(s.last.get(&receipt).copied().unwrap_or(receipt));
            let last = later
                .get(&receipt)
                .map_or(actual, |edge| edge.at.max(actual));
            for &issue in s.obligations(r) {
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
                    (operand, format.as_ref().and(inner))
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
                ensure!(
                    !turns.iter().any(|t| operand < t.start && t.start <= after),
                    "address held across a choice"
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
                        owe(k, by, operand, operation(after));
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
        let mut entries = family::entries(s, later)?;
        for (issue, (when, by)) in final_use {
            let slot = s.loans[&issue].owner;
            let end = if let Some(&at) = s.retired.get(&slot).filter(|&&at| operation(at) < when) {
                let last = if when.1 == usize::MAX {
                    history::Requirement::Use(when.0)
                } else {
                    let Holder::Named { receipt, .. } = by else {
                        bail!("unnamed demand at dispatch")
                    };
                    history::Requirement::Entrance {
                        turn: later[&receipt].turn,
                    }
                };
                LoanEnd::used(issue, at, Holder::Storage { slot, last })
            } else if when.1 == usize::MAX {
                LoanEnd::used(issue, when.0, by)
            } else {
                let Holder::Named { receipt, .. } = by else {
                    bail!("unnamed end at dispatch")
                };
                let turn = later[&receipt].turn;
                let departed = entries
                    .remove(&(issue, turn))
                    .context("entry without readers")?;
                LoanEnd {
                    issue,
                    point: history::End::Entry { turn, departed },
                }
            };
            ends.push(end);
        }
        ends.sort_by_key(|e| (e.at(turns), e.issue));
        keepers.sort_by_key(|n| n.demand.by);
        Ok(Coverage {
            arguments,
            held,
            ends,
            keepers,
        })
    }
}

// Every named drop and every retirement is in the consecutive
// suffix of a close. Read that suffix backwards, in declaration
// order. The same brace can end several loans and kill their bases.
impl Basis<'_> {
    pub(super) fn departures(&self, closes: &[Close], exit: &[State]) -> Result<Vec<Option<Id>>> {
        let mut destruction = vec![None; exit.len()];
        let mut charged = 0;
        for c in closes {
            let mut next = c.cut;
            for &slot in &c.slots {
                let b = &self.f.bindings[slot];
                let action = match exit[slot] {
                    State::Full(value) if drops(&b.ty) => Drop {
                        value,
                        cause: Cause::Exit(slot),
                    },
                    _ if slot >= self.f.parameters && matches!(b.ty, Kind::Mutable(_)) => {
                        Retire { slot }
                    }
                    _ => continue,
                };
                next = next.checked_sub(1).context("missing operation at close")?;
                let e = &self.events[next];
                ensure!(
                    e.action == action
                        && e.row == c.block.last
                        && self.positions[next] == c.block.end - 1,
                    "wrong operation or order at close"
                );
                if matches!(action, Drop { .. }) {
                    destruction[slot] = Some(next);
                }
                charged += 1;
            }
        }
        let observed = self
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.action,
                    Drop {
                        cause: Cause::Exit(_),
                        ..
                    } | Retire { .. }
                )
            })
            .count();
        ensure!(observed == charged, "extra operation at close");
        Ok(destruction)
    }
}
