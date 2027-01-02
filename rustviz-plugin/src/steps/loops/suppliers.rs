//! Forget path-local numbering at a suspension. Both inventories
//! build this key from their own receipts, conflicts and live loans.
//! There are no transfers or answers in the comparison.
use crate::steps::{
    history::{Action::*, *},
    written::{Function, Slot},
};
use std::collections::{BTreeMap, BTreeSet};

type SiteKey = (Op, usize, usize);

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
pub(in crate::steps) struct Key {
    addresses: Vec<(Slot, Address, Option<LossSite>)>,
    versions: BTreeMap<Slot, SiteKey>,
    // The last address may have been overwritten while another
    // name still keeps this restriction. Its eventual release must
    // say whether more than one generation survived.
    outstanding: BTreeMap<SiteKey, Generations>,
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
    Loan {
        result: Option<SiteKey>,
        path: Vec<Link>,
    },
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    issue: SiteKey,
    handle: usize,
    owner: Slot,
    installed: SiteKey,
    current: bool,
    parent: Option<usize>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum LossSite {
    Close(Slot, usize, usize),
    Access(SiteKey, SiteKey),
}

impl Key {
    pub(in crate::steps) fn of(f: &Function, h: &History) -> Option<Self> {
        let mut key = Self::default();
        let mut ids = BTreeMap::new();
        let site = |k: Id| {
            let action = &h.events.get(k)?.action;
            let at = match *action {
                Enter { slot } => Some(f.bindings.get(slot)?.token),
                Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => {
                    Some(target.token)
                }
                Borrow { source, .. } | Read { source, .. } | Load { source, .. } => {
                    Some(source.token)
                }
                Call { path, .. } => Some(path),
                Drop {
                    cause: Cause::Replace(_),
                    ..
                } => match h.events.get(k + 1)?.action {
                    Write { target, .. } => Some(target.token),
                    _ => None,
                },
                _ => None,
            }?;
            Some((action.op(), at.start, at.end))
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
                Origin::Issue(_) | Origin::Result(_) => {
                    let mut path = Vec::new();
                    let mut pending: Vec<_> = r
                        .origin
                        .issues(&h.shared.results)
                        .iter()
                        .rev()
                        .map(|&k| (k, None))
                        .collect();
                    let mut seen = BTreeSet::new();
                    while let Some((step, parent)) = pending.pop() {
                        let loan = h.shared.loans.get(&step)?;
                        let current = f.bindings.get(loan.owner)?.scope == f.body.block
                            && h.exit[loan.owner] == State::Full(loan.receipt);
                        // An overwritten, inactive pointer on a unary path
                        // no longer restricts a place we can name. Keep the
                        // roots and all forks, even for a lifetime-only input.
                        let keep = parent.is_none()
                            || loan.parents.len() != 1
                            || current
                            || h.shared.suspended.contains_key(&step);
                        let parent = if keep {
                            let n = ids.len();
                            let handle = *ids.entry(step).or_insert(n);
                            path.push(Link {
                                issue: site(step)?,
                                handle,
                                owner: loan.owner,
                                installed: site(loan.receipt)?,
                                current,
                                parent,
                            });
                            Some(path.len() - 1)
                        } else {
                            parent
                        };
                        if seen.insert(step) {
                            for &k in loan.parents.iter().rev() {
                                if k >= step {
                                    return None;
                                }
                                pending.push((k, parent));
                            }
                        }
                    }
                    Address::Loan {
                        result: match r.origin {
                            Origin::Result(call) => Some(site(call)?),
                            _ => None,
                        },
                        path,
                    }
                }
            };
            let loss = match r.lost {
                None => None,
                Some(Loss::Close(s)) => {
                    let end = h.ended_at(s, r.obstacle()?)?;
                    Some(LossSite::Close(s, end.start, end.end))
                }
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
