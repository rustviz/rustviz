//! At a break the proposed action is either permitted or refused.
//! Different reasons for the answer can have different supports.
use super::*;

impl Act {
    fn possible(&self, arrivals: u64) -> bool {
        self.visits & arrivals != arrivals
    }

    fn place(&self) -> String {
        if let Some(field) = self.change.field() {
            part(&self.owner, field)
        } else if self.through {
            format!("what {} points to", self.owner)
        } else {
            self.owner.clone()
        }
    }

    fn describe(&self, on: u64) -> String {
        let may = self.possible(on);
        let past = self.order == Relative::Before;
        let line = self.line;
        if matches!(self.change, Change::Reservation(_)) {
            let verb = match (past, may) {
                (true, true) => "may have reserved",
                (true, false) => "reserved",
                (false, true) => "may reserve",
                (false, false) => "reserves",
            };
            return format!(
                "Rust {verb} a mutable borrow of {} on L{line}",
                self.place()
            );
        }
        let who = if self.order == Relative::Apart || self.change.field().is_some() {
            self.place()
        } else {
            subject(&self.owner, self.through)
        };
        if past {
            let verb = if matches!(self.change, Change::Activation { call: None, .. }) {
                let be = if may { "been" } else { "was" };
                format!("{be} borrowed mutably by the call on L{line}")
            } else {
                self.change.phrase(may, 1, &[line])
            };
            let prefix = if may { "may have " } else { "" };
            return format!("{who} {prefix}{verb}");
        }
        let be = if may { "may be" } else { "is" };
        let action = match &self.change {
            Change::Move(_) => if may { "may move" } else { "moves" }.to_owned(),
            Change::End => if may {
                "may go out of scope"
            } else {
                "goes out of scope"
            }
            .to_owned(),
            Change::Assignment(_) => format!("{be} reassigned"),
            Change::Read(_) => format!("{be} read"),
            Change::Update(_) => format!("{be} updated"),
            Change::SharedBorrow(_) => format!("{be} borrowed immutably"),
            Change::Borrow(_) => format!("{be} borrowed mutably"),
            Change::Formatting(_) => format!("{be} borrowed immutably by the call that ends"),
            Change::Activation { call: None, .. } => format!("{be} borrowed mutably by the call"),
            Change::Activation {
                call: Some(call), ..
            } => {
                format!("{be} borrowed mutably once {call}’s arguments are ready,")
            }
            Change::Reservation(_) => unreachable!(),
        };
        format!("{who} {action} on L{line}")
    }
}

impl Extension {
    fn explain(&self, name: &str) -> String {
        let mut text = String::new();
        let first = self.issue.possible(self.arrivals);
        if first {
            text.push_str(&self.issue.describe(self.arrivals));
            text.push_str(". ");
        }
        if let (Some(other), Some(second)) = (self.other, &self.conflict) {
            // Qualify the relation separately from both actions.
            // Every incoming prefix can take the nested choices
            // leading to the obstacle. A previous replacement can
            // still prevent this particular extension there.
            let modal = if self.witnesses == second.visits {
                "would"
            } else {
                "could"
            };
            let what = if first {
                "that borrow alive".to_owned()
            } else {
                format!("{} borrowed", self.issue.place())
            };
            let location = match other.kind {
                Alternative::Branch => "the other branch",
                Alternative::Arm => "another arm",
            };
            let obstacle = second.describe(other.entrances);
            return format!(
                "{text}Using {name} here {modal} also keep {what} in {location}, where {obstacle}"
            );
        }
        let issue = if first {
            "that borrow".to_owned()
        } else {
            let kind = if matches!(self.issue.change, Change::SharedBorrow(_)) {
                "immutable"
            } else {
                "mutable"
            };
            format!(
                "the {kind} borrow of {} on L{}",
                self.issue.place(),
                self.issue.line
            )
        };
        let Some(second) = &self.conflict else {
            return format!("{text}Using {name} would conflict with {issue}");
        };
        let event = match second.change {
            Change::Move(_) => "move",
            Change::Assignment(_) => "assignment",
            Change::End => "end of the scope",
            Change::Read(_) => "read",
            Change::Update(_) => "update",
            Change::SharedBorrow(_) => "immutable borrow",
            Change::Formatting(_) | Change::Activation { .. } => "call",
            Change::Reservation(_) => "reservation",
            Change::Borrow(_) => "mutable borrow",
        };
        let object = if second.possible(self.arrivals) {
            text.push_str(&second.describe(self.arrivals));
            text.push_str(". ");
            if first && matches!(second.change, Change::Borrow(_) | Change::SharedBorrow(_)) {
                return format!("{text}Using {name} would make those two borrows conflict");
            }
            if first {
                format!("that {event}")
            } else {
                "that".to_owned()
            }
        } else {
            let which = if matches!(second.change, Change::Formatting(_)) {
                ", which ends"
            } else {
                ""
            };
            format!("the {event}{which} on L{}", second.line)
        };
        format!("{text}Using {name} would make {issue} conflict with {object}")
    }
}

