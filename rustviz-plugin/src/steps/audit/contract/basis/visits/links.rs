//! Independently test exchange of suppliers across a header. Name a
//! generation by all the roles it fills on the arriving pointer paths.
//! These roles also witness sharing between different paths.
use super::*;

type At = (history::Op, usize, usize);
type Role = (Slot, Vec<usize>);
type Users = Vec<Role>;

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) struct Arriving {
    arguments: BTreeMap<Slot, Option<Slot>>,
    calls: BTreeMap<Slot, At>,
    links: BTreeMap<Users, Link>,
    losses: BTreeMap<Slot, Barrier>,
    changes: BTreeMap<Slot, At>,
    unpaid: BTreeMap<At, Releases>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    issuer: At,
    place: Slot,
    owner: At,
    current: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Barrier {
    Close(Slot, (usize, usize)),
    Access { issuer: At, conflict: At },
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Default)]
struct Releases {
    aliases: BTreeSet<Users>,
    multiple: bool,
}

fn token(f: &Function, h: &Facts<'_>, k: Id) -> Result<At> {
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
    Ok((h.events[k].action.op(), site.start, site.end))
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
            if let Origin::Result(call) = r.origin {
                view.calls.insert(r.slot, token(f, h, call)?);
            }
            if matches!(r.origin, Origin::Literal | Origin::Parameter(_)) {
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
                    Loss::Close(slot) => {
                        let issue = r.obstacle().context("closed name without an issue")?;
                        let end = h.storage_end(slot, issue)?;
                        Barrier::Close(slot, end.token.bounds())
                    }
                    Loss::Move(k)
                    | Loss::Replace(k)
                    | Loss::Borrow(k)
                    | Loss::Activation(k)
                    | Loss::Read(k)
                    | Loss::SharedBorrow(k)
                    | Loss::Reservation(k)
                    | Loss::Update(k) => Barrier::Access {
                        issuer: token(f, h, r.obstacle().context("missing obstructed input")?)?,
                        conflict: token(f, h, k)?,
                    },
                };
                view.losses.insert(r.slot, barrier);
            }
            // Read each input by ordinal. Its path identifies an
            // occurrence without importing the writer's numbering.
            let mut todo: Vec<_> = h
                .issues(&r.origin)?
                .iter()
                .enumerate()
                .rev()
                .map(|(i, &k)| (k, vec![i]))
                .collect();
            let mut expanded = BTreeSet::new();
            while let Some((k, trail)) = todo.pop() {
                let loan = h.shared.loans.get(&k).context("no such supplier")?;
                let bypass = trail.len() > 1
                    && loan.parents.len() == 1
                    && !current(loan)
                    && !h.shared.suspended.contains_key(&k);
                if !bypass {
                    users.entry(k).or_default().push((r.slot, trail.clone()));
                }
                if !expanded.insert(k) {
                    continue;
                }
                for (n, &prev) in loan.parents.iter().enumerate().rev() {
                    ensure!(prev < k, "cyclic witnesses");
                    let mut next = trail.clone();
                    if !bypass {
                        next.push(n);
                    }
                    todo.push((prev, next));
                }
            }
        }
        for (&k, roles) in &mut users {
            roles.sort_unstable();
            let l = &h.shared.loans[&k];
            let relation = Link {
                issuer: token(f, h, k)?,
                place: l.owner,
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
