//! A value has one supplier. Using the value can require many loans.
//! Follow the written positions selected by the signature, independently
//! of the compiler's inferred regions and actual loan sets.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::{BTreeMap, BTreeSet};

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
        && !events.iter().any(|e| {
            matches!(e.action, Borrow { .. })
                || matches!(&e.action, Call { result, .. } if result.is_reference())
        })
    {
        return Ok(shared);
    }
    let mut latest = vec![None; f.bindings.len()];
    // A use by name cannot reach a receipt once it gives up this
    // slot, whether or not that change involves a destructor.
    let mut removed = BTreeMap::new();
    // A borrowed temporary also has a slot, after the named ones.
    let mut pending: Vec<Conflicts> = (0..latest.len() + f.discards.len())
        .map(|_| Conflicts::default())
        .collect();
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
                let watching = pending.get_mut(source.slot).ok_or(Error::Carrier)?;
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
                        Origin::Result(call)
                            if f.bindings[source.slot].ty.is_mutable_reference() =>
                        {
                            let [parent] = shared.results[&call][..] else {
                                return Err(Error::Carrier);
                            };
                            Some(parent)
                        }
                        Origin::Literal | Origin::Result(_) => return Err(Error::Carrier),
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
                    let Some(value) = operands.get(&operand) else {
                        continue;
                    };
                    let by = Holder::Argument {
                        operand,
                        call: *call,
                    };
                    let mut issues = value.issues(&shared.results).to_vec();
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
                        if !access.through
                            && f.bindings
                                .get(source.slot)
                                .is_some_and(|b| b.ty.is_reference())
                        {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            issues.extend(r.origin.issues(&shared.results));
                        }
                    } else if format.is_some() {
                        return Err(Error::Carrier);
                    }
                    if issues.is_empty() {
                        continue;
                    }
                    let waiting = Waiting {
                        issues,
                        call: *call,
                    };
                    for k in shared.kept(&waiting) {
                        final_use.insert(k, (id, by));
                    }
                    shared.arguments.insert(operand, waiting);
                }
                continue;
            }
            Call {
                args,
                result,
                requires,
                ..
            } if result.is_reference() => {
                let mut needs = BTreeSet::new();
                let mut leaves = BTreeSet::new();
                for route in requires {
                    match args.get(route.position) {
                        Some(Input::Constant) => {} // a string literal
                        Some(Input::From(k)) => {
                            let origin = operands.get(k).ok_or(Error::Carrier)?;
                            needs.extend(origin.issues(&shared.results));
                            leaves.extend(shared.contributors(*k));
                        }
                        _ => return Err(Error::Carrier),
                    }
                }
                shared.results.insert(id, needs.into_iter().collect());
                shared.contributing.insert(id, leaves);
                operands.insert(id, Origin::Result(id));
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
                    if let Write {
                        input: Input::From(call),
                        target,
                    } = e.action
                    {
                        if let Some(issues) = shared.results.get(&call) {
                            if call + 1 != id
                                || target.token != f.bindings[slot].token
                                || !matches!((&events[call].action,&f.bindings[slot].ty),
                                (Call { result: Kind::Shared(t), .. }, Kind::Value(v)) if t == v)
                            {
                                return Err(Error::Carrier);
                            }
                            for &issue in issues {
                                final_use.insert(issue, (id, Holder::Element { call }));
                            }
                        }
                    }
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
                    Mode::Copy | Mode::Share | Mode::Discriminant | Mode::Field(_) => {
                        Loss::Read(id)
                    }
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
            Mention {
                source,
                former: Some(r),
                ..
            }
            | Mention {
                source,
                receipt: Some(r),
                ..
            } if shared.references.contains_key(r) => (source.slot, *r),
            Store {
                target, receipt, ..
            }
            | DropThrough { target, receipt } => {
                pending[target.slot].access(&mut losses, id, Loss::Replace(id));
                (target.slot, *receipt)
            }
            Inspect { slot, receipt } if f.bindings[*slot].ty.is_reference() => (*slot, *receipt),
            Return {
                input: Input::From(k),
            } if f.result.is_mutable_reference() => {
                if !matches!(events[*k].action, Borrow { source, access, .. }
                    if source.slot < f.parameters && access.through && access.kind == BorrowKind::Mutable)
                    || shared.returned.replace(*k).is_some()
                {
                    return Err(Error::Carrier);
                }
                continue;
            }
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
        for issue in shared.obligations(r.origin) {
            final_use.insert(issue, (id, Holder::Named { slot, receipt }));
        }
    }
    super::enclosed::requirements(f, events, &mut shared)?;
    super::enclosed::extend(events, &shared, &mut final_use);
    if final_use
        .keys()
        .ne(shared.loans.keys().filter(|&&k| Some(k) != shared.returned))
    {
        return Err(Error::Carrier);
    }
    // Cap each issue independently. Leaving the parent pointer's
    // storage does not sever an ancestor's link to a surviving child.
    for (issue, (mut after, mut by)) in final_use {
        let slot = shared.loans[&issue].owner;
        if let Some(&end) = retired.get(&slot).filter(|&&end| end < after) {
            by = Holder::Storage {
                slot,
                last: Requirement::Use(after),
            };
            after = end;
        }
        shared.ends.push(LoanEnd::used(issue, after, by));
    }
    shared.ends.sort_by_key(|end| (end.at(&[]), end.issue));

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
        if latest[r.slot] != Some(id) {
            continue;
        }
        let mut conflicts = BTreeMap::new();
        let mut first = None;
        for k in shared.required(&r.origin) {
            let owner = shared.loans[&k].owner;
            // A close at cut i precedes event i. At a common brace
            // the last declared owner goes out of scope first.
            let (order, cause) = match losses.get(&k) {
                Some(&(at, cause)) if at < ends[r.slot] => ((at, true, 0), cause),
                None if !f.bindings[owner].ty.is_reference()
                    && f.bindings[owner].scope.end < f.bindings[r.slot].scope.end =>
                {
                    ((ends[owner], false, usize::MAX - owner), Loss::Close(owner))
                }
                _ => continue,
            };
            conflicts.insert(k, cause);
            if first.is_none_or(|(old, _, _)| order < old) {
                first = Some((order, k, cause));
            }
        }
        if let Some((_, issue, cause)) = first {
            barriers.push((id, issue, cause, conflicts))
        }
    }
    for (id, issue, cause, conflicts) in barriers {
        let r = shared.references.get_mut(&id).unwrap();
        r.conflicts = conflicts.into_iter().collect();
        r.obstruct(issue, cause);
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
            // The first binding of the result names this history.
            // A copy or move of the pointer keeps that identity.
            Origin::Result(call) => {
                return shared
                    .references
                    .range(..=receipt)
                    .find(|(_, p)| p.origin == Origin::Result(call))
                    .map(|(_, p)| p.slot)
                    .ok_or(Error::Carrier)
            }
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
                        mode: Mode::Copy | Mode::Discriminant | Mode::Update,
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