// The final, visible alternatives for one place. Build these
// only after collecting the support of each written occurrence.
struct Obstruction {
    owner: String,
    through: bool,
    causes: Vec<(Change, Vec<usize>)>,
    possible: bool,
}

impl Conflicts {
    pub(super) fn explain(&self, initial: bool) -> String {
        let mut list = Vec::<(Obstruction, u64, bool, usize)>::new();
        for act in &self.acts {
            let fixed = !act.possible(self.arrivals);
            let cause = act.change.phrase_key();
            let owner = if let Some(field) = cause.field() {
                part(&act.owner, field)
            } else {
                act.owner.clone()
            };
            let through = act.through && cause.field().is_none();
            let pos = list.iter().position(|(o, _, certain, declaration)| {
                *declaration == act.declaration
                    && o.through == through
                    && o.owner == owner
                    && *certain == fixed
                    && (!fixed || (o.causes[0].0 == cause && o.causes[0].1[0] == act.line))
            });
            if let Some(pos) = pos {
                let (g, support, _, _) = &mut list[pos];
                *support |= act.visits;
                if let Some((_, rows)) = g.causes.iter_mut().find(|(c, _)| *c == cause) {
                    rows.push(act.line);
                } else {
                    g.causes.push((cause.clone(), vec![act.line]));
                }
            } else {
                list.push((
                    Obstruction {
                        owner,
                        through,
                        possible: false,
                        causes: vec![(cause.clone(), vec![act.line])],
                    },
                    act.visits,
                    fixed,
                    act.declaration,
                ))
            }
        }
        for (o, w, _, _) in &mut list {
            o.possible = self.arrivals & !*w != 0;
            for (_, lines) in &mut o.causes {
                lines.sort_unstable();
                lines.dedup();
            }
            o.causes.sort_by_key(|(_, rows)| rows[0]);
        }
        // Put certainties in written order, followed by the possible
        // first conflicts in first-witness order.
        list.sort_by_key(|(o, ..)| o.possible);
        let fixed = list.partition_point(|(o, ..)| !o.possible);
        list[..fixed].sort_by_key(|(o, _, _, decl)| (o.causes[0].1[0], *decl));
        let reasons: Vec<_> = list.into_iter().map(|(o, ..)| o).collect();
        let mut facts = vec![];
        let mut prior = None;
        for group in reasons.chunk_by(|a, b| a.possible == b.possible) {
            let mut clauses = Vec::new();
            for subjects in group.chunk_by(Obstruction::together) {
                clauses.push(Obstruction::explain(
                    subjects,
                    prior,
                    initial && prior.is_none(),
                ));
                prior = subjects.last();
            }
            facts.push(if group[0].possible {
                clauses.join(", or ")
            } else {
                conjunction(&clauses)
            });
        }
        facts.join(", and ")
    }
}

impl Obstruction {
    // Only one certain action on one date can have a joint
    // subject. Two possibilities can have disjoint witnesses.
    fn together(&self, next: &Self) -> bool {
        !self.possible
            && !next.possible
            && self.causes == next.causes
            && matches!(&self.causes[..],[(cause,lines)] if lines.len()==1 && !matches!(cause, Change::Activation{call:Some(_),..}))
    }

