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
        s: &Sources,
        keepers: &[Need],
        blocked: &BTreeMap<Id, history::Barrier>,
    ) -> Result<Vec<Gap>> {
        let mut gaps = Vec::new();
        for &blocks::Break { first, last, cut } in breaks {
            let mut visible = BTreeMap::new();
            let mut active = Vec::new();
            for (slot, b) in self.f.bindings.iter().enumerate() {
                if !s.changes[slot].is_empty() && b.declared.last < first && first <= b.scope.last {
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
                if !(from < cut && (cut, file.lines[first - 1]) <= until) {
                    continue;
                }
                let x = s.loans[&demand.issue].owner;
                if s.retired.get(&x).is_some_and(|&at| at < cut) {
                    continue;
                }
                if let Holder::Named { slot, .. } = demand.by {
                    ensure!(active.binary_search(&slot).is_ok(), "inactive keeper");
                }
                waiting.entry(x).or_default().push(demand);
            }
            let mut slots = Vec::new();
            for &slot in &active {
                let b = &self.f.bindings[slot];
                let current = visible[&b.name];
                let visible = current == slot;
                let demands = waiting.remove(&slot).unwrap_or_default();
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
                    Loss::Close(owner) => active.binary_search(&owner).is_err(),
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
                    read,
                    exclusive: write && b.mutable,
                    through,
                    take,
                    assign,
                });
            }
            ensure!(waiting.is_empty(), "loan without a live owner");
            gaps.push(Gap {
                first,
                last,
                cut,
                active,
                slots,
            });
        }
        Ok(gaps)
    }

    // Two backwards questions. Which *loans* still have an end
    // after the reservation? Which earlier *receipts* still have
    // a use? A copied address can change only the second answer.
    pub(super) fn reservations(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        ends: &[LoanEnd],
        arguments: &BTreeMap<Id, Waiting>,
        enclosed: &BTreeMap<Id, history::Held>,
    ) -> Result<BTreeMap<Id, Vec<Id>>> {
        let f = self.f;
        let mut expected = BTreeMap::new();
        for (&id, loan) in &s.loans {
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
                ensure!(
                    end.last().is_some_and(|u| id < u.after && u.after < use_at),
                    "reservation must outlast the shared borrow"
                );
                earlier.insert(
                    end.issue,
                    end.last().context("choice inside reservation")?.after,
                );
            }
            let mut seen = BTreeSet::new();
            let mut by_slot = BTreeMap::new();
            for (&receipt, r) in s.references.range(..id) {
                let Some(at) = s.last.get(&receipt).copied() else {
                    continue;
                };
                if at <= id {
                    continue;
                }
                for issue in s.required(&r.origin)? {
                    if s.loans[&issue].owner != loan.owner {
                        continue;
                    }
                    ensure!(
                        earlier.get(&issue).is_some_and(|&end| at <= end)
                            && matches!(f.bindings[r.slot].ty, Kind::Shared(_)),
                        "wrong reader at reservation"
                    );
                    // One name can hold two loans of the receiver.
                    by_slot.insert(r.slot, receipt);
                    seen.insert(issue);
                }
            }
            for (&receipt, held) in enclosed.range(..id) {
                let Holder::Named { slot, .. } = held.by else {
                    continue;
                };
                if held.last <= id {
                    continue;
                }
                for issue in &held.issues {
                    if let Some(&until) = earlier.get(issue) {
                        ensure!(
                            held.last <= until
                                && by_slot.insert(slot, receipt).is_none_or(|p| p == receipt),
                            "conflicting earlier receipts"
                        );
                        seen.insert(*issue);
                    }
                }
            }
            ensure!(
                seen.iter().eq(earlier.keys()),
                "loan without a reader at reservation"
            );
            if by_slot.is_empty() {
                continue;
            }
            expected.insert(id, by_slot.into_values().collect());
        }
        Ok(expected)
    }
}
