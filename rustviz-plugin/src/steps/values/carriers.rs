//! Source prediction. Follow the value supplied to each declaration,
//! then remember the last operation that needed that particular issue.
//! The result does not depend on any compiler lifetimes.
use super::{Check, Error, Function, Kind, Slot};
use crate::steps::history::{Action::*, *};
use std::collections::BTreeMap;

pub(super) fn predict(f: &Function, events: &[Event], closes: &[Close]) -> Check<Shared> {
    let mut shared = Shared::default();
    if !f.bindings.iter().any(|b| b.ty.is_reference())
        && !events.iter().any(|e| matches!(e.action, Borrow { .. }))
    {
        return Ok(shared);
    }
    let mut latest = vec![None; f.bindings.len()];
    let mut losses = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let next = match &e.action {
            Complete { call } => {
                let Call { args, .. } = &events[*call].action else {
                    return Err(Error::Carrier);
                };
                for arg in args {
                    let Input::From(operand) = *arg else {
                        continue;
                    };
                    let by = Holder::Argument {
                        operand,
                        call: *call,
                    };
                    let issue = match events[operand].action {
                        Borrow { source, receipt } => {
                            shared.loans.insert(
                                operand,
                                Loan {
                                    owner: source.slot,
                                    receipt,
                                    end: id,
                                    by,
                                },
                            );
                            operand
                        }
                        Read { source, .. } => {
                            let Some(Reference {
                                origin: Origin::Issue(k),
                                ..
                            }) = shared.references.get(&source.slot)
                            else {
                                continue;
                            };
                            let loan = shared.loans.get_mut(k).ok_or(Error::Carrier)?;
                            loan.end = id;
                            loan.by = by;
                            *k
                        }
                        _ => continue,
                    };
                    shared
                        .arguments
                        .insert(operand, Waiting { issue, call: *call });
                }
                None
            }
            Enter { slot } => Some((*slot, Origin::Parameter(*slot))),
            Write { target, input } => {
                let slot = target.slot;
                if !f.bindings[slot].ty.is_reference() {
                    if let Some(old) = latest[slot].replace(id) {
                        losses.insert(old, Loss::Replace(id));
                    }
                    continue;
                }
                let origin = match *input {
                    Input::Constant if f.bindings[slot].ty == Kind::STR => Origin::Literal,
                    Input::From(k) => match events[k].action {
                        Borrow { source, receipt } => {
                            shared.loans.insert(
                                k,
                                Loan {
                                    owner: source.slot,
                                    receipt,
                                    end: id,
                                    by: Holder::Named(slot),
                                },
                            );
                            Origin::Issue(k)
                        }
                        Read {
                            source,
                            mode: Mode::Copy,
                            ..
                        } => {
                            shared
                                .references
                                .get(&source.slot)
                                .ok_or(Error::Carrier)?
                                .origin
                        }
                        _ => return Err(Error::Carrier),
                    },
                    _ => return Err(Error::Carrier),
                };
                Some((slot, origin))
            }
            Read {
                source,
                mode: Mode::Move,
                receipt,
            } => {
                latest[source.slot] = None;
                losses.insert(*receipt, Loss::Move(id));
                None
            }
            Read { source, .. } => {
                demand(&mut shared, id, source.slot);
                None
            }
            Inspect { slot, .. } => {
                demand(&mut shared, id, *slot);
                None
            }
            _ => None,
        };
        if let Some((slot, origin)) = next {
            latest[slot] = Some(id);
            if f.bindings[slot].ty.is_reference() {
                let value = Reference {
                    installed: id,
                    origin,
                    lost: None,
                };
                if shared.references.insert(slot, value).is_some() {
                    return Err(Error::Carrier);
                }
                demand(&mut shared, id, slot);
            }
        }
    }
    // Only invalidations before this reference's own close affect
    // its column. A move wins even if the slot is later refilled.
    let mut ends = vec![events.len(); latest.len()];
    for c in closes {
        for &s in &c.slots {
            ends[s] = c.cut;
        }
    }
    for (&slot, r) in &mut shared.references {
        let Origin::Issue(issue) = r.origin else {
            continue;
        };
        let loan = &shared.loans[&issue];
        r.lost = match losses.get(&loan.receipt) {
            Some(&cause @ (Loss::Move(k) | Loss::Replace(k))) if k < ends[slot] => Some(cause),
            None if f.bindings[loan.owner].scope.end < f.bindings[slot].scope.end => {
                Some(Loss::Close(loan.owner))
            }
            _ => None,
        };
    }
    Ok(shared)
}

fn demand(s: &mut Shared, at: Id, slot: Slot) {
    if let Some(Reference {
        origin: Origin::Issue(issue),
        ..
    }) = s.references.get(&slot)
    {
        let loan = s
            .loans
            .get_mut(issue)
            .expect("a copy inherits an earlier issue");
        loan.end = at;
        loan.by = Holder::Named(slot);
    }
}
