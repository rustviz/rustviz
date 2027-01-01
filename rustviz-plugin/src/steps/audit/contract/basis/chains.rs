//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! requires each link. Taking the last endpoint gives a loan end.
//! The intervals containing a break give all its keepers.
use super::*;
use history::Action::*;

pub(super) struct Sources {
    pub references: BTreeMap<Id, Reference>,
    pub loans: BTreeMap<Id, Loan>,
    pub paths: BTreeMap<Id, Vec<Id>>,
    pub last: BTreeMap<Id, Id>,
    pub changes: Vec<Vec<(Id, State)>>,
    pub exit: Vec<State>,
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
    pub products: intervals::Products,
}

impl Basis<'_> {
    // Every intervening end has a separate obligation at the
    // format expression. No other event can separate the two.
    pub(super) fn completion(&self, id: Id) -> Option<Id> {
        let at = self
            .events
            .get(..id)?
            .iter()
            .rposition(|e| !matches!(e.action, EndTemporary { .. }))?;
        matches!(self.events[at].action,Complete{call} if call==id).then_some(at)
    }

    pub(super) fn sources(&self) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut last = BTreeMap::new();
        let mut retired = BTreeMap::new();
        for (id, Event { row: _, action }) in self.events.iter().enumerate() {
            // Require the actual receipt on every use, including an
            // unnamed inspection. A destructor is not an extra use.
            let mut require = |slot: Slot, receipt: Id| -> Result<()> {
                ensure!(
                    matches!(changes[slot].last(), Some((_,State::Full(k))) if *k == receipt),
                    "wrong reaching receipt"
                );
                last.insert(receipt, id);
                Ok(())
            };
            // Keep this match exhaustive. New operations have to say
            // which installations they use, displace or produce.
            let (slot, state) = match *action {
                Enter { slot } => (slot, State::Full(id)),
                Empty { slot } => (slot, State::Empty),
                Write { target, input: _ } => (target.slot, State::Full(id)),
                Read {
                    source,
                    receipt,
                    ref mode,
                } => {
                    require(source.slot, receipt)?;
                    if *mode != Mode::Move {
                        continue;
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
                        f.bindings[slot].ty.has_lifetimes(),
                        "inspection without lifetimes"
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
                        matches!(changes[slot].last(), Some((_,State::Full(k))) if *k==value),
                        "wrong departing receipt"
                    );
                    continue;
                }
                Complete { call } => {
                    ensure!(
                        self.completion(call) == Some(id)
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
                    parameters: _,
                    views: _,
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
                | Lend { .. }
                | EndTemporary { .. }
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
            let end = self.completion(call).context("missing completion")?;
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

    pub(super) fn coverage(
        &self,
        s: &Sources,
        positions: BTreeMap<Id, history::Held>,
        hits: &conflicts::Hits,
        closes: &[Close],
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
            let Call { args, .. } = &e.action else {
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
                // A loan of the slot and the loan carried by the
                // pointer in it have separate paths to this call.
                let (issue, through) = if address {
                    let slot_address =
                        matches!(self.events[operand].action, Borrow{access,..} if !access.through);
                    (operand, inner.filter(|_| slot_address))
                } else if let Some(head) = inner {
                    (head, None)
                } else {
                    continue;
                };
                let after = self.completion(call).context("missing completion")?;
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
        let products = self.intervals(
            s,
            positions,
            hits,
            &mut final_use,
            &mut keepers,
            &mut held,
            closes,
        )?;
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
        if products.enclosed.is_empty() {
            keepers.sort_by_key(|n| n.demand.by);
        } else {
            keepers.sort_by_key(|n| (n.demand.by, n.demand.issue));
            keepers.dedup_by_key(|n| n.demand);
        }
        Ok(Coverage {
            arguments,
            held,
            ends,
            keepers,
            products,
        })
    }
}
