//! Independently test exchange of suppliers across a header. Name a
//! generation by all the roles it fills on the arriving pointer paths.
//! These roles also witness sharing between different paths.
use super::*;

type Role = (Slot, usize);
type Users = Vec<Role>;

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) struct Arriving {
    arguments: BTreeMap<Slot, Option<Slot>>,
    links: BTreeMap<Users, Link>,
    losses: BTreeMap<Slot, Barrier>,
    changes: BTreeMap<Slot, usize>,
    unpaid: BTreeMap<usize, Releases>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    issuer: usize,
    owner: usize,
    current: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Barrier {
    Close(Slot),
    Access { issuer: usize, conflict: usize },
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
struct Releases {
    aliases: BTreeSet<Users>,
    multiple: bool,
}

fn token(f: &Function, h: &Facts<'_>, k: Id) -> Result<usize> {
    use Action::*;
    let site = match h.events.get(k).context("no such operation")?.action {
        Enter { slot } => f.bindings[slot].token,
        Read { source, .. } | Borrow { source, .. } | Load { source, .. } => source.token,
        Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => target.token,
        Call { path, .. } => path,
        Drop {
            cause: Cause::Replace(_),
            ..
        } => {
            let Write { target, .. } = h.events.get(k + 1).context("missing replacement")?.action
            else {
                bail!("replacement without a write")
            };
            target.token
        }
        _ => bail!("unnamed supplier"),
    };
    Ok(site.start)
}

impl Arriving {
    pub(super) fn read(f: &Function, h: &Facts<'_>) -> Result<Self> {
        let mut view = Self::default();
        let outer = |s: Slot| f.bindings[s].scope == f.body.block;
        let current = |l: &Loan| outer(l.owner) && h.exit[l.owner] == State::Full(l.receipt);
        let mut users = BTreeMap::<Id, Users>::new();
        for (&receipt, r) in &h.shared.references {
            if !outer(r.slot) || h.exit[r.slot] != State::Full(receipt) {
                continue;
            }
            let Origin::Issue(first) = r.origin else {
                view.arguments.insert(
                    r.slot,
                    match r.origin {
                        Origin::Parameter(s) => Some(s),
                        _ => None,
                    },
                );
                continue;
            };
            if let Some(reason) = r.lost {
                let barrier = match reason {
                    Loss::Close(slot) => Barrier::Close(slot),
                    Loss::Move(k)
                    | Loss::Replace(k)
                    | Loss::Borrow(k)
                    | Loss::Activation(k)
                    | Loss::Read(k)
                    | Loss::SharedBorrow(k)
                    | Loss::Reservation(k)
                    | Loss::Update(k) => Barrier::Access {
                        issuer: token(f, h, r.ancestor.unwrap_or(first))?,
                        conflict: token(f, h, k)?,
                    },
                };
                view.losses.insert(r.slot, barrier);
            }
            let mut depth = 0;
            let mut k = first;
            loop {
                let loan = h.shared.loans.get(&k).context("no such supplier")?;
                let retired = k != first
                    && loan.parent.is_some()
                    && !current(loan)
                    && !h.shared.suspended.contains_key(&k);
                if !retired {
                    users.entry(k).or_default().push((r.slot, depth));
                    depth += 1;
                }
                let Some(prev) = loan.parent else { break };
                ensure!(prev < k, "cyclic witnesses");
                k = prev;
            }
        }
        for (&k, roles) in &mut users {
            roles.sort_unstable();
            let l = &h.shared.loans[&k];
            let relation = Link {
                issuer: token(f, h, k)?,
                owner: token(f, h, l.receipt)?,
                current: current(l),
            };
            ensure!(
                view.links.insert(roles.clone(), relation).is_none(),
                "shared role on two loans"
            );
        }
        // Count the first and the second occurrence separately even
        // if neither has kept a name. No caption counts beyond two.
        for &k in h.shared.suspended.keys() {
            let group = view.unpaid.entry(token(f, h, k)?).or_default();
            if !group.aliases.is_empty() {
                group.multiple = true;
            }
            group.aliases.insert(users.remove(&k).unwrap_or_default());
        }
        // Walk backwards to the last indirect change, stopping at
        // a new binding receipt. A direct write is already an input.
        let mut seen = BTreeSet::new();
        for (k, e) in h.events.iter().enumerate().rev() {
            let mut remember = |root| -> Result<()> {
                if outer(root) && seen.insert(root) {
                    view.changes.insert(root, token(f, h, k)?);
                }
                Ok(())
            };
            match e.action {
                Action::Write { target, .. } => {
                    seen.insert(target.slot);
                }
                Action::Store { .. } => remember(
                    h.shared
                        .contents
                        .get(&k)
                        .context("store with no object")?
                        .root,
                )?,
                Action::Call { .. } => {
                    for write in h.shared.writable.get(&k).into_iter().flatten() {
                        remember(write.root)?;
                    }
                }
                _ => (),
            }
        }
        Ok(view)
    }
}