    fn explain(group: &[Self], prior: Option<&Self>, initial: bool) -> String {
        let reason = &group[0];
        let names = group
            .iter()
            .enumerate()
            .map(|(i, o)| {
                if i == 0 && initial {
                    subject(&o.owner, o.through)
                } else if o.through {
                    format!("what {} points to", o.owner)
                } else {
                    o.owner.clone()
                }
            })
            .collect::<Vec<_>>();
        let mut text = conjunction(&names);
        // In a conjunction of certainties, the preceding verb can
        // govern this subject too. A named call stays with its date.
        if let Some(p) = prior.filter(|_| !reason.possible) {
            if let ([(a, _)], [(b, lines)]) = (&p.causes[..], &reason.causes[..]) {
                if a == b && !matches!(b, Change::Activation { call: Some(_), .. }) {
                    return format!("{text} {}", dates(lines));
                }
            }
        }
        text.push_str(if reason.possible { " may have " } else { " " });
        for (i, (cause, lines)) in reason.causes.iter().enumerate() {
            if i != 0 {
                if matches!(
                    reason.causes[i - 1].0,
                    Change::Activation { call: Some(_), .. }
                ) {
                    text.push(',');
                }
                text.push_str(" or ");
            }
            text.push_str(&cause.phrase(reason.possible, group.len(), lines));
        }
        text
    }
}

impl FieldLoan {
    fn restriction(&self) -> String {
        let may = self.coverage.possible();
        let who = &self.holder;
        let clause = if self.access.kind == BorrowKind::Reserved {
            let verb = if may { "may have" } else { "has" };
            format!(
                "{who} {verb} reserved a mutable borrow of {}",
                self.access.target(&self.place)
            )
        } else {
            let place = subject(&self.place, self.access.through);
            let be = if may { "may be" } else { "is" };
            let how = if self.access.kind == BorrowKind::Shared {
                "immutably"
            } else {
                "mutably"
            };
            if self.indirect {
                let be = if may { "may still be" } else { "is still" };
                format!("{place} {be} borrowed {how} through {who}")
            } else {
                format!("{place} {be} borrowed {how} by {who}")
            }
        };
        let which = if may {
            "Any such borrow"
        } else {
            "This borrow"
        };
        format!("{clause}. {which} ends {}", dates(&self.until))
    }
}

impl FieldReasons {
    fn explain(&self, facts: &mut Vec<String>) {
        for (place, movement) in &self.missing {
            facts.push(movement.explain(place, false));
        }
        facts.extend(self.loans.iter().map(FieldLoan::restriction));
    }

    fn rights(&self, name: &str, allowed: Permissions, refusal: bool, out: &mut String) {
        if refusal {
            if !allowed.read() {
                let deref = if allowed.through().is_some() { "*" } else { "" };
                let whole = if !self.readable.is_empty()
                    || self.missing.iter().any(|(part, _)| {
                        part.strip_prefix(name)
                            .is_some_and(|tail| tail.starts_with('.') || tail.starts_with(" ("))
                    })
                    || !self.refill.is_empty()
                {
                    " as a whole"
                } else {
                    " here"
                };
                out.push_str(&format!(" You can’t use {deref}{name}{whole}."));
            } else if allowed.through().is_some() {
                out.push_str(&format!(
                    " You can read through {name}, but you can’t assign to *{name} here."
                ));
            } else {
                out.push_str(&format!(
                    " You can read {name}, but you can’t borrow it mutably here."
                ));
            }
        }
        for (verb, places) in [
            ("still read", &self.readable),
            ("also move", &self.movable),
            ("assign to", &self.refill),
        ] {
            if !places.is_empty() {
                out.push_str(&format!(" You can {verb} {}.", conjunction(places)));
            }
        }
        if refusal && allowed.offers_assignment() {
            out.push_str(&format!(" You can give {name} a new value."));
        }
    }
}

