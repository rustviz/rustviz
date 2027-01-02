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
        let cause = match act.change {
            Change::Reservation | Change::Activation(None) => Change::Borrow,
            _ => act.change.clone(),
        };
        let certain = !conditional(arrivals, act.visits)?;
        declarations.insert(act.owner.as_str(), act.declaration);
        let key = (
            &act.owner,
            act.through,
            certain.then_some((cause.clone(), act.line)),
        );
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
    for group in result.chunk_by_mut(|a, b| a.single() && b.single()) {
        group.sort_by_key(|o| (o.causes[0].1[0], declarations[o.owner.as_str()]));
    }
    Ok(result)
}

impl Reader<'_> {
    fn conflict(&mut self, group: &[Obstruction], before: Option<&Obstruction>) -> Result<()> {
        let o = &group[0];
        ensure!(!o.causes.is_empty(), "missing cause of loss");
        if let Some(prev) = before {
            ensure!(
                !o.possible && !prev.possible,
                "uncertain action in conjunction"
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
        if let Some(prev) = before {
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

    pub(super) fn conflicts(&mut self, evidence: &Conflicts) -> Result<()> {
        let items = obstructions(evidence)?;
        ensure!(!items.is_empty(), "missing explanation");
        let mut run = 0;
        let mut i = 0;
        while i < items.len() {
            let o = &items[i];
            let mut end = i + 1;
            if o.single() && !matches!(o.causes[0].0, Change::Activation(Some(_))) {
                while items
                    .get(end)
                    .is_some_and(|x| !x.possible && x.causes == o.causes)
                {
                    end += 1;
                }
            }
            let mut before = None;
            if run == 0 || !o.single() {
                if i != 0 {
                    self.take(". ")?;
                }
            } else {
                let more = items.get(end).is_some_and(Obstruction::single);
                self.take(match (more, run) {
                    (true, _) => ", ",
                    (false, 1) => " and ",
                    _ => ", and ",
                })?;
                before = Some(&items[i - 1]);
            }
            self.conflict(&items[i..end], before)?;
            run = if o.single() { run + 1 } else { 0 };
            i = end;
        }
        Ok(())
    }

    fn action(&mut self, action: &Act, domain: u64) -> Result<()> {
        ensure!(domain & action.visits != 0, "unrelated action");
        let uncertain = conditional(domain, action.visits)?;
        let past = action.order == Relative::Before;
        if action.change == Change::Reservation {
            self.take("Rust ")?;
            self.take(match (uncertain, past) {
                (true, true) => "may have reserved",
                (true, false) => "may reserve",
                (false, false) => "reserves",
                (false, true) => "reserved",
            })?;
            self.take(" a mutable borrow of ")?;
            self.target(&action.owner, action.through)?;
        } else {
            if action.order == Relative::Apart {
                self.target(&action.owner, action.through)?;
            } else {
                self.subject(&action.owner, action.through)?;
            }
            self.take(" ")?;
            if uncertain {
                self.take(if past { "may have " } else { "may " })?;
            }
            match &action.change {
                Change::Move => self.take(if past {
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
                        Change::Read => "read",
                        Change::Update => "updated",
                        Change::Assignment => "reassigned",
                        Change::Borrow => "borrowed mutably",
                        Change::Activation(None) => "borrowed mutably by the call",
                        Change::Activation(Some(call)) => {
                            self.take("borrowed mutably once ")?;
                            self.take(call)?;
                            if past {
                                "’s arguments were ready,"
                            } else {
                                "’s arguments are ready,"
                            }
                        }
                        Change::SharedBorrow => "borrowed immutably",
                        Change::Formatting => {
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
            Change::SharedBorrow => "immutable",
            Change::Borrow => "mutable",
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
                self.target(&issue.owner, issue.through)?;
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
                issue.change == Change::Borrow && issue.through && issue.owner == name,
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
                .is_some_and(|c| matches!(c.change, Change::SharedBorrow | Change::Borrow))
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
            self.target(&issue.owner, issue.through)?;
            self.dates(&[issue.line])?;
        }
        if let Some(conflict) = &e.conflict {
            self.take(" conflict with ")?;
            if second && !first {
                return self.take("that");
            }
            self.take(if second { "that " } else { "the " })?;
            self.take(match conflict.change {
                Change::Borrow => "mutable borrow",
                Change::SharedBorrow => "immutable borrow",
                Change::Formatting if !second => "call, which ends",
                Change::Read => "read",
                Change::Update => "update",
                Change::Reservation => "reservation",
                Change::Activation(_) | Change::Formatting => "call",
                Change::End => "end of the scope",
                Change::Assignment => "assignment",
                Change::Move => "move",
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
            ensure!(a.targets.len() >= 2, "missing alternative");
            next(self)?;
            self.take(x)?;
            self.take(if allowed.through().is_some() {
                " is a mutable"
            } else {
                " is an immutable"
            })?;
            self.take(" reference to ")?;
            self.objects(&a.targets)?;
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
                    && partial(a.restrictions[0].coverage)?
                    && !a.moves.is_empty()
                    && allowed.refuses_assignment(),
                "not complementary"
            );
            next(self)?;
            self.take(format!("Otherwise, {x} is borrowed immutably by "))?;
            self.take(&a.restrictions[0].holders[0].name)?;
            if !hidden {
                self.take(format!(", so you can’t assign to {x} either"))?;
            }
        } else {
            for r in &a.restrictions {
                next(self)?;
                self.restriction(x, r)?;
            }
        }
        if !a.obstacles.is_empty() {
            next(self)?;
            self.conflicts(&a.obstacles)?;
        }
        if let Some(e) = &a.extension {
            next(self)?;
            self.extension(x, e)?;
        }
        ensure!(!first, "no reason");
        let lost = missing || !a.obstacles.is_empty();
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
        } else if !a.obstacles.is_empty() {
            ensure!(!allowed.read(), "read after conflict");
            self.take(format!(", so you can’t use {x}"))?;
            self.offer(" until you assign it a new value", allowed)?;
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
