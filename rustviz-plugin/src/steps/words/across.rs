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
                Change::Formatting => "call, which ends",
                Change::Reservation => "reservation",
                Change::Borrow => "mutable borrow",
                Change::Activation(_) => "call",
            };
            format!("Using {name} would make the {kind} borrow of {what} on L{from} conflict with the {event} on L{line}")
        } else {
            format!("Using {name} would conflict with the {kind} borrow of {what} on L{from}")
        }
    }
}

impl Obstruction {
    // Only one certain action on one date can have a joint
    // subject. Two possibilities can have disjoint witnesses.
    fn together(&self, next: &Self) -> bool {
        !self.possible
            && !next.possible
            && self.causes == next.causes
            && matches!(&self.causes[..],[(cause,lines)] if lines.len()==1 && !matches!(cause, Change::Activation(Some(_))))
    }

    fn explain(group: &[Self], prior: Option<&Self>) -> String {
        let reason = &group[0];
        let names = group
            .iter()
            .enumerate()
            .map(|(i, o)| {
                if i == 0 && prior.is_none() {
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
                if a == b && !matches!(b, Change::Activation(Some(_))) {
                    return format!("{text} {}", dates(lines));
                }
            }
        }
        text.push_str(if reason.possible { " may have " } else { " " });
        for (i, (cause, lines)) in reason.causes.iter().enumerate() {
            if i != 0 {
                if matches!(reason.causes[i - 1].0, Change::Activation(Some(_))) {
                    text.push(',');
                }
                text.push_str(" or ");
            }
            text.push_str(&cause.phrase(reason.possible, group.len(), lines));
        }
        text
    }
}

impl Across {
    pub(super) fn say(&self, allowed: Permissions, hidden: bool) -> String {
        let name = &self.name;
        let mut facts = vec![];
        if !self.targets.is_empty() {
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
        if self.empty {
            facts.push(format!("{name} may have no value yet"));
        }
        let missing = self.empty || !self.moves.is_empty();
        if !self.moves.is_empty() {
            facts.push(format!("{name} may have moved {}", dates(&self.moves)));
        }
        // A missing value already prevents a read. A later clause
        // about a shared loan could never justify that refusal.
        if missing && !hidden && self.obstacles.is_empty() {
            let reason = facts.last_mut().unwrap();
            reason.push_str(", ");
            reason.push_str(&unavailable(name, allowed));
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
        for group in self.obstacles.chunk_by(|a, b| a.possible == b.possible) {
            let mut prior = None;
            let mut clauses = Vec::new();
            for reasons in group.chunk_by(Obstruction::together) {
                clauses.push(Obstruction::explain(reasons, prior));
                prior = reasons.last();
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
            && !missing
            && self.obstacles.is_empty()
            && self.extension.is_none();
        if self.extension.is_some() {
            answer.push_str(&format!(", so you can’t use {name} here"));
            if allowed.offers_assignment() {
                answer.push_str(&format!(". You can reassign {name}"));
            }
        } else if !self.obstacles.is_empty() {
            if self.via.is_some() && allowed.offers_assignment() {
                answer.push_str(&format!(", so you can’t use {name}’s old value"));
            } else {
                answer.push_str(&format!(", {}", unavailable(name, allowed)));
            }
        } else if !hidden && !missing && !pointer && !allowed.read() {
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
        if pointer {
            answer.push(' ');
            answer.push_str(&through_permission(name, allowed));
        } else if allowed.read() && !self.restrictions.is_empty() {
            answer.push(' ');
            answer.push_str(&while_borrowed(name, &self.restrictions));
        }
        answer
    }
}
