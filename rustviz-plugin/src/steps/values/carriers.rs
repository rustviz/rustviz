//! Source prediction. Follow the value supplied to each declaration,
//! then remember the last operation that needed that particular issue.
//! The result does not depend on any compiler lifetimes.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::BTreeMap;

pub(super) fn predict(f: &Function, events: &[Event], closes: &[Close]) -> Check<Shared> {
    let mut shared = Shared::default();
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| matches!(e.action, Borrow { .. }))
    {
        return Ok(shared);
    }
    let mut latest = vec![None; f.bindings.len()];
    // An exclusive use need not replace a slot. A later loan of the
    // very same receipt can still be extended across a gap. Record the
    // first obstacle for each issue, never just one for a receipt.
    let mut pending = vec![Vec::<Id>::new(); f.bindings.len()];
    let mut losses = BTreeMap::new();
    let mut conflict = |watch: &mut Vec<Id>, cause| {
        for issue in watch.drain(..) {
            losses.insert(issue, cause);
        }
    };
    let mut operands = BTreeMap::new();
    // On this chain the last demand for each issue is unique.
    let mut final_use = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let (slot, receipt) = match &e.action {
            Borrow {
                source,
                receipt,
                access,
            } => {
                let watching = &mut pending[source.slot];
                match access.kind {
                    BorrowKind::Shared => watching.push(id),
                    BorrowKind::Mutable => conflict(watching, Loss::Borrow(id)),
                    BorrowKind::Reserved => (),
                }
                shared.loans.insert(
                    id,
                    Loan {
                        owner: source.slot,
                        receipt: *receipt,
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
                    if let Borrow { source, access, .. } = events[operand].action {
                        if access.kind == BorrowKind::Reserved {
                            conflict(&mut pending[source.slot], Loss::Activation(*call));
                        }
                    }
                    let mut through = None;
                    if format.is_some() {
                        let Borrow {
                            source, receipt, ..
                        } = events[operand].action
                        else {
                            return Err(Error::Carrier);
                        };
                        if f.bindings[source.slot].ty.is_reference() {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            if let Origin::Issue(inner) = r.origin {
                                through = Some(inner);
                                final_use.insert(inner, (id, by));
                            }
                        }
                    }
                    shared.arguments.insert(
                        operand,
                        Waiting {
                            issue,
                            call: *call,
                            through,
                        },
                    );
                    final_use.insert(issue, (id, by));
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
                conflict(&mut pending[*slot], Loss::Replace(id));
                continue;
            }
            Enter { slot }
            | Write {
                target: Place { slot, .. },
                ..
            } => {
                let slot = *slot;
                if latest[slot].replace(id).is_some() {
                    if f.bindings[slot].ty.is_reference() || f.bindings[slot].ty.needs_drop() {
                        return Err(Error::Carrier);
                    }
                    conflict(&mut pending[slot], Loss::Replace(id));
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
                shared.references.insert(
                    id,
                    Reference {
                        slot,
                        origin,
                        lost: None,
                    },
                );
                (slot, id)
            }
            Read {
                source,
                mode: Mode::Move,
                receipt,
            } => {
                if latest[source.slot].take() != Some(*receipt) {
                    return Err(Error::Carrier);
                }
                conflict(&mut pending[source.slot], Loss::Move(id));
                continue;
            }
            Read {
                source, receipt, ..
            } => {
                let Some(r) = shared.references.get(receipt) else {
                    continue;
                };
                operands.insert(id, r.origin);
                (source.slot, *receipt)
            }
            Mention {
                source,
                receipt: Some(r),
                ..
            } if shared.references.contains_key(r) => (source.slot, *r),
            Inspect { slot, receipt } => (*slot, *receipt),
            _ => continue,
        };
        let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
        if r.slot != slot {
            return Err(Error::Carrier);
        }
        if let Origin::Issue(issue) = r.origin {
            final_use.insert(issue, (id, Holder::Named { slot, receipt }));
        }
    }
    if final_use.keys().ne(shared.loans.keys()) {
        return Err(Error::Carrier);
    }
    shared.ends = final_use
        .into_iter()
        .map(|(issue, (after, by))| LoanEnd::used(issue, after, by))
        .collect();
    shared.ends.sort_by_key(|end| (end.at(&[]), end.issue));
    // Only invalidations before this reference's own close affect
    // its column. A move wins even if the slot is later refilled.
    let mut ends = vec![events.len(); latest.len()];
    for c in closes {
        for &s in &c.slots {
            ends[s] = c.cut;
        }
    }
    for r in shared.references.values_mut() {
        let slot = r.slot;
        let Origin::Issue(issue) = r.origin else {
            continue;
        };
        let loan = &shared.loans[&issue];
        r.lost = match losses.get(&issue) {
            Some(
                &cause @ (Loss::Move(k) | Loss::Replace(k) | Loss::Borrow(k) | Loss::Activation(k)),
            ) if k < ends[slot] => Some(cause),
            None if f.bindings[loan.owner].scope.end < f.bindings[slot].scope.end => {
                Some(Loss::Close(loan.owner))
            }
            _ => None,
        };
    }
    Ok(shared)
}
