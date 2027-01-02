//! Joined claims have a finite sequence of witnessed clauses, one
//! permission and at most one date clause for the last restriction.
use super::*;
use crate::steps::words::{Across, Extension, Obstruction};

impl Reader<'_> {
    fn addresses(&mut self, targets: &[Referent], mutable: bool) -> Result<()> {
        ensure!(targets.len() >= 2, "missing alternative");
        self.take(" is ")?;
        let article = if mutable { "a mutable" } else { "an immutable" };
        let ordinary = |t: &&Referent| match t {
            Referent::Result(call) => call.ends_with(']'),
            Referent::Reborrow(_) | Referent::ResultSlice(_) => false,
            _ => true,
        };
        let names = targets.iter().filter(ordinary).cloned().collect::<Vec<_>>();
        let n = targets.len() - names.len();
        let mut prior = false;
        for (i, t) in targets.iter().filter(|t| !ordinary(t)).enumerate() {
            if i > 0 {
                self.take(if i + 1 == n && names.is_empty() {
                    ", or "
                } else {
                    ", "
                })?;
            }
            match t {
                Referent::Result(call) => {
                    self.take(if prior {
                        "the one"
                    } else if mutable {
                        "the mutable reference"
                    } else {
                        "the immutable reference"
                    })?;
                    self.take(" that ")?;
                    self.take(call)?;
                    self.take(" returned")?;
                    prior = true;
                }
                Referent::Reborrow(call) => {
                    self.take(article)?;
                    self.take(" reborrow of the reference that ")?;
                    self.take(call)?;
                    self.take(" returned")?;
                }
                Referent::ResultSlice(call) => {
                    self.take("a slice of the String that ")?;
                    self.take(call)?;
                    self.take("’s result refers to")?;
                }
                _ => bail!("expected a call"),
            }
        }
        if !names.is_empty() {
            if n != 0 {
                self.take(", or ")?;
            }
            if prior {
                self.take("one to ")?;
            } else {
                self.take(article)?;
                self.take(" reference to ")?;
            }
            if let [only] = &names[..] {
                self.object_name(only)?;
            } else {
                self.objects(&names)?;
            }
        }
        Ok(())
    }

    fn conflict(&mut self, group: &[Obstruction], before: Option<&Obstruction>) -> Result<()> {
        let o = &group[0];
        ensure!(!o.causes.is_empty(), "missing cause of loss");
        if let Some(prev) = before {
            ensure!(
                o.possible == prev.possible,
                "different certainty in a group"
            );
            self.target(&o.owner, o.through)?;
        } else {
            self.subject(&o.owner, o.through)?;
        }
        for (i, item) in group.iter().enumerate().skip(1) {
            self.take(if i + 1 != group.len() {
                ", "
            } else if i == 1 {
                " and "
            } else {
                ", and "
            })?;
            self.target(&item.owner, item.through)?;
        }
        if let Some(prev) = before.filter(|_| !o.possible) {
            let ([(verb, _)], [(current, rows)]) = (&prev.causes[..], &o.causes[..]) else {
                bail!("a disjunction cannot account for all arrivals alongside a second reason");
            };
            if !matches!(verb, Change::Activation(Some(_))) && verb == current {
                return self.dates(rows);
            }
        }
        if o.possible {
            self.take(" may have")?;
        }
        let mut comma = false;
        for (i, (cause, lines)) in o.causes.iter().enumerate() {
            if i > 0 {
                self.take(if comma { ", or" } else { " or" })?;
            }
            self.change(cause, o.possible, group.len() > 1, lines)?;
            comma = matches!(cause, Change::Activation(Some(_)));
        }
        Ok(())
    }

    fn extension(&mut self, name: &str, e: &Extension) -> Result<()> {
        self.take("Using ")?;
        self.take(name)?;
        self.take(" would ")?;
        self.take(if e.conflict.is_none() {
            "conflict with"
        } else {
            "make"
        })?;
        self.take(match e.access.kind {
            BorrowKind::Shared => " the immutable borrow of ",
            BorrowKind::Mutable => " the mutable borrow of ",
            BorrowKind::Reserved => bail!("cannot extend a reservation"),
        })?;
        self.target(&e.owner, e.access.through)?;
        match &e.conflict {
            None => {
                ensure!(
                    e.access.kind == BorrowKind::Mutable && e.access.through && e.owner == name,
                    "no returning exclusive loan"
                );
                self.take(format!(" on L{}", e.from))
            }
            Some((why, row)) => {
                self.take(format!(" on L{} conflict with the ", e.from))?;
                self.take(match why {
                    Change::Borrow => "mutable borrow",
                    Change::SharedBorrow => "immutable borrow",
                    Change::Formatting => "call, which ends",
                    Change::Read => "read",
                    Change::Update => "update",
                    Change::Reservation => "reservation",
                    Change::Activation(_) => "call",
                    Change::End => "end of the scope",
                    Change::Assignment => "assignment",
                    Change::Move => "move",
                })?;
                self.take(format!(" on L{row}"))
            }
        }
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
            next(self)?;
            self.take(x)?;
            self.addresses(&a.targets, allowed.through().is_some())?;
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
        let missing = a.empty || !a.moves.is_empty();
        if missing && !hidden && a.obstacles.is_empty() {
            ensure!(!allowed.read(), "read despite missing value");
            self.take(format!(", so you can’t use {x}"))?;
            self.offer(" until you assign it a new value", allowed)?;
        }
        if a.opposite {
            ensure!(
                !a.empty
                    && a.obstacles.is_empty()
                    && a.restrictions.len() == 1
                    && a.restrictions[0].holders.len() == 1
                    && !a.moves.is_empty()
                    && allowed.refuses_assignment(),
                "not complementary"
            );
            next(self)?;
            self.take(format!("Otherwise, {x} is borrowed immutably by "))?;
            let holder = &a.restrictions[0].holders[0];
            self.take(&holder.name)?;
            if let Some(call) = holder.from.as_ref().filter(|s| !s.ends_with(']')) {
                self.take(format!(" (from {call})"))?;
            }
            if !hidden {
                self.take(format!(", so you can’t assign to {x} either"))?;
            }
        } else {
            for r in &a.restrictions {
                next(self)?;
                self.restriction(x, r)?;
            }
        }
        let mut run = 0;
        let mut i = 0;
        while i < a.obstacles.len() {
            let o = &a.obstacles[i];
            let mut end = i + 1;
            if !o.possible
                && o.causes.len() == 1
                && o.causes[0].1.len() == 1
                && !matches!(o.causes[0].0, Change::Activation(Some(_)))
            {
                while a
                    .obstacles
                    .get(end)
                    .is_some_and(|x| !x.possible && x.causes == o.causes)
                {
                    end += 1;
                }
            }
            let mut before = None;
            if o.possible && i != 0 && a.obstacles[i - 1].possible {
                before = Some(&a.obstacles[i - 1]);
                self.take(", or ")?;
            } else if run == 0 || o.possible {
                next(self)?;
            } else {
                let more = a.obstacles.get(end).is_some_and(|r| !r.possible);
                self.take(match (more, run) {
                    (true, _) => ", ",
                    (false, 1) => " and ",
                    _ => ", and ",
                })?;
                before = Some(&a.obstacles[i - 1]);
            }
            self.conflict(&a.obstacles[i..end], before)?;
            run = if o.possible { 0 } else { run + 1 };
            i = end;
        }
        if let Some(e) = &a.extension {
            next(self)?;
            self.extension(x, e)?;
        }
        ensure!(!first, "no reason");
        let lost = missing || !a.obstacles.is_empty();
        if a.extension.is_some() {
            ensure!(
                !lost && !hidden && !allowed.read(),
                "extension at a lost or readable name"
            );
            self.take(format!(", so you can’t use {x} here"))?;
            if self.offer(". You can reassign ", allowed)? {
                self.take(x)?;
            }
        } else if !a.obstacles.is_empty() {
            ensure!(!allowed.read(), "read after conflict");
            self.take(format!(", so you can’t use {x}"))?;
            if a.via.is_some() {
                ensure!(lost, "a restriction alone does not require a new value");
                self.offer("’s old value", allowed)?;
            } else {
                if self.offer(" until you assign it a new value", allowed)? {
                    ensure!(lost, "a restriction alone does not require a new value");
                }
            }
        } else if !missing && !hidden && !allowed.read() && allowed.through().is_none() {
            let last = a.restrictions.last().context("no restriction")?;
            ensure!(
                last.access.kind == BorrowKind::Mutable && !allowed.offers_assignment(),
                "no exclusive restriction explains the refusal"
            );
            self.take(format!(", so you can’t use {x} here"))?;
        }
        if !a.restrictions.is_empty() {
            self.take(if a.several {
                ". The last of these borrows"
            } else if a.restrictions.len() > 1 {
                ". Any such borrow"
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
                        .restrictions
                        .iter()
                        .find(|k| k.access.kind == BorrowKind::Mutable);
                    ensure!(
                        exclusive.is_some() != t.read && !a.restrictions.is_empty(),
                        "missing through restriction"
                    );
                    self.through_permission(x, exclusive.is_some(), allowed)?;
                }
            }
        } else if allowed.read() && !a.restrictions.is_empty() {
            self.permission(x, &a.restrictions, allowed)?;
        }
        Ok(())
    }
}
