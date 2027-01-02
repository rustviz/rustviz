//! Each receipt has one supplier. Using the value can require many loans.
//! Follow the written positions selected by the signature, independently
//! of the compiler's inferred regions and actual loan sets.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Conflicts<'a> {
    members: &'a [Member],
    // An ordinary read and a reservation obstruct only the active
    // mutable loans. Activation or a move obstructs both lists.
    shared: Vec<(Id, Option<usize>)>,
    exclusive: Vec<(Id, Option<usize>)>,
}

impl Conflicts<'_> {
    fn access(&mut self, losses: &mut BTreeMap<Id, (Id, Loss)>, at: Id, cause: Loss) {
        self.touch(None, losses, at, cause)
    }

    fn touch(
        &mut self,
        field: Option<usize>,
        losses: &mut BTreeMap<Id, (Id, Loss)>,
        at: Id,
        cause: Loss,
    ) {
        let mut keep = |&(issue, child): &(Id, Option<usize>)| {
            if !self.members.meet(child, field) {
                return true;
            }
            losses.insert(issue, (at, cause));
            false
        };
        self.exclusive.retain(&mut keep);
        // Update stands for the implicit read. The following
        // assignment will discharge the remaining shared loans.
        if !matches!(
            cause,
            Loss::Read(_) | Loss::Update(_) | Loss::SharedBorrow(_) | Loss::Reservation(_)
        ) {
            self.shared.retain(keep);
        }
    }
}

pub(super) type Hits = BTreeMap<Id, (Id, Loss)>;

