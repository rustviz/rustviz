//! Joined claims have a finite sequence of witnessed clauses, one
//! permission and at most one date clause for the last restriction.
use super::*;
use crate::steps::words::{Across, Act, Conflicts, Extension, Relative};

// A written occurrence may have visits outside this sentence.
fn conditional(arrivals: u64, visits: u64) -> Result<bool> {
    partial(Coverage {
        arrivals,
        on: visits & arrivals,
    })
}

struct Obstruction {
    owner: String,
    through: bool,
    possible: bool,
    causes: Vec<(Change, Vec<usize>)>,
}

impl Obstruction {
    fn single(&self) -> bool {
        !self.possible && self.causes.len() == 1 && self.causes[0].1.len() == 1
    }
}

// Partition the local causes by place. A fact which holds on
// every arrival is its own clause. For the remaining alternatives
// take the union *within* the clause. Conjunctions cannot borrow
// coverage from another subject.
fn obstructions(evidence: &Conflicts) -> Result<Vec<Obstruction>> {
    let mut order = vec![];
    let mut categories = BTreeMap::new();
    let mut declarations = BTreeMap::new();
    let arrivals = evidence.arrivals;
    for act in &evidence.acts {
        ensure!(
            act.order == Relative::Before && act.visits & arrivals != 0,
            "no past action"
        );
        let cause = match &act.change {
            Change::Reservation(field) | Change::Activation { call: None, field } => {
                Change::Borrow(field.clone())
            }
            _ => act.change.clone(),
        };
        let certain = !conditional(arrivals, act.visits)?;
        let mut name = act.owner.clone();
        let mut through = act.through;
        if let Some(field) = act.change.field() {
            name = crate::steps::audit::part(&name, field);
            through = false;
        }
        declarations.insert(name.clone(), act.declaration);
        let key = (name, through, certain.then_some((cause.clone(), act.line)));
        let (support, alternatives) = categories.entry(key.clone()).or_insert_with(|| {
            order.push(key);
            (0, Vec::<(Change, BTreeSet<usize>)>::new())
        });
        *support |= act.visits;
        if let Some((_, dates)) = alternatives.iter_mut().find(|(c, _)| *c == cause) {
            dates.insert(act.line);
        } else {
            alternatives.push((cause, BTreeSet::from([act.line])));
        }
    }
    let mut result = vec![];
    for key in order {
        let (support, mut alternatives) = categories.remove(&key).unwrap();
        alternatives.sort_by_key(|(_, lines)| *lines.first().unwrap());
        result.push(Obstruction {
            owner: key.0.clone(),
            through: key.1,
            possible: conditional(arrivals, support)?,
            causes: alternatives
                .into_iter()
                .map(|(k, v)| (k, v.into_iter().collect()))
                .collect(),
        });
    }
    result.sort_by_key(|o| o.possible);
    for group in result.chunk_by_mut(|a, b| !a.possible && !b.possible) {
        group.sort_by_key(|o| (o.causes[0].1[0], declarations[o.owner.as_str()]));
    }
    Ok(result)
}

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

    fn conflict(
        &mut self,
        group: &[Obstruction],
        before: Option<&Obstruction>,
        initial: bool,
    ) -> Result<()> {
        let o = &group[0];
        ensure!(!o.causes.is_empty(), "missing cause of loss");
        if let Some(prev) = before {
            ensure!(
                !prev.possible || o.possible,
                "certainty after possible loss"
            );
        }
        if initial {
            self.subject(&o.owner, o.through)?;
        } else {
            self.target(&o.owner, o.through)?;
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
            if let ([(verb, _)], [(current, rows)]) = (&prev.causes[..], &o.causes[..]) {
                if !matches!(verb, Change::Activation { call: Some(_), .. }) && verb == current {
                    return self.dates(rows);
                }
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
            comma = matches!(cause, Change::Activation { call: Some(_), .. });
        }
        Ok(())
    }

    pub(super) fn conflicts(&mut self, evidence: &Conflicts, missing: bool) -> Result<()> {
        let items = obstructions(evidence)?;
        ensure!(!items.is_empty(), "missing explanation");
        let mut run = 0;
        let mut i = 0;
        while i < items.len() {
            let o = &items[i];
            let mut end = i + 1;
            if o.single() && !matches!(o.causes[0].0, Change::Activation { call: Some(_), .. }) {
                while items
                    .get(end)
                    .is_some_and(|x| !x.possible && x.causes == o.causes)
                {
                    end += 1;
                }
            }
            let before = i.checked_sub(1).map(|n| &items[n]);
            if let Some(previous) = before {
                if o.possible {
                    self.take(if previous.possible { ", or " } else { ", and " })?;
                } else {
                    let more = items.get(end).is_some_and(|r| !r.possible);
                    self.take(match (more, run) {
                        (true, _) => ", ",
                        (false, 1) => " and ",
                        _ => ", and ",
                    })?;
                }
            } else if missing {
                self.take(", and ")?;
            }
            self.conflict(&items[i..end], before, !missing && i == 0)?;
            run = if o.possible { 0 } else { run + 1 };
            i = end;
        }
        Ok(())
    }

    fn action_subject(&mut self, action: &Act, initial: bool) -> Result<()> {
        if let Some(field) = action.change.field() {
            self.take(crate::steps::audit::part(&action.owner, field))
        } else if initial {
            self.subject(&action.owner, action.through)
        } else {
            self.target(&action.owner, action.through)
        }
    }
    fn action(&mut self, action: &Act, domain: u64) -> Result<()> {
        ensure!(domain & action.visits != 0, "unrelated action");
        let uncertain = conditional(domain, action.visits)?;
        let past = action.order == Relative::Before;
        if matches!(action.change, Change::Reservation(_)) {
            self.take("Rust ")?;
            self.take(match (uncertain, past) {
                (true, true) => "may have reserved",
                (true, false) => "may reserve",
                (false, false) => "reserves",
                (false, true) => "reserved",
            })?;
            self.take(" a mutable borrow of ")?;
            self.action_subject(action, false)?;
        } else {
            if action.order == Relative::Apart {
                self.action_subject(action, false)?;
            } else {
                self.action_subject(action, true)?;
            }
            self.take(" ")?;
            if uncertain {
                self.take(if past { "may have " } else { "may " })?;
            }
            match &action.change {
                Change::Move(_) => self.take(if past {
                    "moved"
                } else if uncertain {
                    "move"
                } else {
                    "moves"
                })?,
                Change::End => self.take(if past {
                    "gone out of scope"
                } else if uncertain {
                    "go out of scope"
                } else {
                    "goes out of scope"
                })?,
                cause => {
                    self.take(if past {
                        "been "
                    } else if uncertain {
                        "be "
                    } else {
                        "is "
                    })?;
                    let verb = match cause {
                        Change::Read(_) => "read",
                        Change::Update(_) => "updated",
                        Change::Assignment(_) => "reassigned",
                        Change::Borrow(_) => "borrowed mutably",
                        Change::Activation { call: None, .. } => "borrowed mutably by the call",
                        Change::Activation {
                            call: Some(call), ..
                        } => {
                            self.take("borrowed mutably once ")?;
                            self.take(call)?;
                            if past {
                                "’s arguments were ready,"
                            } else {
                                "’s arguments are ready,"
                            }
                        }
                        Change::SharedBorrow(_) => "borrowed immutably",
                        Change::Formatting(_) => {
                            if past {
                                "borrowed immutably by the call that ended"
                            } else {
                                "borrowed immutably by the call that ends"
                            }
                        }
                        _ => bail!("no such action"),
                    };
                    self.take(verb)?;
                }
            }
        }
        self.dates(&[action.line])
    }

    fn qualify(&mut self, action: &Act, arrivals: u64) -> Result<bool> {
        ensure!(
            arrivals != 0 && action.visits & arrivals != 0,
            "empty support"
        );
        if !conditional(arrivals, action.visits)? {
            return Ok(false);
        }
        self.action(action, arrivals)?;
        self.take(". ")?;
        Ok(true)
    }

    fn extension(&mut self, name: &str, e: &Extension) -> Result<()> {
        let issue = &e.issue;
        let kind = match issue.change {
            Change::SharedBorrow(_) => "immutable",
            Change::Borrow(_) => "mutable",
            _ => bail!("cannot extend this action"),
        };
        let first = self.qualify(issue, e.arrivals)?;
        if let Some(arm) = e.other {
            let act = e.conflict.as_ref().context("no obstacle in sibling")?;
            ensure!(
                act.order == Relative::Apart
                    && arm.entrances & e.arrivals == 0
                    && act.visits & !arm.entrances == 0
                    && e.witnesses != 0
                    && e.witnesses & !act.visits == 0,
                "wrong extent of other arm"
            );
            self.take(format!("Using {name} here "))?;
            self.take(
                if partial(Coverage {
                    arrivals: act.visits,
                    on: e.witnesses,
                })? {
                    "could"
                } else {
                    "would"
                },
            )?;
            self.take(" also keep ")?;
            if first {
                self.take("that borrow alive")?;
            } else {
                self.action_subject(issue, false)?;
                self.take(" borrowed")?;
            }
            self.take(" in ")?;
            self.take(match arm.kind {
                Alternative::Arm => "another arm",
                Alternative::Branch => "the other branch",
            })?;
            self.take(", where ")?;
            return self.action(act, arm.entrances);
        }
        let second = if let Some(c) = &e.conflict {
            self.qualify(c, e.arrivals)?
        } else {
            ensure!(
                matches!(issue.change, Change::Borrow(_)) && issue.through && issue.owner == name,
                "no returning exclusive loan"
            );
            false
        };
        self.take("Using ")?;
        self.take(name)?;
        self.take(" would ")?;
        if first
            && second
            && e.conflict
                .as_ref()
                .is_some_and(|c| matches!(c.change, Change::SharedBorrow(_) | Change::Borrow(_)))
        {
            return self.take("make those two borrows conflict");
        }
        self.take(if e.conflict.is_none() {
            "conflict with "
        } else {
            "make "
        })?;
        if first {
            self.take("that borrow")?;
        } else {
            self.take(format!("the {kind} borrow of "))?;
            self.action_subject(issue, false)?;
            self.dates(&[issue.line])?;
        }
        if let Some(conflict) = &e.conflict {
            self.take(" conflict with ")?;
            if second && !first {
                return self.take("that");
            }
            self.take(if second { "that " } else { "the " })?;
            self.take(match conflict.change {
                Change::Borrow(_) => "mutable borrow",
                Change::SharedBorrow(_) => "immutable borrow",
                Change::Formatting(_) if !second => "call, which ends",
                Change::Read(_) => "read",
                Change::Update(_) => "update",
                Change::Reservation(_) => "reservation",
                Change::Activation { .. } | Change::Formatting(_) => "call",
                Change::End => "end of the scope",
                Change::Assignment(_) => "assignment",
                Change::Move(_) => "move",
            })?;
            if !second {
                self.dates(&[conflict.line])?;
            }
        }
        Ok(())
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
        let missing = a.empty || a.moves.is_some();
        let lost = missing || !a.obstacles.is_empty();
        if lost {
            next(self)?;
        }
        if missing {
            self.take(x)?;
            if let Some(m) = &a.moves {
                self.movement(m, a.empty)?;
            } else {
                self.take(" may have no value yet")?;
            }
        }
        if !a.obstacles.is_empty() {
            self.conflicts(&a.obstacles, missing)?;
        }
        if lost && (!hidden || !a.obstacles.is_empty()) {
            ensure!(!allowed.read(), "read despite loss");
            self.take(format!(", so you can’t use {x}"))?;
            if a.via.is_some() {
                self.offer("’s old value", allowed)?;
            } else {
                self.offer(" until you assign it a new value", allowed)?;
            }
        }
        if let Some(parts) = &a.fields {
            ensure!(
                !a.opposite && a.restrictions.is_empty(),
                "two accounts of the same loan"
            );
            for (place, m) in &parts.missing {
                next(self)?;
                self.take(place)?;
                self.movement(m, false)?;
            }
            for loan in &parts.loans {
                next(self)?;
                let may = partial(loan.coverage)?;
                if loan.access.kind == BorrowKind::Reserved {
                    self.take(&loan.holder)?;
                    self.take(if may { " may have" } else { " has" })?;
                    self.take(" reserved a mutable borrow of ")?;
                    self.target(&loan.place, loan.access.through)?;
                } else {
                    self.subject(&loan.place, loan.access.through)?;
                    match (may, loan.indirect) {
                        (true, true) => self.take(" may still be")?,
                        (true, false) => self.take(" may be")?,
                        (false, true) => self.take(" is still")?,
                        (false, false) => self.take(" is")?,
                    }
                    self.take(" borrowed ")?;
                    self.take(if loan.access.kind == BorrowKind::Shared {
                        "immutably"
                    } else {
                        "mutably"
                    })?;
                    self.take(if loan.indirect { " through " } else { " by " })?;
                    self.take(&loan.holder)?;
                }
                self.take(if may {
                    ". Any such borrow ends"
                } else {
                    ". This borrow ends"
                })?;
                self.dates(&loan.until)?;
            }
        }
        if a.opposite {
            ensure!(
                !a.empty
                    && a.obstacles.is_empty()
                    && a.restrictions.len() == 1
                    && a.restrictions[0].holders.len() == 1
                    && partial(a.restrictions[0].coverage)?
                    && a.moves.is_some()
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
        if let Some(e) = &a.extension {
            next(self)?;
            self.extension(x, e)?;
        }
        ensure!(!first, "no reason");
        if let Some(e) = &a.extension {
            ensure!(
                !lost && !hidden && !allowed.read(),
                "extension at a lost or readable name"
            );
            self.take(if e.other.is_none() { ", so" } else { ". So" })?;
            self.take(format!(" you can’t use {x} here"))?;
            if self.offer(". You can reassign ", allowed)? {
                self.take(x)?;
            }
        } else if a.fields.is_none()
            && !lost
            && !hidden
            && !allowed.read()
            && allowed.through().is_none()
        {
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
        if let Some(parts) = &a.fields {
            let answer = !hidden && !lost && a.extension.is_none();
            if answer {
                if allowed.read() {
                    if let Some(through) = allowed.through() {
                        ensure!(through.read && !through.write, "wrong access to the record");
                        self.take(format!(
                            ". You can read through {x}, but you can’t assign to *{x} here"
                        ))?;
                    } else {
                        self.take(format!(
                            ". You can read {x}, but you can’t borrow it mutably here"
                        ))?;
                    }
                } else {
                    self.take(". You can’t use ")?;
                    if allowed.through().is_some() {
                        self.take("*")?;
                    }
                    self.take(x)?;
                    self.take(
                        if parts.readable.is_empty()
                            && parts.missing.iter().all(|(part, _)| {
                                !part.starts_with(&format!("{x}."))
                                    && !part.starts_with(&format!("{x} ("))
                            })
                            && parts.refill.is_empty()
                        {
                            " here"
                        } else {
                            " as a whole"
                        },
                    )?;
                }
            }
            if !parts.readable.is_empty() {
                self.take(". You can still read ")?;
                self.list(&parts.readable)?;
            }
            if !parts.movable.is_empty() {
                self.take(". You can also move ")?;
                self.list(&parts.movable)?;
            }
            if !parts.refill.is_empty() {
                self.take(". You can assign to ")?;
                self.list(&parts.refill)?;
            }
            if answer && allowed.offers_assignment() {
                self.take(format!(". You can give {x} a new value"))?;
            }
        } else if let Some(t) = allowed.through() {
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
