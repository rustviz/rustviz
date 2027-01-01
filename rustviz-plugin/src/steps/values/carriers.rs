//! Source prediction. Each pointer has a unique supplier. Its use
//! requires every issue on that path, even beyond an intervening
//! base's last use. A possible extra use asks a different question.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::BTreeMap;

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

pub(super) fn predict(f: &Function, events: &[Event], closes: &[Close]) -> Check<Shared> {
    let mut shared = Shared::default();
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| matches!(e.action, Borrow { .. }))
    {
        return Ok(shared);
    }
    let mut latest = vec![None; f.bindings.len()];
    let mut fields: Vec<_> = f
        .bindings
        .iter()
        .map(|b| vec![None; b.owned().len()])
        .collect();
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
                field,
            } => {
                let watching = &mut pending[source.slot];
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
                        field: field.as_ref().map(|f| f.index),
                        receipt: *receipt,
                        parent,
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
                        ..
                    } = events[operand].action
                    {
                        if access.kind == BorrowKind::Reserved {
                            pending[source.slot].touch(
                                shared.loans[&issue].field,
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
                            if let Origin::Issue(inner) = r.origin {
                                through = Some(inner)
                            }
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
                cause: Cause::Field { slot, index },
                value,
            } => {
                let members = f.bindings[*slot].owned();
                let tree = members.subtree(Some(*index));
                let count = tree
                    .clone()
                    .filter(|&i| {
                        members.leaf(i) && members[i].drops() && fields[*slot][i].is_some()
                    })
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
                    if members.leaf(i) && members[i].drops() {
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
                if latest[slot].replace(id).is_some() {
                    // A partial owner can still have an installation
                    // after its last field needing glue has moved.
                    let b = &f.bindings[slot];
                    if b.ty.is_reference() || due[slot] != 0 {
                        return Err(Error::Carrier);
                    }
                    pending[slot].access(&mut losses, id, Loss::Replace(id));
                }
                let b = &f.bindings[slot];
                fields[slot].fill(Some(id));
                due[slot] = if b.owned().is_empty() {
                    usize::from(b.ty.needs_drop())
                } else {
                    b.members
                        .iter()
                        .enumerate()
                        .filter(|(i, m)| b.members.leaf(*i) && m.drops())
                        .count()
                };
                if !b.ty.is_reference() {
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
                                if members.leaf(i) && members[i].drops() {
                                    due[slot] = due[slot].checked_sub(1).ok_or(Error::Carrier)?;
                                }
                            }
                        } else if latest[slot].take() != Some(*receipt) {
                            return Err(Error::Carrier);
                        }
                        Loss::Move(id)
                    }
                    Mode::Copy | Mode::Share => Loss::Read(id),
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
    Ok(shared)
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
            Write { target, input } => {
                if !f.bindings[target.slot].ty.is_reference() {
                    versions.push((Object::root(target.slot), id));
                } else if shared.references.get(&id).ok_or(Error::Carrier)?.origin
                    != Origin::Literal
                {
                    let Input::From(k) = *input else {
                        return Err(Error::Carrier);
                    };
                    let p = supplied(shared, &events[k].action)?;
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
                    let Input::From(k) = *input else { continue };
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
