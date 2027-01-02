//! Joined claims have a finite sequence of witnessed clauses, one
//! permission and at most one date clause for the last restriction.
use super::*;
use crate::steps::words::{Across, Extension, Keeper, Obstruction};

impl Reader<'_> {
    fn conflict(&mut self, o: &Obstruction, before: Option<&Obstruction>) -> Result<()> {
        ensure!(!o.causes.is_empty(), "missing cause of loss");
        if let Some(prev) = before {
            ensure!(
                o.possible == prev.possible,
                "different certainty in a group"
            );
            self.target(&o.owner, o.through)?;
            if !o.possible {
                let ([(verb, _)], [(current, rows)]) = (&prev.causes[..], &o.causes[..]) else {
                    bail!(
                        "a disjunction cannot account for all arrivals alongside a second reason"
                    );
                };
                if !matches!(verb, Change::Activation(Some(_)) | Change::Checked(_))
                    && verb == current
                {
                    return self.dates(rows);
                }
            }
        } else {
            self.subject(&o.owner, o.through)?;
        }
        if o.possible {
            self.take(" may have")?;
        }
        let mut comma = false;
        for (i, (cause, lines)) in o.causes.iter().enumerate() {
            if i > 0 {
                self.take(if comma { ", or" } else { " or" })?;
            }
            self.change(cause, o.possible, lines)?;
            comma = matches!(cause, Change::Activation(Some(_)));
        }
        Ok(())
    }

    fn extension(&mut self, name: &str, e: &Extension) -> Result<()> {
        self.take("Using ")?;
        self.take(name)?;
        self.take(" would ")?;
        self.take(if e.conflict.is_none() { "keep" } else { "make" })?;
        self.take(match e.access.kind {
            BorrowKind::Shared => " the immutable borrow of ",
            BorrowKind::Mutable => " the mutable borrow of ",
            BorrowKind::Reserved => bail!("cannot extend a reservation"),
        })?;
        self.target(&e.owner, e.access.through)?;
        match &e.conflict {
            None => self.take(format!(" from L{} alive during that very use", e.from)),
            Some((why, row)) => {
                self.take(format!(" on L{} conflict with the ", e.from))?;
                self.take(match why {
                    Change::Borrow => "mutable borrow",
                    Change::SharedBorrow => "immutable borrow",
                    Change::Read => "read",
                    Change::Update => "update",
                    Change::Reservation => "reservation",
                    Change::Activation(_) | Change::Checked(_) => "call",
                    Change::End => "end of the scope",
                    Change::Assignment => "assignment",
                    Change::Move => "move",
                })?;
                self.take(format!(" on L{row}"))
            }
        }
    }

    fn keeper(&mut self, owner: &str, k: &Keeper) -> Result<()> {
        let through = k.access.through;
        if k.access.kind == BorrowKind::Reserved {
            ensure!(!k.possible && !k.lifetime, "uncertain reservation");
            self.take(&k.name)?;
            self.take(" has reserved a mutable borrow of ")?;
            return self.target(owner, through);
        }
        if k.lifetime {
            self.take("Rust ")?;
            self.take(if k.possible {
                "may still need"
            } else {
                "still needs"
            })?;
            self.take(if k.access.kind == BorrowKind::Shared {
                " the immutable"
            } else {
                " the mutable"
            })?;
            self.take(" borrow of ")?;
            self.target(owner, through)?;
            self.take(" for ")?;
        } else {
            self.subject(owner, through)?;
            self.take(if k.possible { " may be" } else { " is" })?;
            self.take(" borrowed ")?;
            self.take(if k.access.kind == BorrowKind::Shared {
                "immutably by "
            } else if k.indirect {
                "mutably through "
            } else {
                "mutably by "
            })?;
        }
        self.take(&k.name)
    }

    pub(super) fn across(&mut self, a: &Across, allowed: Permissions, hidden: bool) -> Result<()> {
        let x = &a.name;
        let mut first = true;
        let mut next = |r: &mut Self| -> Result<()> {
            if !first {
                r.take(". ")?;
            }
            first = false;
            Ok(())
        };
        if !a.targets.is_empty() {
            ensure!(a.targets.len() >= 2, "missing alternative");
            next(self)?;
            self.take(x)?;
            let lists: Vec<_> = a
                .targets
                .iter()
                .filter_map(|target| {
                    if let Referent::Element(owner) = target {
                        Some(owner.clone())
                    } else {
                        None
                    }
                })
                .collect();
            if lists.len() == a.targets.len() {
                ensure!(allowed.through().is_none(), "mutable copy of a reference");
                self.take(" holds an immutable reference copied out of ")?;
                self.alternatives(&lists)?;
            } else {
                self.take(if allowed.through().is_some() {
                    " is a mutable"
                } else {
                    " is an immutable"
                })?;
                self.take(" reference to ")?;
                self.objects(&a.targets)?;
            }
        }
        if a.empty {
            next(self)?;
            self.take(format!("{x} may have no value yet"))?;
        }
        if !a.moves.is_empty() {
            next(self)?;
            self.take(format!("{x} may have moved"))?;
            self.dates(&a.moves)?;
        }
        if a.opposite {
            ensure!(
                a.keepers.len() == 1 && !a.moves.is_empty() && allowed.refuses_assignment(),
                "not complementary"
            );
            if !hidden {
                self.take(format!(", so you can’t use {x}"))?;
            }
            next(self)?;
            self.take(format!("Otherwise, {x} is borrowed immutably by "))?;
            self.take(&a.keepers[0].name)?;
            if !hidden {
                self.take(format!(", so you can’t assign to {x} either"))?;
            }
        } else {
            for k in &a.keepers {
                next(self)?;
                self.keeper(x, k)?;
            }
        }
        let mut run = 0;
        for (i, o) in a.obstacles.iter().enumerate() {
            if i == 0 || o.possible != a.obstacles[i - 1].possible {
                next(self)?;
                self.conflict(o, None)?;
            } else if o.possible {
                self.take(", or ")?;
                self.conflict(o, Some(&a.obstacles[i - 1]))?;
            } else {
                let more = a.obstacles.get(i + 1).is_some_and(|r| !r.possible);
                self.take(match (more, run) {
                    (true, _) => ", ",
                    (false, 1) => " and ",
                    _ => ", and ",
                })?;
                self.conflict(o, Some(&a.obstacles[i - 1]))?;
            }
            run = if o.possible { 0 } else { run + 1 };
        }
        if let Some(e) = &a.extension {
            next(self)?;
            self.extension(x, e)?;
        }
        ensure!(!first, "no reason");
        let lost = a.empty || !a.moves.is_empty() || !a.obstacles.is_empty();
        if a.extension.is_some() {
            ensure!(
                !lost && !hidden && !allowed.read(),
                "extension at a lost or readable name"
            );
            self.take(format!(", so you can’t use {x} here"))?;
            if self.offer(". You can reassign ", allowed)? {
                self.take(x)?;
            }
        } else if !allowed.read()
            && !a.opposite
            && (!hidden || !a.obstacles.is_empty())
            && (lost || allowed.through().is_none())
        {
            self.take(format!(", so you can’t use {x}"))?;
            if a.via.is_some() {
                self.offer("’s old value", allowed)?;
            } else {
                if self.offer(" until you assign it a new value", allowed)? {
                    ensure!(lost, "a restriction alone does not require a new value");
                }
            }
        }
        if !a.keepers.is_empty() {
            self.take(if a.several || a.keepers.len() > 1 {
                ". The last borrow"
            } else {
                ". This borrow"
            })?;
            self.take(" ends")?;
            self.dates(&a.until)?;
        }
        if let Some(why) = &a.via {
            self.would_keep(why, x, allowed.offers_assignment())?;
        }
        if let Some(t) = allowed.through() {
            if !lost && !hidden && a.extension.is_none() {
                ensure!(t.read == allowed.read(), "wrong access through pointer");
                if t.write {
                    ensure!(t.read, "writable but unreadable");
                    self.take(format!(". You can read or write through {x}"))?;
                } else {
                    let exclusive = a
                        .keepers
                        .iter()
                        .find(|k| k.access.kind == BorrowKind::Mutable);
                    ensure!(
                        exclusive.is_some() != t.read && !a.keepers.is_empty(),
                        "missing through restriction"
                    );
                    self.through_permission(x, exclusive.is_some(), allowed)?;
                }
            }
        } else if allowed.read() && !a.keepers.is_empty() {
            self.permission(x, &Restriction::default(), allowed)?;
        }
        Ok(())
    }
}