impl Across {
    // A call identifies a reference. A local identifies the object
    // it points to. Keep alternatives in each group in source order.
    fn addresses(&self, mutable: bool) -> String {
        let (kind, article) = if mutable {
            ("mutable", "a mutable")
        } else {
            ("immutable", "an immutable")
        };
        let mut phrases = Vec::new();
        let mut objects = Vec::new();
        let mut result = false;
        for address in &self.targets {
            match address {
                Referent::Result(f) if !f.ends_with(']') => {
                    phrases.push(if result {
                        format!("the one that {f} returned")
                    } else {
                        format!("the {kind} reference that {f} returned")
                    });
                    result = true;
                }
                Referent::Reborrow(f) => phrases.push(format!(
                    "{article} reborrow of the reference that {f} returned"
                )),
                Referent::ResultSlice(f) => {
                    phrases.push(format!("a slice of the String that {f}’s result refers to"))
                }
                _ => objects.push(address.clone()),
            }
        }
        if !objects.is_empty() {
            let names = Referent::alternatives(&objects);
            phrases.push(if result {
                format!("one to {names}")
            } else {
                format!("{article} reference to {names}")
            });
        }
        let options = match &phrases[..] {
            [a, b] => format!("{a}, or {b}"),
            _ => disjunction(&phrases),
        };
        format!("{} is {options}", self.name)
    }

    pub(super) fn say(&self, allowed: Permissions, hidden: bool) -> String {
        let name = &self.name;
        let mut facts = vec![];
        if !self.targets.is_empty() {
            facts.push(self.addresses(allowed.through().is_some()));
        }
        // Absence, a move and each first conflict can explain
        // the same refusal. A shared loan alone cannot do so.
        let mut reasons = Vec::new();
        let missing = self.empty || self.moves.is_some();
        if let Some(m) = &self.moves {
            reasons.push(m.explain(name, self.empty));
        } else if self.empty {
            reasons.push(format!("{name} may have no value yet"));
        }
        if !self.obstacles.is_empty() {
            reasons.push(self.obstacles.explain(!missing));
        }
        if !reasons.is_empty() {
            let mut explanation = reasons.join(", and ");
            if self.via.is_some() && allowed.offers_assignment() {
                explanation.push_str(&format!(", so you can’t use {name}’s old value"));
            } else if !hidden || !self.obstacles.is_empty() {
                explanation.push_str(&format!(", {}", unavailable(name, allowed)));
            }
            facts.push(explanation);
        }
        if let Some(parts) = &self.fields {
            parts.explain(&mut facts);
        }
        if self.opposite {
            let who = self.restrictions[0].who();
            let mut text = format!("Otherwise, {name} is borrowed immutably by {who}");
            if !hidden && allowed.refuses_assignment() {
                text.push_str(&format!(", so you can’t assign to {name} either"));
            }
            facts.push(text);
        } else {
            for k in &self.restrictions {
                facts.push(k.borrowing(name));
            }
        }
        if let Some(e) = &self.extension {
            facts.push(e.explain(name));
        }
        let mut answer = facts.join(". ");
        let pointer = allowed.through().is_some()
            && !hidden
            && !missing
            && self.obstacles.is_empty()
            && self.extension.is_none();
        if let Some(e) = &self.extension {
            let then = if e.other.is_some() { ". So" } else { ", so" };
            answer.push_str(&format!("{then} you can’t use {name} here"));
            if allowed.offers_assignment() {
                answer.push_str(&format!(". You can reassign {name}"));
            }
        } else if self.fields.is_none()
            && !hidden
            && !missing
            && self.obstacles.is_empty()
            && !pointer
            && !allowed.read()
        {
            answer.push_str(&format!(", so you can’t use {name} here"));
        }
        if !self.until.is_empty() {
            let which = if self.several {
                "The last of these borrows"
            } else if self.restrictions.len() > 1 {
                "Any such borrow"
            } else {
                "This borrow"
            };
            answer.push_str(&format!(". {which} ends {}", dates(&self.until)));
        }
        answer.push('.');
        if let Some(why) = &self.via {
            answer.push_str(&why.sentence(name, allowed.offers_assignment()));
        }
        if let Some(parts) = &self.fields {
            parts.rights(
                name,
                allowed,
                !hidden && !missing && self.obstacles.is_empty() && self.extension.is_none(),
                &mut answer,
            );
        } else if pointer {
            answer.push(' ');
            answer.push_str(&through_permission(name, allowed));
        } else if allowed.read() && !self.restrictions.is_empty() {
            answer.push(' ');
            answer.push_str(&while_borrowed(name, &self.restrictions));
        }
        answer
    }
}
