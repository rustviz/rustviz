//! A value has one supplier. Using the value can require many loans.
//! Follow the written positions selected by the signature, independently
//! of the compiler's inferred regions and actual loan sets.
use super::{Check, Error, Function, Kind};
use crate::steps::history::{Action::*, *};
use crate::steps::written::Place;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn predict(f: &Function, events: &[Event], closes: &[Close]) -> Check<Shared> {
    let mut shared = Shared::default();
    let mut latest = vec![None; f.bindings.len()];
    // An exclusive use need not replace a slot. A later loan of the
    // very same receipt can still be extended across a gap. Record the
    // first obstacle for each issue, never just one for a receipt.
    // Temporary loans also have a distinct owner. They are
    // charged to an argument and never to a saved reference.
    let mut pending = vec![Vec::<Id>::new(); f.bindings.len() + f.discards.len()];
    let mut losses = BTreeMap::new();
    let mut conflict = |watch: &mut Vec<Id>, cause| {
        for issue in watch.drain(..) {
            losses.insert(issue, cause);
        }
    };
    let mut operands = BTreeMap::<Id, Origin>::new();
    // On this chain the last demand for each issue is unique.
    let mut final_use = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let (slot, receipt) = match &e.action {
            Borrow {
                source,
                receipt,
                access,
            } => {
                let watching = pending.get_mut(source.slot).ok_or(Error::Carrier)?;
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
                    let Some(value) = operands.get(&operand) else {
                        continue;
                    };
                    if let Borrow { source, access, .. } = events[operand].action {
                        if access.kind == BorrowKind::Reserved {
                            conflict(&mut pending[source.slot], Loss::Activation(*call));
                        }
                    }
                    let mut issues = value.issues(&shared.results).to_vec();
                    if format.is_some() {
                        let Borrow {
                            source, receipt, ..
                        } = events[operand].action
                        else {
                            return Err(Error::Carrier);
                        };
                        if f.bindings[source.slot].ty.is_reference() {
                            let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
                            issues.extend(r.origin.issues(&shared.results));
                        }
                    }
                    if issues.is_empty() {
                        continue;
                    }
                    let by = Holder::Argument {
                        operand,
                        call: *call,
                    };
                    for &issue in &issues {
                        final_use.insert(issue, (id, by));
                    }
                    shared.arguments.insert(
                        operand,
                        Waiting {
                            issues,
                            call: *call,
                        },
                    );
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
                for route in requires {
                    match args.get(route.position) {
                        Some(Input::Constant) => {} // a string literal
                        Some(Input::From(k)) => {
                            let origin = operands.get(k).ok_or(Error::Carrier)?;
                            needs.extend(origin.issues(&shared.results));
                        }
                        _ => return Err(Error::Carrier),
                    }
                }
                shared.results.insert(id, needs.into_iter().collect());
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
                        conflicts: vec![],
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
            Inspect { slot, receipt } => (*slot, *receipt),
            _ => continue,
        };
        let r = shared.references.get(&receipt).ok_or(Error::Carrier)?;
        if r.slot != slot {
            return Err(Error::Carrier);
        }
        for &issue in r.origin.issues(&shared.results) {
            final_use.insert(issue, (id, Holder::Named { slot, receipt }));
        }
    }
    if final_use.keys().ne(shared.loans.keys()) {
        return Err(Error::Carrier);
    }
    shared.ends = final_use
        .into_iter()
        .map(|(issue, (after, by))| LoanEnd { issue, after, by })
        .collect();
    shared.ends.sort_by_key(|end| (end.after, end.issue));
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
        // Compare in event order. A close at cut k precedes event k.
        // For simultaneous storage ends take the last declared owner.
        let mut first = None;
        for &issue in r.origin.issues(&shared.results) {
            let loan = &shared.loans[&issue];
            let (order, cause) = match losses.get(&issue) {
                Some(
                    &cause @ (Loss::Move(k)
                    | Loss::Replace(k)
                    | Loss::Borrow(k)
                    | Loss::Activation(k)),
                ) if k < ends[slot] => ((k, usize::MAX), cause),
                None if f.bindings[loan.owner].scope.end < f.bindings[slot].scope.end => (
                    (ends[loan.owner], usize::MAX - loan.owner),
                    Loss::Close(loan.owner),
                ),
                _ => continue,
            };
            r.conflicts.push((issue, cause));
            if first.is_none_or(|(old, _)| order < old) {
                first = Some((order, cause));
            }
        }
        r.lost = first.map(|(_, loss)| loss);
    }
    Ok(shared)
}
