//! Each receipt has one supplier. Using the value can require many loans.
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

pub(super) type Hits = BTreeMap<Id, (Id, Loss)>;

#[derive(Default)]
pub(super) struct ConflictsAt {
    pub hits: Hits,
    pub removed: BTreeMap<Id, Id>,
}

pub(super) fn predict(
    f: &Function,
    events: &[Event],
    closes: &[Close],
    forwarded: BTreeMap<Id, Vec<Forward>>,
) -> Check<(Shared, ConflictsAt)> {
    let mut shared = Shared {
        forwarded,
        ..Shared::default()
    };
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| {
            matches!(e.action, Borrow { .. } | Lend { .. })
                || matches!(&e.action, Call { result, .. } if result.is_reference())
        })
    {
        return Ok((shared, ConflictsAt::default()));
    }
    let mut latest = vec![None; f.bindings.len()];
    let mut replaced = BTreeMap::new();
    // A use by name cannot reach a receipt once it gives up this
    // slot, whether or not that change involves a destructor.
    let mut removed = BTreeMap::new();
    let mut pending: Vec<Conflicts> = (0..latest.len()).map(|_| Conflicts::default()).collect();
    let mut losses = BTreeMap::new();
    let mut operands = BTreeMap::new();
    // The formatter takes an address inside its private package.
    // The package has its own lifetime proof at the sink.
    let printed = events
        .iter()
        .filter_map(|e| match &e.action {
            Call {
                args,
                format: Some(_),
                ..
            } => Some(args),
            _ => None,
        })
        .flatten()
        .filter_map(|a| match a {
            Input::From(k) => Some(*k),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    for (id, e) in events.iter().enumerate() {
        let (slot, receipt) = match &e.action {
            Lend { value, .. } if !printed.contains(&id) => {
                if matches!(&events[*value].action, Call {result,..} | Build {result,..} if result.marked_result())
                {
                    shared
                        .loans
                        .insert(id, Loan::temporary(f.bindings.len(), *value));
                    operands.insert(id, Origin::Issue(id));
                } else {
                    operands.insert(id, Origin::Literal);
                }
                continue;
            }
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
                let parents = if access.through {
                    let supplier = shared.references.get(receipt).ok_or(Error::Carrier)?;
                    if supplier.slot != source.slot {
                        return Err(Error::Carrier);
                    }
                    match supplier.origin {
                        Origin::Issue(k) => vec![k],
                        Origin::Parameter(_) => vec![],
                        Origin::Result(call)
                            if f.bindings[source.slot].ty.is_mutable_reference() =>
                        {
                            let inputs = &shared.results[&call];
                            if inputs.is_empty() {
                                return Err(Error::Carrier);
                            }
                            inputs.clone()
                        }
                        Origin::Literal | Origin::Result(_) | Origin::Element(_) => {
                            return Err(Error::Carrier)
                        }
                    }
                } else {
                    vec![]
                };
                shared.loans.insert(
                    id,
                    Loan {
                        owner: source.slot,
                        receipt: *receipt,
                        parents,
                    },
                );
                operands.insert(id, Origin::Issue(id));
                // A reborrow uses the old pointer now, even if no
                // other binding ever receives the new address.
                continue;
            }
            Compute {
                result,
                operator: Operator::CopyElement,
                ..
            } if result.is_reference() => {
                let call = e.action.reference_element().ok_or(Error::Carrier)?;
                operands.insert(id, Origin::Element(call));
                // All debts come through the inner position. An
                // element supplies no loan on the list to its user.
                shared.contributing.insert(id, BTreeSet::new());
                continue;
            }
            Complete { call } => {
                let Call { args, .. } = &events[*call].action else {
                    return Err(Error::Carrier);
                };
                for input in args {
                    let Input::From(operand) = *input.address(events) else {
                        continue;
                    };
                    let Some(value) = operands.get(&operand) else {
                        continue;
                    };
                    let mut issues = value.issues(&shared.results).to_vec();
                    if let Borrow {
                        source,
                        receipt,
                        access,
                    } = events[operand].action
                    {
                        if access.kind == BorrowKind::Reserved {
                            let conflicts = &mut pending[source.slot];
                            conflicts.access(&mut losses, *call, Loss::Activation(*call));
                            // From activation this same issue restricts
                            // even a read. A new value of the source slot
                            // cannot conflict with its former pointee.
                            if latest[source.slot] == Some(receipt) {
                                conflicts.exclusive.push(operand);
                            }
                        }
                        if !access.through
                            && f.bindings
                                .get(source.slot)
                                .is_some_and(|b| b.ty.is_reference())
                        {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            issues.extend(r.origin.issues(&shared.results));
                        }
                    }
                    if issues.is_empty() {
                        continue;
                    }
                    let waiting = Waiting {
                        issues,
                        call: *call,
                    };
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
                for route in RequiredInput::direct(requires) {
                    match args.get(route.position).map(|a| a.address(events)) {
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
                let old = latest[slot].replace(id);
                if let Some(prior) = old {
                    removed.insert(prior, id);
                }
                if !f.bindings[slot].ty.is_reference() {
                    if old.is_some() {
                        if f.bindings[slot].ty.needs_drop() {
                            return Err(Error::Carrier);
                        }
                        pending[slot].access(&mut losses, id, Loss::Replace(id));
                    }
                    if let Write {
                        input: Input::From(call),
                        target,
                        ..
                    } = e.action
                    {
                        if shared.results.contains_key(&call) {
                            if call >= id
                                || target.token != f.bindings[slot].token
                                || !matches!((&events[call].action,&f.bindings[slot].ty),
                                (Call { result: Kind::Shared(t), .. }, Kind::Value(v)) if t == v)
                            {
                                return Err(Error::Carrier);
                            }
                        }
                    }
                    continue;
                }
                // Assignment to the pointer is shallow. Future
                // accesses through it concern a different base.
                pending[slot] = Conflicts::default();
                if let Some(prior) = old {
                    replaced.insert(prior, id);
                }
                let origin = match e.action {
                    Enter { .. } => Origin::Parameter(slot),
                    Write {
                        input: Input::Constant,
                        ..
                    } if f.bindings[slot].ty.literal_address() => Origin::Literal,
                    Write {
                        input: Input::From(k),
                        ..
                    } => match &events[k].action {
                        Call { result, .. }
                            if result.inner_lifetimes().len()
                                == 1 + f.bindings[slot].ty.inner_lifetimes().len() =>
                        {
                            if k >= id || !result.is_reference() {
                                return Err(Error::Carrier);
                            }
                            Origin::Element(k)
                        }
                        _ => *operands.get(&k).ok_or(Error::Carrier)?,
                    },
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
            } if f.result.is_reference() => {
                let origin = operands.get(k).ok_or(Error::Carrier)?;
                // A saved address retains the loans of earlier names.
                // Check the head's permission and every chain to an input.
                if f.result.is_mutable_reference()
                    && matches!(*origin,
                    Origin::Issue(i) if shared.weakens(i) ||
                        !matches!(events[i].action, Borrow { access, .. } if access.kind != BorrowKind::Shared))
                {
                    return Err(Error::Carrier);
                }
                shared.returned = shared.obligations(*origin);
                for &issue in &shared.returned {
                    if !matches!(events[issue].action, Borrow { source, receipt, access }
                        if access.through && shared.references.get(&receipt).is_some_and(|r|
                            r.slot == source.slot && (!shared.loans[&issue].parents.is_empty()
                            || matches!(r.origin, Origin::Parameter(s) if s < f.parameters))))
                    {
                        return Err(Error::Carrier);
                    }
                }
                continue;
            }
            _ => continue,
        };
        let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
        if r.slot != slot {
            return Err(Error::Carrier);
        }
    }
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
        let until = if let Some(&at) = replaced.get(&id) {
            at
        } else if latest[r.slot] == Some(id) {
            ends[r.slot]
        } else {
            continue; // consumed by a move
        };
        let mut conflicts = BTreeMap::new();
        let mut first = None;
        for k in shared.required(&r.origin) {
            let owner = shared.loans[&k].owner;
            // A close at cut i precedes event i. At a common brace
            // the last declared owner goes out of scope first.
            let (order, cause) = match losses.get(&k) {
                Some(&(at, cause)) if at < until => ((at, true, 0), cause),
                None if owner < f.bindings.len()
                    && !f.bindings[owner].ty.is_reference()
                    && ends[owner] <= until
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
    Ok((
        shared,
        ConflictsAt {
            hits: losses,
            removed,
        },
    ))
}

// A slot receipt answers "is it initialized?". A different history
// answers "what is there now?". Only an ordinary write starts both
// at once. Dereferences and opaque calls leave both slots occupied.
pub(super) fn contents(f: &Function, events: &[Event], shared: &mut Shared) -> Check<()> {
    let mut versions = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let at = |place: Object| -> Check<Contents> {
            Ok(Contents {
                root: place.slot(),
                since: *versions.get(&place).ok_or(Error::Carrier)?,
            })
        };
        match &e.action {
            Enter { slot } => {
                versions.insert(Object::Binding(*slot), id);
            }
            Write { target, .. } if !f.bindings[target.slot].ty.is_reference() => {
                versions.insert(Object::Binding(target.slot), id);
            }
            Write { .. } => {
                if let Some(place @ Object::Result { .. }) = shared.object(id) {
                    versions.entry(place).or_insert(id);
                }
            }
            Load { receipt, .. } if matches!(shared.references.get(receipt),Some(r) if r.origin==Origin::Literal) =>
                {}
            Load { receipt, .. } | DropThrough { receipt, .. } | Store { receipt, .. } => {
                let root = shared.object(*receipt).ok_or(Error::Carrier)?;
                shared.contents.insert(id, at(root)?);
                if matches!(e.action, Store { .. }) {
                    versions.insert(root, id);
                }
            }
            Call { args, .. } => {
                let mut granted = vec![];
                for input in args {
                    let Input::From(k) = *input.address(events) else {
                        continue;
                    };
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
                                shared.object(receipt).ok_or(Error::Carrier)?
                            } else {
                                Object::Binding(source.slot)
                            }
                        }
                        Read {
                            source,
                            receipt,
                            mode: Mode::Move,
                        } if f.bindings[source.slot].ty.is_mutable_reference() => {
                            shared.object(receipt).ok_or(Error::Carrier)?
                        }
                        _ => continue,
                    };
                    granted.push((root, at(root)?))
                }
                if !granted.is_empty() {
                    for &(place, c) in &granted {
                        if versions.insert(place, id) != Some(c.since) {
                            return Err(Error::Carrier);
                        }
                    }
                    shared
                        .writable
                        .insert(id, granted.into_iter().map(|(_, c)| c).collect());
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
                let c = at(Object::Binding(*slot))?;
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
                    versions.remove(&Object::Binding(*slot));
                }
            }
            _ => {}
        }
    }
    Ok(())
}
