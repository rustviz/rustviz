//! Answer every question at every edit. The order, multiplicity
//! and identity of the keepers matter even when removing a name
//! would leave all the boolean answers unchanged.
use super::*;
use crate::steps::history::Family;
use chains::{Need, Sources};

impl Basis<'_> {
    pub(super) fn gaps(
        &self,
        file: &File,
        breaks: &[blocks::Break],
        s: &Sources,
        keepers: &[Need],
        children: &[Vec<members::Child>],
    ) -> Result<Vec<Gap>> {
        let mut gaps = Vec::new();
        for &blocks::Break {
            first,
            last,
            inline,
            cut,
        } in breaks
        {
            let mut visible = BTreeMap::new();
            let mut active = Vec::new();
            for (slot, b) in self.f.bindings.iter().enumerate() {
                let live = match inline {
                    Some(p) => b.declared.end <= p && p < b.scope.end,
                    None => b.declared.last < first && first <= b.scope.last,
                };
                if b.subject.is_none() && live && !s.changes[slot].is_empty() {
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
                let demands = waiting.remove(&slot).unwrap_or_default();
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
                        Loss::Close(owner) => active.binary_search(&owner).is_err(),
                    });

                // A deep access conflicts with either kind of place.
                // Only a loan on the slot blocks shallow assignment.
                let mut blocked = false;
                let mut direct = false;
                for d in &demands {
                    let Action::Borrow {
                        access,
                        receipt,
                        ref field,
                        ..
                    } = self.events[d.issue].action
                    else {
                        bail!("missing issue at break");
                    };
                    let held = match field {
                        None => Some(receipt) == full,
                        Some(_) if access.through => Some(receipt) == full,
                        Some(selection) => {
                            children[slot]
                                .get(selection.index)
                                .context("keeper on a missing member")?
                                .before(cut)?
                                == State::Full(receipt)
                        }
                    };
                    ensure!(held && invalid.is_none(), "loan on an unavailable value");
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
                // The demand above belongs to the root, even when
                // the root is partial. For a child re-read the
                // issuance itself. An address of a sibling cannot
                // block this child. A root address always reaches it.
                let mut fields = Vec::new();
                let writable = match b.ty {
                    Kind::Shared(_) => false,
                    Kind::Mutable(_) => true,
                    Kind::Value(_) => b.mutable,
                };
                for (index, member) in b.members.iter().enumerate() {
                    let child = children[slot].get(index);
                    ensure!(
                        child.is_some() == matches!(b.ty, Kind::Value(_)),
                        "move path behind a reference"
                    );
                    let here = match child {
                        Some(c) => c.before(cut)?,
                        None => state,
                    };
                    let mut relevant = Vec::new();
                    let mut readable = visible
                        && invalid.is_none()
                        && !b.members.sum()
                        && member.visible
                        && matches!(here, State::Full(_));
                    for d in &demands {
                        let Action::Borrow {
                            ref field, access, ..
                        } = self.events[d.issue].action
                        else {
                            bail!("missing field issue")
                        };
                        if field
                            .as_ref()
                            .is_some_and(|s| s.path.iter().zip(&member.path).any(|(x, y)| x != y))
                        {
                            continue;
                        }
                        relevant.push(*d);
                        if access.kind == BorrowKind::Mutable {
                            readable = false;
                        }
                    }
                    let free = relevant.is_empty();
                    let take = member.moves().then(|| {
                        readable && free && members::boundary(b, index).is_none() && matches!(here,State::Full(k) if child.is_some_and(|c| !c.needed(k,cut)))
                    });
                    let installed = if child.is_none() || member.path.len() == 1 {
                        matches!(state, State::Full(_) | State::Partial(_))
                    } else {
                        let path = &member.path[..member.path.len() - 1];
                        let parent = b
                            .members
                            .iter()
                            .position(|m| m.path == path)
                            .context("missing parent")?;
                        matches!(
                            children[slot][parent].before(cut)?,
                            State::Full(_) | State::Partial(_)
                        )
                    };
                    fields.push(Answer {
                        fields: vec![],
                        state: here,
                        demands: relevant,
                        hidden_by: (!visible).then_some(current),
                        invalid,
                        interference: None,
                        read: readable,
                        exclusive: readable && writable && free,
                        through: None,
                        take,
                        assign: visible
                            && !b.members.sum()
                            && member.visible
                            && free
                            && writable
                            && invalid.is_none()
                            && installed,
                    });
                }
                slots.push(Answer {
                    fields,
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
            // A restriction on a temporary must reach its unique
            // receipt. A move from a sibling can intervene.
            for (&slot, demands) in &waiting {
                let b = self.f.bindings.get(slot).context("no live owner")?;
                let point = inline.unwrap_or(file.lines[first - 1]);
                ensure!(
                    b.subject.is_some() && b.declared.end <= point && point < b.scope.end,
                    "loan without a live owner"
                );
                let changes = &s.changes[slot];
                let [(k, State::Full(id)), ..] = changes.as_slice() else {
                    bail!("missing subject installation")
                };
                let n = changes.partition_point(|&(i, _)| i < cut);
                ensure!(
                    matches!(changes[..n].last(), Some((_, State::Full(v)|State::Partial(v))) if v==id),
                    "subject no longer present"
                );
                for d in demands {
                    ensure!(
                        *k < d.issue
                            && d.issue < cut
                            && matches!(self.events[d.issue].action,
                            Action::Borrow{source,receipt,access,..}
                            if access.through==b.ty.is_reference() && source.slot==slot && receipt==*id),
                        "wrong active borrow"
                    );
                }
            }
            gaps.push(Gap {
                subjects: waiting,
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
            for end in ends {
                let issue = end.issue;
                if issue < at
                    && end.at(turns) >= family::operation(at)
                    && (s.loans[&issue].owner == slot || bases.contains(&issue))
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
        keepers: &[Need],
        children: &[Vec<members::Child>],
    ) -> Result<BTreeMap<Id, Vec<Demand>>> {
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
                if !prior
                    .place()
                    .overlaps(loan.place(), &f.bindings[loan.owner].members)
                {
                    continue;
                }
                let held = match prior.field {
                    Some(i) if matches!(f.bindings[prior.owner].ty, Kind::Value(_)) => {
                        children[prior.owner]
                            .get(i)
                            .context("missing prior address")?
                            .before(id)?
                            == State::Full(prior.receipt)
                    }
                    _ => {
                        let states = &s.changes[prior.owner];
                        let n = states.partition_point(|&(at, _)| at < id);
                        n > 0 && states[n - 1].1 == State::Full(prior.receipt)
                    }
                };
                ensure!(
                    held && matches!(self.events[end.issue].action,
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
                    || !s.loans[&issue]
                        .place()
                        .overlaps(loan.place(), &f.bindings[loan.owner].members)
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
