//! Answer every question at every edit. The order, multiplicity
//! and identity of the keepers matter even when removing a name
//! would leave all the boolean answers unchanged.
use super::*;
use chains::{Need, Sources};

impl Basis<'_> {
    pub(super) fn gaps(
        &self,
        file: &File,
        breaks: &[blocks::Break],
        closes: &[Close],
        s: &Sources,
        keepers: &[Need],
        blocked: &BTreeMap<Id, history::Barrier>,
        arguments: &BTreeMap<Id, Waiting>,
    ) -> Result<Vec<Gap>> {
        let mut gaps = Vec::new();
        for &blocks::Break {
            first,
            last,
            inline,
            cut,
        } in breaks
        {
            // A later arm can lend a local to an incoming list.
            // Missing from the active names can mean not born yet.
            let exited: BTreeSet<_> = closes
                .iter()
                .filter(|c| (c.cut, c.block.end) <= (cut, inline.unwrap_or(file.lines[first - 1])))
                .flat_map(|c| c.slots.iter().copied())
                .collect();
            let mut visible = BTreeMap::new();
            let mut active = Vec::new();
            for (slot, b) in self.f.bindings.iter().enumerate() {
                let live = match inline {
                    Some(p) => b.declared.end <= p && p < b.scope.end,
                    None => b.declared.last < first && first <= b.scope.last,
                };
                if live && !s.changes[slot].is_empty() {
                    active.push(slot);
                    visible.insert(&b.name, slot);
                }
            }
            let mut waiting = BTreeMap::<Slot, Vec<Demand>>::new();
            for &Need {
                from,
                until,
                demand,
            } in keepers
            {
                if !(from < cut && (cut, inline.unwrap_or(file.lines[first - 1])) <= until) {
                    continue;
                }
                if matches!(self.events[demand.issue].action, Action::Lend { .. }) {
                    ensure!(
                        matches!(demand.by, Holder::Argument { .. }),
                        "temporary available by name"
                    );
                    continue;
                }
                let x = s.loans[&demand.issue].owner;
                if let Holder::Named { slot, .. }
                | Holder::Parameter { slot }
                | Holder::Lifetime {
                    slot,
                    argument: None,
                    ..
                } = demand.by
                {
                    ensure!(active.binary_search(&slot).is_ok(), "inactive keeper");
                }
                waiting.entry(x).or_default().push(demand);
            }
            let mut slots = Vec::new();
            for &slot in &active {
                let b = &self.f.bindings[slot];
                let current = visible[&b.name];
                let visible = current == slot;
                let mut demands = waiting.remove(&slot).unwrap_or_default();
                demands.dedup();
                let changes = &s.changes[slot];
                let n = changes.partition_point(|&(i, _)| i < cut);
                let state = changes[n.checked_sub(1).context("missing declaration at break")?].1;
                let full = match state {
                    State::Full(id) => Some(id),
                    _ => None,
                };
                let past = |loss: &Loss| match *loss {
                    Loss::Move(i)
                    | Loss::Borrow(i)
                    | Loss::Replace(i)
                    | Loss::Activation(i)
                    | Loss::Read(i)
                    | Loss::SharedBorrow(i)
                    | Loss::Reservation(i)
                    | Loss::Update(i) => i < cut,
                    Loss::Close(owner) => exited.contains(&owner),
                };
                let invalid = full.and_then(|id| {
                    if let Some(b) = blocked.get(&id) {
                        if b.bridge.map_or_else(|| past(&b.cause), |k| k < cut) {
                            return Some(b.cause);
                        }
                    }
                    s.references.get(&id)?.lost.filter(past)
                });

                // A deep access conflicts with either kind of place.
                // Only a loan on the slot blocks shallow assignment.
                let mut blocked = false;
                let mut direct = false;
                for d in &demands {
                    let Action::Borrow {
                        access, receipt, ..
                    } = self.events[d.issue].action
                    else {
                        bail!("missing issue at break");
                    };
                    ensure!(
                        Some(receipt) == full && invalid.is_none(),
                        "loan on an unavailable value"
                    );
                    blocked |= match access.kind {
                        BorrowKind::Shared => false,
                        BorrowKind::Mutable => true,
                        BorrowKind::Reserved => {
                            arguments
                                .get(&d.issue)
                                .context("missing activating call")?
                                .call
                                < cut
                        }
                    };
                    direct |= !access.through;
                }
                let read = visible && full.is_some() && invalid.is_none() && !blocked;
                let write = read && demands.is_empty();
                let through = matches!(b.ty, Kind::Mutable(_)).then_some(Through { read, write });
                let take = takes(&b.ty).then(|| {
                    write && full.is_some_and(|id| s.value_last.get(&id).is_none_or(|&at| at < cut))
                });
                // A fixed binding may get its first value only if it
                // never gets one elsewhere. A move leaves a moved slot.
                let assign = visible && !direct && (b.mutable || s.exit[slot] == State::Empty);
                slots.push(Answer {
                    state,
                    demands,
                    hidden_by: (!visible).then_some(current),
                    invalid,
                    interference: None,
                    read,
                    exclusive: write && b.mutable,
                    through,
                    take,
                    assign,
                });
            }
            ensure!(waiting.is_empty(), "loan without a live owner");
            gaps.push(Gap {
                inline,
                first,
                last,
                cut,
                active,
                slots,
            });
        }
        Ok(gaps)
    }

    // Stop at the death of each local pointer. Work from the
    // last installation and independent coverage, including
    // each root even if no reborrow expires at that position.
    pub(super) fn retirements(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        ends: &[LoanEnd],
        keepers: &[Need],
    ) -> Result<BTreeMap<Id, history::AcrossStorage>> {
        let mut observations = BTreeMap::new();
        for (&slot, &at) in s.retired.range(self.f.parameters..) {
            let head = s.changes[slot].iter().rev().find_map(|&(_, state)| {
                if let State::Full(id) = state {
                    Some(id)
                } else {
                    None
                }
            });
            let bases = head
                .into_iter()
                .flat_map(|id| s.obligations(&s.references[&id]))
                .filter(|k| s.loans[k].parents.is_empty())
                .collect::<BTreeSet<_>>();
            let mut on = history::AcrossStorage::new();
            for (&issue, loan) in &s.loans {
                if issue < at
                    && (loan.owner == slot || bases.contains(&issue))
                    && ends
                        .iter()
                        .find(|e| e.issue == issue)
                        .is_none_or(|e| e.at(turns) >= family::operation(at))
                {
                    on.insert(issue, Vec::new());
                }
            }
            if on.is_empty() {
                continue;
            }
            for &Need {
                from,
                until,
                demand,
            } in keepers
            {
                let Some(list) = on.get_mut(&demand.issue) else {
                    continue;
                };
                if from < at && until >= family::operation(at) {
                    match demand.by {
                        Holder::Named { receipt, .. }
                        | Holder::Lifetime {
                            receipt: Some(receipt),
                            argument: None,
                            ..
                        } if receipt > at => continue,
                        _ => list.push(demand.by),
                    }
                }
            }
            ensure!(
                observations.insert(at, on).is_none(),
                "two pointer retirements at one event"
            );
        }
        Ok(observations)
    }

    // Two backwards questions. Which *loans* still have an end
    // after the reservation? Which earlier *receipts* still have
    // a reachable use? A copy can change only the second answer.
    pub(super) fn reservations(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        ends: &[LoanEnd],
        arguments: &BTreeMap<Id, Waiting>,
        enclosed: &BTreeMap<Id, history::Held>,
        keepers: &[Need],
    ) -> Result<BTreeMap<Id, Vec<Demand>>> {
        let f = self.f;
        let mut expected = BTreeMap::new();
        for (&id, loan) in &s.loans {
            let (Action::Borrow { access, .. } | Action::Lend { access, .. }) =
                self.events[id].action
            else {
                bail!("missing loan")
            };
            if access.kind != BorrowKind::Reserved {
                continue;
            }
            let call = arguments.get(&id).context("reservation without call")?.call;
            let use_at = call.checked_sub(1).context("missing activation boundary")?;
            ensure!(
                matches!(self.events[use_at].action,Action::Complete{call:k} if k==call),
                "missing call completion"
            );
            let mut earlier = BTreeMap::new();
            for end in ends {
                if end.issue >= id || end.at(turns) < family::operation(id) {
                    continue;
                }
                let prior = &s.loans[&end.issue];
                if prior.owner != loan.owner {
                    continue;
                }
                ensure!(
                    prior.receipt == loan.receipt
                        && matches!(self.events[end.issue].action,
                    Action::Borrow{access:a,..} if a.through == access.through && a.kind==BorrowKind::Shared),
                    "wrong loan at reservation"
                );
                // An entrance can release the reader without
                // spending any operation on this continuation.
                let until = end.at(turns);
                ensure!(
                    family::operation(id) < until && until < family::operation(use_at),
                    "reservation must outlast the shared borrow"
                );
                earlier.insert(end.issue, until);
            }
            let mut seen = BTreeSet::new();
            let mut readers = vec![];
            for n in keepers {
                let Demand { issue, by } = n.demand;
                if n.from >= id
                    || n.until < family::operation(id)
                    || s.loans[&issue].owner != loan.owner
                {
                    continue;
                }
                let (slot, receipt) = match by {
                    Holder::Named { slot, receipt } => {
                        ensure!(
                            s.references
                                .get(&receipt)
                                .is_some_and(|r| s.obligations(r).contains(&issue))
                                || enclosed
                                    .get(&receipt)
                                    .is_some_and(|v| v.by == by && v.issues.contains(&issue)),
                            "missing actual requirement"
                        );
                        (slot, receipt)
                    }
                    Holder::Lifetime {
                        slot,
                        receipt: Some(r),
                        argument: None,
                    } => (slot, r),
                    _ => bail!("missing holder at reservation"),
                };
                // Coverage derives this interval from all uses
                // reachable through the dispatch and clips it at
                // the next definition of the borrowed base.
                ensure!(
                    receipt < id
                        && earlier
                            .get(&issue)
                            .is_some_and(|&end| family::operation(id) < n.until && n.until <= end)
                        && s.changes[slot].contains(&(receipt, State::Full(receipt)))
                        && f.bindings[slot].ty.has_lifetimes(),
                    "wrong reader at reservation"
                );
                readers.push(n.demand);
                seen.insert(issue);
            }
            readers.dedup();
            ensure!(
                seen.iter().eq(earlier.keys()),
                "loan without a reader at reservation"
            );
            if !readers.is_empty() {
                expected.insert(id, readers);
            }
        }
        Ok(expected)
    }
}
