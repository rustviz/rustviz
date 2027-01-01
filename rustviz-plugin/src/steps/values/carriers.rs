//! Source prediction. Each pointer has a unique supplier. Its use
//! requires every issue on that path, even beyond an intervening
//! base's last use. A possible extra use asks a different question.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::BTreeMap;

#[derive(Default)]
struct Conflicts {
    // An ordinary read and a reservation obstruct only the active
    // mutable loans. Activation or a move obstructs both lists.
    shared: Vec<Id>,
    exclusive: Vec<Id>,
}

impl Conflicts {
    fn access(&mut self, losses: &mut BTreeMap<Id, (Id, Loss)>, at: Id, cause: Loss) {
        let mut close = |id| {
            losses.insert(id, (at, cause));
        };
        self.exclusive.drain(..).for_each(&mut close);
        // Update stands for the implicit read. The following
        // assignment will discharge the remaining shared loans.
        if !matches!(
            cause,
            Loss::Read(_) | Loss::Update(_) | Loss::SharedBorrow(_) | Loss::Reservation(_)
        ) {
            self.shared.drain(..).for_each(close);
        }
    }
}

pub(super) fn predict(
    f: &Function,
    events: &[Event],
    closes: &[Close],
    forwarded: BTreeMap<Id, Vec<Forward>>,
) -> Check<Shared> {
    let mut shared = Shared {
        forwarded,
        ..Shared::default()
    };
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| matches!(e.action, Borrow { .. }))
    {
        return Ok(shared);
    }
    let mut latest = vec![None; f.bindings.len()];
    // A use by name cannot reach a receipt once it gives up this
    // slot, whether or not that change involves a destructor.
    let mut removed = BTreeMap::new();
    let mut pending: Vec<Conflicts> = (0..latest.len()).map(|_| Conflicts::default()).collect();
    let mut losses = BTreeMap::new();
    let mut operands = BTreeMap::new();
    let mut final_use = BTreeMap::new();
    let mut retired = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let (slot, receipt) = match &e.action {
            Borrow {
                source,
                receipt,
                access,
            } => {
                let watching = &mut pending[source.slot];
                match access.kind {
                    BorrowKind::Shared => {
                        watching.access(&mut losses, id, Loss::SharedBorrow(id));
                        watching.shared.push(id);
                    }
                    BorrowKind::Mutable => {
                        watching.access(&mut losses, id, Loss::Borrow(id));
                        watching.exclusive.push(id);
                    }
                    BorrowKind::Reserved => watching.access(&mut losses, id, Loss::Reservation(id)),
                }
                let parent = if access.through {
                    let supplier = shared.references.get(receipt).ok_or(Error::Carrier)?;
                    if supplier.slot != source.slot {
                        return Err(Error::Carrier);
                    }
                    match supplier.origin {
                        Origin::Issue(k) => Some(k),
                        Origin::Parameter(_) => None,
                        Origin::Literal => return Err(Error::Carrier),
                    }
                } else {
                    None
                };
                shared.loans.insert(
                    id,
                    Loan {
                        owner: source.slot,
                        receipt: *receipt,
                        parent,
                    },
                );
                operands.insert(id, Origin::Issue(id));
                // A reborrow uses the old pointer now, even if no
                // other binding ever receives the new address.
                if parent.is_none() {
                    continue;
                }
                (source.slot, *receipt)
            }
            Complete { call } => {
                let Call { args, format, .. } = &events[*call].action else {
                    return Err(Error::Carrier);
                };
                for input in args {
                    let Input::From(operand) = *input else {
                        continue;
                    };
                    let Some(&Origin::Issue(issue)) = operands.get(&operand) else {
                        continue;
                    };
                    let by = Holder::Argument {
                        operand,
                        call: *call,
                    };
                    let mut through = None;
                    if let Borrow {
                        source,
                        receipt,
                        access,
                    } = events[operand].action
                    {
                        if access.kind == BorrowKind::Reserved {
                            pending[source.slot].access(
                                &mut losses,
                                *call,
                                Loss::Activation(*call),
                            );
                        }
                        if !access.through && f.bindings[source.slot].ty.is_reference() {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            if let Origin::Issue(inner) = r.origin {
                                through = Some(inner)
                            }
                        }
                    } else if format.is_some() {
                        return Err(Error::Carrier);
                    }
                    let waiting = Waiting {
                        issue,
                        call: *call,
                        through,
                    };
                    shared.arguments.insert(operand, waiting);
                    for k in shared.kept(waiting) {
                        final_use.insert(k, (id, by));
                    }
                }
                continue;
            }
            Drop {
                cause: Cause::Replace(slot),
                value,
            } => {
                if latest[*slot].take() != Some(*value) {
                    return Err(Error::Carrier);
                }
                removed.insert(*value, id);
                pending[*slot].access(&mut losses, id, Loss::Replace(id));
                continue;
            }
            Enter { slot }
            | Write {
                target: Place { slot, .. },
                ..
            } => {
                let slot = *slot;
                if let Some(old) = latest[slot].replace(id) {
                    if f.bindings[slot].ty.is_reference() || f.bindings[slot].ty.needs_drop() {
                        return Err(Error::Carrier);
                    }
                    removed.insert(old, id);
                    pending[slot].access(&mut losses, id, Loss::Replace(id));
                }
                if !f.bindings[slot].ty.is_reference() {
                    continue;
                }
                let origin = match e.action {
                    Enter { .. } => Origin::Parameter(slot),
                    Write {
                        input: Input::Constant,
                        ..
                    } if f.bindings[slot].ty == Kind::STR => Origin::Literal,
                    Write {
                        input: Input::From(k),
                        ..
                    } => *operands.get(&k).ok_or(Error::Carrier)?,
                    _ => return Err(Error::Carrier),
                };
                shared.references.insert(id, Reference::new(slot, origin));
                (slot, id)
            }
            Read {
                source,
                receipt,
                mode,
            } => {
                let slot = source.slot;
                let loss = match mode {
                    Mode::Move => {
                        if latest[slot].take() != Some(*receipt) {
                            return Err(Error::Carrier);
                        }
                        removed.insert(*receipt, id);
                        Loss::Move(id)
                    }
                    Mode::Copy | Mode::Share => Loss::Read(id),
                    Mode::Update => Loss::Update(id + 2), // one primitive update, paid at its store
                };
                pending[slot].access(&mut losses, id, loss);
                let Some(r) = shared.references.get(receipt) else {
                    continue;
                };
                operands.insert(id, r.origin);
                (slot, *receipt)
            }
            Load {
                source,
                receipt,
                implicit,
                ..
            } => {
                let loss = if *implicit {
                    Loss::Update(id + 2)
                } else {
                    Loss::Read(id)
                };
                pending[source.slot].access(&mut losses, id, loss);
                (source.slot, *receipt)
            }
            Store {
                target, receipt, ..
            }
            | DropThrough { target, receipt } => {
                pending[target.slot].access(&mut losses, id, Loss::Replace(id));
                (target.slot, *receipt)
            }
            Inspect { slot, receipt } if f.bindings[*slot].ty.is_reference() => (*slot, *receipt),
            Retire { slot } => {
                retired.insert(*slot, id);
                continue;
            }
            _ => continue,
        };
        let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
        if r.slot != slot {
            return Err(Error::Carrier);
        }
        if let Origin::Issue(head) = r.origin {
            for issue in shared.lineage(head) {
                final_use.insert(issue, (id, Holder::Named { slot, receipt }));
            }
        }
    }
    super::enclosed::requirements(f, events, &mut shared)?;
    super::enclosed::extend(events, &shared, &mut final_use);
    if final_use.keys().ne(shared.loans.keys()) {
        return Err(Error::Carrier);
    }
    // Cap each issue independently. Leaving the parent pointer's
    // storage does not sever an ancestor's link to a surviving child.
    for (issue, (mut after, mut by)) in final_use {
        let slot = shared.loans[&issue].owner;
        if let Some(&end) = retired.get(&slot).filter(|&&end| end < after) {
            by = Holder::Storage { slot, last: after };
            after = end;
        }
        shared.ends.push(LoanEnd { issue, after, by });
    }
    shared.ends.sort_by_key(|end| (end.after, end.issue));

    let mut ends = vec![events.len(); latest.len()];
    for c in closes {
        for &s in &c.slots {
            ends[s] = c.cut
        }
    }
    // A dormant receipt can be used again only if the *whole*
    // derivation can be extended. Consider the first conflict on
    // each link, including the death of a direct owner.
    let mut barriers = vec![];
    for (&id, r) in &shared.references {
        let Origin::Issue(head) = r.origin else {
            continue;
        };
        if latest[r.slot] != Some(id) {
            continue;
        }
        let obstacle = shared
            .lineage(head)
            .filter_map(|k| {
                let owner = shared.loans[&k].owner;
                if let Some(&(at, cause)) = losses.get(&k) {
                    (at < ends[r.slot]).then_some(((at, true), k, cause))
                } else if !f.bindings[owner].ty.is_reference()
                    && f.bindings[owner].scope.end < f.bindings[r.slot].scope.end
                {
                    Some(((ends[owner], false), k, Loss::Close(owner)))
                } else {
                    None
                }
            })
            .min_by_key(|&(when, ..)| when);
        if let Some((_, issue, cause)) = obstacle {
            barriers.push((id, issue, cause))
        }
    }
    for (id, issue, cause) in barriers {
        shared
            .references
            .get_mut(&id)
            .unwrap()
            .obstruct(issue, cause);
    }
    super::enclosed::obstructions(f, events, &mut shared, closes, &losses, &removed);
    // Intermediates on the way to a direct installation are never
    // live at an editable cut. They establish continuity only.
    shared
        .enclosed
        .retain(|&k, held| !matches!(held.by, Holder::Named{receipt,..} if receipt!=k));
    Ok(shared)
}