pub(super) fn predict(
    f: &Function,
    events: &[Event],
    closes: &[Close],
    parts: &Parts,
) -> Check<(Shared, Hits)> {
    let mut shared = Shared::default();
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| {
            matches!(e.action, Borrow { .. })
                || matches!(&e.action, Call { result, .. } if result.is_reference())
        })
    {
        return Ok((shared, Hits::new()));
    }
    let mut latest = vec![None; f.bindings.len()];
    let mut replaced = BTreeMap::new();
    let mut fields: Vec<_> = f
        .bindings
        .iter()
        .map(|b| vec![None; b.owned().len()])
        .collect();
    // Count *potential* obligations to detect the transition to
    // no glue. A destructor covers its children at the outer close
    // but each can still owe a separate payment on replacement.
    let component =
        |tree: &[Member], i: usize| tree[i].destructor() || tree.leaf(i) && tree[i].drops();
    let mut due = vec![0usize; f.bindings.len()];
    let mut pending: Vec<Conflicts> = f
        .bindings
        .iter()
        .map(|b| Conflicts {
            members: &b.members,
            shared: vec![],
            exclusive: vec![],
        })
        .collect();
    pending.extend((0..f.discards.len()).map(|_| Conflicts::default()));
    let mut losses = BTreeMap::new();
    let mut operands = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let (slot, receipt) = match &e.action {
            Borrow {
                source,
                receipt,
                access,
                field,
            } => {
                let watching = pending.get_mut(source.slot).ok_or(Error::Carrier)?;
                let child = field.as_ref().map(|f| f.index);
                let obstruction = match access.kind {
                    BorrowKind::Shared => Loss::SharedBorrow(id),
                    BorrowKind::Mutable => Loss::Borrow(id),
                    BorrowKind::Reserved => Loss::Reservation(id),
                };
                watching.touch(child, &mut losses, id, obstruction);
                match access.kind {
                    BorrowKind::Shared => watching.shared.push((id, child)),
                    BorrowKind::Mutable => watching.exclusive.push((id, child)),
                    BorrowKind::Reserved => {}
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
                        Origin::Literal | Origin::Result(_) => return Err(Error::Carrier),
                    }
                } else {
                    vec![]
                };
                shared.loans.insert(
                    id,
                    Loan {
                        owner: source.slot,
                        field: field.as_ref().map(|f| f.index),
                        receipt: *receipt,
                        parents,
                    },
                );
                operands.insert(id, Origin::Issue(id));
                continue;
            }
            Complete { call } => {
                let Call { args, format, .. } = &events[*call].action else {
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
                        ..
                    } = events[operand].action
                    {
                        if access.kind == BorrowKind::Reserved {
                            pending[source.slot].touch(
                                shared.loans[&operand].field,
                                &mut losses,
                                *call,
                                Loss::Activation(*call),
                            );
                        }
                        if format.is_some()
                            && !access.through
                            && f.bindings[source.slot].ty.is_reference()
                        {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            issues.extend(r.origin.issues(&shared.results));
                        }
                    } else if format.is_some()
                        && !matches!(
                            events[operand].action,
                            Read {
                                field: Some(_),
                                mode: Mode::Share,
                                ..
                            }
                        )
                    {
                        return Err(Error::Carrier);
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
                for route in requires {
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
                cause: Cause::Field { slot, index },
                value,
            } => {
                let members = f.bindings[*slot].owned();
                let tree = members.subtree(Some(*index));
                let count = tree
                    .clone()
                    .filter(|&i| component(members, i) && fields[*slot][i].is_some())
                    .count();
                if count == 0 || fields[*slot][*index] != Some(*value) {
                    return Err(Error::Carrier);
                }
                fields[*slot][tree].fill(None);
                due[*slot] = due[*slot].checked_sub(count).ok_or(Error::Carrier)?;
                pending[*slot].touch(Some(*index), &mut losses, id, Loss::Replace(id));
                continue;
            }
            WriteField { target, field, .. } => {
                let slot = target.slot;
                let members = f.bindings[slot].owned();
                let tree = members.subtree(Some(field.index));
                if latest[slot].is_none() {
                    return Err(Error::Carrier);
                }
                for i in tree {
                    let old = fields[slot][i].replace(id);
                    if component(members, i) {
                        if old.is_some() {
                            return Err(Error::Carrier);
                        }
                        due[slot] += 1;
                    }
                }
                pending[slot].touch(Some(field.index), &mut losses, id, Loss::Replace(id));
                continue;
            }
            Drop {
                cause: Cause::Replace(slot),
                value,
            } => {
                if latest[*slot].take() != Some(*value) || due[*slot] == 0 {
                    return Err(Error::Carrier);
                }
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
                if old.is_some() && !f.bindings[slot].ty.is_reference() {
                    // A partial owner can still have an installation
                    // after its last field needing glue has moved.
                    if due[slot] != 0 {
                        return Err(Error::Carrier);
                    }
                    pending[slot].access(&mut losses, id, Loss::Replace(id));
                }
                let b = &f.bindings[slot];
                fields[slot].fill(Some(id));
                due[slot] = if b.owned().sum() {
                    // A variant is charged on the one installation,
                    // possibly on only some private trails.
                    usize::from(
                        b.ty.needs_drop()
                            && parts
                                .ladders
                                .get(&id)
                                .is_none_or(|bill| bill.0.values().any(Payment::retained)),
                    )
                } else if b.owned().is_empty() {
                    usize::from(b.ty.needs_drop())
                } else {
                    usize::from(b.ty.destructor())
                        + (0..b.members.len())
                            .filter(|&i| component(&b.members, i))
                            .count()
                };
                if !b.ty.is_reference() {
                    if let Write {
                        input: Input::From(call),
                        target,
                        ..
                    } = e.action
                    {
                        if shared.results.contains_key(&call) {
                            if call + 1 != id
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
                pending[slot].shared.clear();
                pending[slot].exclusive.clear();
                if let Some(prior) = old {
                    replaced.insert(prior, id);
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
                field,
                receipt,
                mode,
            } => {
                let slot = source.slot;
                let loss = match mode {
                    Mode::Move => {
                        if let Some(field) = field {
                            let members = f.bindings[slot].owned();
                            if fields[slot][field.index] != Some(*receipt) {
                                return Err(Error::Carrier);
                            }
                            for i in members.subtree(Some(field.index)) {
                                fields[slot][i].take().ok_or(Error::Carrier)?;
                                if !members.sum() && component(members, i) {
                                    due[slot] = due[slot].checked_sub(1).ok_or(Error::Carrier)?;
                                }
                            }
                        } else if latest[slot].take() != Some(*receipt) {
                            return Err(Error::Carrier);
                        }
                        Loss::Move(id)
                    }
                    Mode::Copy | Mode::Share | Mode::Discriminant => Loss::Read(id),
                    Mode::Update => Loss::Update(id + 2), // one primitive update, paid at its store
                };
                pending[slot].touch(field.as_ref().map(|f| f.index), &mut losses, id, loss);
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
                field,
                ..
            } => {
                let loss = if *implicit {
                    Loss::Update(id + 2)
                } else {
                    Loss::Read(id)
                };
                pending[source.slot].touch(field.as_ref().map(|f| f.index), &mut losses, id, loss);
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
                target,
                receipt,
                field,
                ..
            }
            | DropThrough {
                target,
                field,
                receipt,
            } => {
                pending[target.slot].touch(
                    field.as_ref().map(|f| f.index),
                    &mut losses,
                    id,
                    Loss::Replace(id),
                );
                (target.slot, *receipt)
            }
            Inspect { slot, receipt } => (*slot, *receipt),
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
            Return {
                input: Input::From(call),
            } if matches!(f.result, Kind::Shared(_)) => {
                if let Some(loans) = shared.results.get(call).filter(|ks| !ks.is_empty()) {
                    let &[k] = loans.as_slice() else {
                        return Err(Error::Carrier);
                    };
                    if !matches!(events[k].action, Borrow { source, receipt, access, .. }
                        if source.slot < f.parameters && access.through && access.kind == BorrowKind::Shared
                        && matches!(events[receipt].action, Enter {slot} if slot == source.slot))
                        || shared.loans.len() != 1
                        || shared.returned.replace(k).is_some()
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
                None if !f.bindings[owner].ty.is_reference()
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
    Ok((shared, losses))
}

// Origin tracks the issue to keep alive. An address can change
// without changing that origin, as when p: &Pair supplies &p.left.
fn supplied(shared: &Shared, action: &Action) -> Check<Object> {
    let (source, receipt, field, through) = match action {
        Borrow {
            source,
            receipt,
            field,
            access,
        } => (source, receipt, field, access.through),
        Read {
            source,
            receipt,
            field,
            ..
        } => (source, receipt, field, true),
        _ => return Err(Error::Carrier),
    };
    let base = if through {
        shared.targets.get(receipt).cloned().ok_or(Error::Carrier)?
    } else {
        Object::root(source.slot)
    };
    Ok(base.select(field.as_ref()))
}

// A receipt answers "is it installed?". A different log answers
// "what is there now?". Search backwards for the newest change to
// an ancestor or descendant of the object, including itself.
pub(super) fn contents(f: &Function, events: &[Event], shared: &mut Shared) -> Check<()> {
    let mut versions = Vec::<(Object, Id)>::new();
    for (id, e) in events.iter().enumerate() {
        let at = |object: Object| -> Check<Contents> {
            let since = versions
                .iter()
                .rev()
                .find(|(p, _)| object.overlaps(p))
                .ok_or(Error::Carrier)?
                .1;
            Ok(Contents { object, since })
        };
        match &e.action {
            Enter { slot } => {
                if f.bindings[*slot].ty.is_reference() {
                    shared.targets.insert(id, Object::root(*slot));
                }
                versions.push((Object::root(*slot), id));
            }
            Write { target, input, .. } => {
                if !f.bindings[target.slot].ty.is_reference() {
                    versions.push((Object::root(target.slot), id));
                } else if shared.references.get(&id).ok_or(Error::Carrier)?.origin
                    != Origin::Literal
                {
                    let Input::From(k) = *input.address(events) else {
                        return Err(Error::Carrier);
                    };
                    let p = if matches!(events[k].action, Call { .. }) {
                        if shared.references[&id].origin != Origin::Result(k) {
                            return Err(Error::Carrier);
                        }
                        let p = Object::result(k, target.slot);
                        versions.push((p.clone(), id));
                        p
                    } else {
                        supplied(shared, &events[k].action)?
                    };
                    shared.targets.insert(id, p);
                }
            }
            WriteField { target, field, .. } => {
                versions.push((Object::root(target.slot).select(Some(field)), id));
            }
            Load { receipt, field, .. }
            | DropThrough { receipt, field, .. }
            | Store { receipt, field, .. } => {
                let object = shared
                    .targets
                    .get(receipt)
                    .cloned()
                    .ok_or(Error::Carrier)?
                    .select(field.as_ref());
                shared.contents.insert(id, at(object.clone())?);
                if matches!(e.action, Store { .. }) {
                    versions.push((object, id));
                }
            }
            Call { args, .. } => {
                let mut granted = vec![];
                for input in args {
                    let Input::From(k) = *input.address(events) else {
                        continue;
                    };
                    match &events[k].action {
                        Borrow { access, .. }
                            if access.kind != BorrowKind::Shared && !shared.weakens(k) => {}
                        Read {
                            source,
                            mode: Mode::Move,
                            field: None,
                            ..
                        } if f.bindings[source.slot].ty.is_mutable_reference() => {}
                        _ => continue,
                    }
                    let p = supplied(shared, &events[k].action)?;
                    if granted.iter().any(|c: &Contents| c.object.overlaps(&p)) {
                        return Err(Error::Carrier);
                    }
                    granted.push(at(p)?);
                }
                if !granted.is_empty() {
                    versions.extend(granted.iter().map(|c| (c.object.clone(), id)));
                    shared.writable.insert(id, granted);
                }
            }
            Read {
                source,
                field,
                receipt,
                ..
            } if !f.bindings[source.slot].ty.is_reference() => {
                let c = at(Object::root(source.slot).select(field.as_ref()))?;
                if c.since != *receipt {
                    shared.contents.insert(id, c);
                }
            }
            Drop {
                value,
                cause:
                    cause @ (Cause::Exit(slot) | Cause::Replace(slot) | Cause::Field { slot, .. }),
            } => {
                let mut p = Object::root(*slot);
                if let Cause::Field { index, .. } = cause {
                    p.path.clone_from(&f.bindings[*slot].members[*index].path);
                }
                let c = at(p)?;
                if c.since != *value {
                    shared.contents.insert(id, c);
                }
            }
            _ => {}
        }
    }
    Ok(())
}
