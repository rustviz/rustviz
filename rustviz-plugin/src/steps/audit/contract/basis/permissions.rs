//! Answer every question at every edit. The order, multiplicity
//! and identity of the keepers matter even when removing a name
//! would leave all the boolean answers unchanged.
use super::*;
use chains::{Need, Sources};

impl Basis<'_> {
    pub(super) fn gaps(
        &self,
        _file: &File,
        breaks: &[blocks::Break],
        s: &Sources,
        keepers: &[Need],
        earlier: &[history::StorageEnd],
    ) -> Result<Vec<Gap>> {
        let mut gaps = Vec::new();
        for &blocks::Break {
            first,
            last,
            inline,
            byte,
            cut,
        } in breaks
        {
            let mut visible = BTreeMap::new();
            let mut active = Vec::new();
            for (slot, b) in self.f.bindings.iter().enumerate() {
                if !s.changes[slot].is_empty() && b.declared.end <= byte && byte < b.scope.end {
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
                if !(from < cut && (cut, byte) <= until) {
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
                let attributed = demands
                    .iter()
                    .filter_map(|d| (!matches!(d.by, Holder::Temporary { .. })).then_some(d.issue))
                    .collect::<BTreeSet<_>>();
                demands.retain(|d| {
                    !matches!(d.by, Holder::Temporary { .. }) || !attributed.contains(&d.issue)
                });
                let changes = &s.changes[slot];
                let n = changes.partition_point(|&(i, _)| i < cut);
                let state = changes[n.checked_sub(1).context("missing declaration at break")?].1;
                let full = match state {
                    State::Full(id) => Some(id),
                    _ => None,
                };
                let invalid = full
                    .and_then(|id| s.references.get(&id)?.lost)
                    .filter(|loss| match *loss {
                        Loss::Move(i)
                        | Loss::Borrow(i)
                        | Loss::Replace(i)
                        | Loss::Activation(i)
                        | Loss::Read(i)
                        | Loss::SharedBorrow(i)
                        | Loss::Reservation(i)
                        | Loss::Update(i) => i < cut,
                        Loss::Close(owner) => {
                            active.binary_search(&owner).is_err()
                                || full.is_some_and(|k| {
                                    earlier.iter().any(|c| c.slot == owner && k < c.cut)
                                })
                        }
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
                    blocked |= access.kind == BorrowKind::Mutable;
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
        carried: &BTreeMap<Id, Vec<history::Departed>>,
    ) -> Result<BTreeMap<Id, history::AcrossStorage>> {
        let mut observations = BTreeMap::new();
        for (slot, at) in s
            .retired
            .range(self.f.parameters..)
            .flat_map(|(&slot, times)| times.iter().map(move |&at| (slot, at)))
        {
            if at < self.part.first {
                continue;
            }
            let head = s.changes[slot]
                .iter()
                .rev()
                .filter(|&&(k, _)| k < at)
                .find_map(|&(_, state)| {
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
            for end in ends {
                let issue = end.issue;
                if issue < at
                    && end.at(turns) >= family::operation(at)
                    && (s.loans[&issue].owner == slot || bases.contains(&issue))
                {
                    on.insert(issue, Vec::new());
                }
            }
            for &issue in carried.keys() {
                if issue < at && bases.contains(&issue) {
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
        keepers: &[Need],
    ) -> Result<BTreeMap<Id, Vec<Demand>>> {
        let f = self.f;
        let mut expected = BTreeMap::new();
        for (&id, loan) in s.loans.range(self.part.first..) {
            let Action::Borrow { access, .. } = self.events[id].action else {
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
                let at = end.at(turns);
                ensure!(
                    family::operation(id) < at && at < family::operation(use_at),
                    "reservation must outlast the shared borrow"
                );
                earlier.insert(end.issue, at);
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
                            s.obligations(&s.references[&receipt]).contains(&issue),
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
                // For a receipt installed before the reservation,
                // coverage ran to its last read or the last dispatch
                // from which that read was reachable. An installation
                // still pending cannot supply such a reader.
                ensure!(
                    receipt < id
                        && earlier
                            .get(&issue)
                            .is_some_and(|&end| family::operation(id) < n.until && n.until <= end)
                        && s.last
                            .get(&receipt)
                            .is_none_or(|&k| family::operation(k) <= n.until)
                        && matches!(f.bindings[slot].ty, Kind::Shared(_)),
                    "wrong reader at reservation"
                );
                readers.push(n.demand);
                seen.insert(issue);
            }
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
