//! At a break the proposed action is either permitted or refused.
//! Different reasons for the answer can have different supports.
use super::*;

impl Extension {
    fn explain(&self, name: &str) -> String {
        let kind = if self.access.kind == BorrowKind::Shared {
            "immutable"
        } else {
            "mutable"
        };
        let what = self.access.target(&self.owner);
        let from = self.from;
        if let Some((cause, line)) = &self.conflict {
            let event = match cause {
                Change::Move => "move",
                Change::Assignment => "assignment",
                Change::End => "end of the scope",
                Change::Read => "read",
                Change::Update => "update",
                Change::SharedBorrow => "immutable borrow",
                Change::Reservation => "reservation",
                Change::Borrow => "mutable borrow",
                Change::Activation(_) | Change::Checked(_) => "call",
            };
            format!("Using {name} would make the {kind} borrow of {what} on L{from} conflict with the {event} on L{line}")
        } else {
            format!("Using {name} would keep the {kind} borrow of {what} from L{from} alive during that very use")
        }
    }
}

impl Keeper {
    fn borrowing(&self, owner: &str) -> String {
        let place = self.access.target(owner);
        let who = &self.name;
        if self.access.kind == BorrowKind::Reserved {
            return format!("{who} has reserved a mutable borrow of {place}");
        }
        let shared = self.access.kind == BorrowKind::Shared;
        if self.lifetime {
            let how = if shared { "immutable" } else { "mutable" };
            let verb = if self.possible {
                "may still need"
            } else {
                "still needs"
            };
            return format!("Rust {verb} the {how} borrow of {place} for {who}");
        }
        let what = subject(owner, self.access.through);
        let verb = if self.possible { "may be" } else { "is" };
        if shared {
            format!("{what} {verb} borrowed immutably by {who}")
        } else if self.indirect {
            format!("{what} {verb} borrowed mutably through {who}")
        } else {
            format!("{what} {verb} borrowed mutably by {who}")
        }
    }
}

impl Obstruction {
    fn explain(&self, prior: Option<&Self>) -> String {
        let mut text = match prior {
            None => subject(&self.owner, self.through),
            Some(_) if self.through => format!("what {} points to", self.owner),
            Some(_) => self.owner.clone(),
        };
        // In a conjunction of certainties, the preceding verb can
        // govern this subject too. A named call stays with its date.
        if let Some(p) = prior {
            if let ([(a, _)], [(b, lines)]) = (&p.causes[..], &self.causes[..]) {
                if !self.possible
                    && a == b
                    && !matches!(b, Change::Activation(Some(_)) | Change::Checked(_))
                {
                    return format!("{text} {}", dates(lines));
                }
            }
        }
        text.push_str(if self.possible { " may have " } else { " " });
        for (i, (cause, lines)) in self.causes.iter().enumerate() {
            if i != 0 {
                if matches!(self.causes[i - 1].0, Change::Activation(Some(_))) {
                    text.push(',');
                }
                text.push_str(" or ");
            }
            text.push_str(&cause.phrase(self.possible, lines));
        }
        text
    }
}

impl Across {
    pub(super) fn say(&self, allowed: Permissions, hidden: bool) -> String {
        let name = &self.name;
        let mut facts = vec![];
        if !self.targets.is_empty() {
            let lists = self
                .targets
                .iter()
                .map(|target| match target {
                    Referent::Element(list) => Some(list.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>();
            if let Some(lists) = lists {
                facts.push(format!(
                    "{name} holds an immutable reference copied out of {}",
                    disjunction(&lists)
                ));
            } else {
                let how = if allowed.through().is_some() {
                    "a mutable"
                } else {
                    "an immutable"
                };
                facts.push(format!(
                    "{name} is {how} reference to {}",
                    Referent::alternatives(&self.targets)
                ));
            }
        }
        if self.empty {
            facts.push(format!("{name} may have no value yet"));
        }
        if !self.moves.is_empty() {
            let mut moved = format!("{name} may have moved {}", dates(&self.moves));
            if self.opposite && !hidden {
                moved.push_str(&format!(", so you can’t use {name}"));
            }
            facts.push(moved);
        }
        if self.opposite {
            let who = &self.keepers[0].name;
            let mut text = format!("Otherwise, {name} is borrowed immutably by {who}");
            if !hidden && allowed.refuses_assignment() {
                text.push_str(&format!(", so you can’t assign to {name} either"));
            }
            facts.push(text);
        } else {
            for k in &self.keepers {
                facts.push(k.borrowing(name));
            }
        }
        for group in self.obstacles.chunk_by(|a, b| a.possible == b.possible) {
            let mut prior = None;
            let mut clauses = Vec::new();
            for reason in group {
                clauses.push(reason.explain(prior));
                prior = Some(reason);
            }
            facts.push(if group[0].possible {
                clauses.join(", or ")
            } else {
                conjunction(&clauses)
            });
        }
        if let Some(e) = &self.extension {
            facts.push(e.explain(name));
        }
        let mut answer = facts.join(". ");
        let pointer = allowed.through().is_some()
            && !hidden
            && !self.empty
            && self.moves.is_empty()
            && self.obstacles.is_empty()
            && self.extension.is_none();
        if self.extension.is_some() {
            answer.push_str(&format!(", so you can’t use {name} here"));
            if allowed.offers_assignment() {
                answer.push_str(&format!(". You can reassign {name}"));
            }
        } else if !pointer
            && !self.opposite
            && !allowed.read()
            && (!hidden || !self.obstacles.is_empty())
        {
            if self.via.is_some() && allowed.offers_assignment() {
                answer.push_str(&format!(", so you can’t use {name}’s old value"));
            } else {
                answer.push_str(&format!(", {}", unavailable(name, allowed)));
            }
        }
        if !self.until.is_empty() {
            let which = if self.several || self.keepers.len() > 1 {
                "The last borrow"
            } else {
                "This borrow"
            };
            answer.push_str(&format!(". {which} ends {}", dates(&self.until)));
        }
        answer.push('.');
        if let Some(why) = &self.via {
            answer.push_str(&why.sentence(name, allowed.offers_assignment()));
        }
        if pointer {
            answer.push(' ');
            answer.push_str(&through_permission(name, allowed));
        } else if allowed.read() && !self.keepers.is_empty() {
            answer.push(' ');
            answer.push_str(&while_borrowed(name));
        }
        answer
    }
}
