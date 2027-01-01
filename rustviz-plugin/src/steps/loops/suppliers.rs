//! Forget path-local numbering at a suspension. Both inventories
//! build this key from their own receipts, conflicts and live loans.
//! There are no transfers or answers in the comparison.
use crate::steps::{
    history::{Action::*, *},
    written::{Function, Slot},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
pub(in crate::steps) struct Key {
    addresses: Vec<(Slot, Address, Option<LossSite>)>,
    versions: BTreeMap<Slot, usize>,
    // The last address may have been overwritten while another
    // name still keeps this restriction. Its eventual release must
    // say whether more than one generation survived.
    outstanding: BTreeMap<usize, Generations>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
struct Generations {
    handles: BTreeSet<Option<usize>>,
    several: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Address {
    Literal,
    Parameter(Slot),
    // Issuer, handle, receipt, and equality with a current owner.
    Loan(Vec<(usize, usize, usize, bool)>),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum LossSite {
    Close(Slot),
    Access(usize, usize),
}

impl Key {
    pub(in crate::steps) fn of(f: &Function, h: &History) -> Option<Self> {
        let mut key = Self::default();
        let mut ids = BTreeMap::new();
        let site = |k: Id| match h.events.get(k)?.action {
            Enter { slot } => Some(f.bindings.get(slot)?.token.start),
            Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => {
                Some(target.token.start)
            }
            Borrow { source, .. } | Read { source, .. } | Load { source, .. } => {
                Some(source.token.start)
            }
            Call { path, .. } => Some(path.start),
            Drop {
                cause: Cause::Replace(_),
                ..
            } => match h.events.get(k + 1)?.action {
                Write { target, .. } => Some(target.token.start),
                _ => None,
            },
            _ => None,
        };
        for (slot, b) in f.bindings.iter().enumerate() {
            if b.scope != f.body.block {
                continue;
            }
            let State::Full(k) = h.exit[slot] else {
                continue;
            };
            if !b.ty.is_reference() {
                continue;
            }
            let r = h.shared.references.get(&k)?;
            let addr = match r.origin {
                Origin::Literal => Address::Literal,
                Origin::Parameter(s) => Address::Parameter(s),
                Origin::Issue(i) => {
                    let mut path = Vec::new();
                    let mut next = Some(i);
                    while let Some(step) = next {
                        let loan = h.shared.loans.get(&step)?;
                        let current = f.bindings[loan.owner].scope == f.body.block
                            && h.exit[loan.owner] == State::Full(loan.receipt);
                        // Replacing a pointer kills the restriction on
                        // its old dereference. No future operation can
                        // access that receipt. Keep the actual head,
                        // ultimate base, outstanding restrictions and
                        // each still reachable intermediate pointer.
                        if step == i
                            || loan.parent.is_none()
                            || current
                            || h.shared.suspended.contains_key(&step)
                        {
                            let n = ids.len();
                            let label = *ids.entry(step).or_insert(n);
                            path.push((site(step)?, label, site(loan.receipt)?, current));
                        }
                        if loan.parent.is_some_and(|p| p >= step) {
                            return None;
                        }
                        next = loan.parent;
                    }
                    Address::Loan(path)
                }
            };
            let loss = match r.lost {
                None => None,
                Some(Loss::Close(s)) => Some(LossSite::Close(s)),
                Some(
                    Loss::Move(i)
                    | Loss::Replace(i)
                    | Loss::Borrow(i)
                    | Loss::Activation(i)
                    | Loss::Read(i)
                    | Loss::SharedBorrow(i)
                    | Loss::Reservation(i)
                    | Loss::Update(i),
                ) => Some(LossSite::Access(site(r.obstacle()?)?, site(i)?)),
            };
            key.addresses.push((slot, addr, loss));
        }
        // A through-write or an opaque mutable call can change the
        // next load without changing the receipt of its place.
        for (k, e) in h.events.iter().enumerate() {
            match e.action {
                Write { target, .. } => {
                    key.versions.remove(&target.slot);
                }
                Store { .. } => {
                    let root = h.shared.contents.get(&k)?.root;
                    if f.bindings[root].scope == f.body.block {
                        key.versions.insert(root, site(k)?);
                    }
                }
                Call { .. } => {
                    for c in h.shared.writable.get(&k).into_iter().flatten() {
                        if f.bindings[c.root].scope == f.body.block {
                            key.versions.insert(c.root, site(k)?);
                        }
                    }
                }
                _ => (),
            }
        }
        for &i in h.shared.suspended.keys() {
            let group = key.outstanding.entry(site(i)?).or_default();
            group.several = !group.handles.is_empty();
            group.handles.insert(ids.get(&i).copied());
        }
        Some(key)
    }
}