// Follow suppliers even when an intermediate pointer was moved
// or its name is no longer in scope. Shared inputs need not be
// distinct. No mutable target can alias another input in use.
fn referent(shared: &Shared, mut receipt: Id) -> Check<usize> {
    loop {
        let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
        match r.origin {
            Origin::Parameter(s) => return Ok(s),
            Origin::Literal => return Err(Error::Carrier),
            Origin::Issue(k) => {
                let loan = &shared.loans[&k];
                if !shared.references.contains_key(&loan.receipt) {
                    return Ok(loan.owner);
                }
                if loan.receipt >= receipt {
                    return Err(Error::Carrier);
                }
                receipt = loan.receipt
            }
        }
    }
}

// A slot receipt answers "is it initialized?". A different history
// answers "what is there now?". Only an ordinary write starts both
// at once. Dereferences and opaque calls leave both slots occupied.
pub(super) fn contents(f: &Function, events: &[Event], shared: &mut Shared) -> Check<()> {
    let mut versions = vec![None; f.bindings.len()];
    for (id, e) in events.iter().enumerate() {
        let at = |root: usize| -> Check<Contents> {
            Ok(Contents {
                root,
                since: versions[root].ok_or(Error::Carrier)?,
            })
        };
        match &e.action {
            Enter { slot }
            | Write {
                target: Place { slot, .. },
                ..
            } => versions[*slot] = Some(id),
            Load { receipt, .. } | DropThrough { receipt, .. } | Store { receipt, .. } => {
                let root = referent(shared, *receipt)?;
                shared.contents.insert(id, at(root)?);
                if matches!(e.action, Store { .. }) {
                    versions[root] = Some(id);
                }
            }
            Call { args, .. } => {
                let mut granted = vec![];
                for input in args {
                    let Input::From(k) = *input else { continue };
                    let root = match events[k].action {
                        Borrow {
                            source,
                            receipt,
                            access,
                        } if access.kind != BorrowKind::Shared
                            && !shared.weakens(k)
                            && !e.action.saved_pointer(k) =>
                        {
                            if access.through {
                                referent(shared, receipt)?
                            } else {
                                source.slot
                            }
                        }
                        Read {
                            source,
                            receipt,
                            mode: Mode::Move,
                        } if f.bindings[source.slot].ty.is_mutable_reference() => {
                            referent(shared, receipt)?
                        }
                        _ => continue,
                    };
                    granted.push(at(root)?)
                }
                if !granted.is_empty() {
                    for c in &granted {
                        if versions[c.root].replace(id) != Some(c.since) {
                            return Err(Error::Carrier);
                        }
                    }
                    shared.writable.insert(id, granted);
                }
            }
            Read {
                source: Place { slot, .. },
                receipt,
                ..
            }
            | Drop {
                value: receipt,
                cause: Cause::Exit(slot) | Cause::Replace(slot),
            } if !f.bindings[*slot].ty.is_reference() => {
                let c = at(*slot)?;
                if c.since != *receipt {
                    shared.contents.insert(id, c);
                }
                if !matches!(
                    e.action,
                    Read {
                        mode: Mode::Copy | Mode::Update,
                        ..
                    }
                ) {
                    versions[*slot] = None
                }
            }
            _ => {}
        }
    }
    Ok(())
}
