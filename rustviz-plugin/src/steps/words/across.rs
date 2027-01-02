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
        let missing = self.empty || !self.moves.is_empty();
        if missing {
            let mut reason = format!("{name} may have ");
            if self.empty {
                reason.push_str("no value yet");
            }
            if !self.moves.is_empty() {
                if self.empty {
                    reason.push_str(" or may have ");
                }
                reason.push_str(&format!("moved {}", dates(&self.moves)));
            }
            reasons.push(reason);
        }
        let mut prior = None;
        for group in self.obstacles.chunk_by(|a, b| a.possible == b.possible) {
            let mut clauses = Vec::new();
            for subjects in group.chunk_by(Obstruction::together) {
                let initial = !missing && prior.is_none();
                clauses.push(Obstruction::explain(subjects, prior, initial));
                prior = subjects.last();
            }
            reasons.push(if group[0].possible {
                clauses.join(", or ")
            } else {
                conjunction(&clauses)
            });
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
        if self.extension.is_some() {
            answer.push_str(&format!(", so you can’t use {name} here"));
            if allowed.offers_assignment() {
                answer.push_str(&format!(". You can reassign {name}"));
            }
        } else if !hidden && !missing && self.obstacles.is_empty() && !pointer && !allowed.read() {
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
