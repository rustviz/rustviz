//! At a break the proposed action is either permitted or refused.
//! Different reasons for the answer can have different supports.
use super::*;

impl Act {
    fn possible(&self, arrivals: u64) -> bool {
        self.visits & arrivals != arrivals
    }

    fn place(&self) -> String {
        if self.through {
            format!("what {} points to", self.owner)
        } else {
            self.owner.clone()
        }
    }

    fn describe(&self, on: u64) -> String {
        let may = self.possible(on);
        let past = self.order == Relative::Before;
        let line = self.line;
        if self.change == Change::Reservation {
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
        let who = if self.order == Relative::Apart {
            self.place()
        } else {
            subject(&self.owner, self.through)
        };
        if past {
            let verb = if self.change == Change::Activation(None) {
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
            Change::Checked(call) => {
                format!("{be} checked for a mutable borrow when {call} starts")
            }
            Change::Move => if may { "may move" } else { "moves" }.to_owned(),
            Change::End => if may {
                "may go out of scope"
            } else {
                "goes out of scope"
            }
            .to_owned(),
            Change::Assignment => format!("{be} reassigned"),
            Change::Read => format!("{be} read"),
            Change::Update => format!("{be} updated"),
            Change::SharedBorrow => format!("{be} borrowed immutably"),
            Change::Borrow => format!("{be} borrowed mutably"),
            Change::Formatting => format!("{be} borrowed immutably by the call that ends"),
            Change::Activation(None) => format!("{be} borrowed mutably by the call"),
            Change::Activation(Some(call)) => {
                format!("{be} borrowed mutably once {call}’s arguments are ready,")
            }
            Change::Reservation => unreachable!(),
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
            let kind = if self.issue.change == Change::SharedBorrow {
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
            Change::Move => "move",
            Change::Assignment => "assignment",
            Change::End => "end of the scope",
            Change::Read => "read",
            Change::Update => "update",
            Change::SharedBorrow => "immutable borrow",
            Change::Checked(_) => "check for a mutable borrow",
            Change::Formatting | Change::Activation(_) => "call",
            Change::Reservation => "reservation",
            Change::Borrow => "mutable borrow",
        };
        let object = if second.possible(self.arrivals) {
            text.push_str(&second.describe(self.arrivals));
            text.push_str(". ");
            if first && matches!(second.change, Change::Borrow | Change::SharedBorrow) {
                return format!("{text}Using {name} would make those two borrows conflict");
            }
            if first {
                format!("that {event}")
            } else {
                "that".to_owned()
            }
        } else {
            let which = if second.change == Change::Formatting {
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
            let pos = list.iter().position(|(o, _, certain, declaration)| {
                *declaration == act.declaration
                    && o.through == act.through
                    && *certain == fixed
                    && (!fixed || (o.causes[0].0 == *cause && o.causes[0].1[0] == act.line))
            });
            if let Some(pos) = pos {
                let (g, support, _, _) = &mut list[pos];
                *support |= act.visits;
                if let Some((_, rows)) = g.causes.iter_mut().find(|(c, _)| c == cause) {
                    rows.push(act.line);
                } else {
                    g.causes.push((cause.clone(), vec![act.line]));
                }
            } else {
                list.push((
                    Obstruction {
                        owner: act.owner.clone(),
                        through: act.through,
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
        if self
            .targets
            .iter()
            .all(|r| matches!(r, Referent::Element(..)))
        {
            let mut lists = Vec::new();
            let mut copies = true;
            let mut slices = true;
            for r in &self.targets {
                let Referent::Element(list, how) = r else {
                    unreachable!()
                };
                copies &= *how == ElementRead::Copy;
                slices &= *how == ElementRead::Slice;
                if !lists.contains(list) {
                    lists.push(list.clone());
                }
            }
            let what = if copies {
                "an immutable reference copied out of"
            } else if slices {
                "a string slice from"
            } else {
                "an immutable reference from"
            };
            return format!("{} holds {what} {}", self.name, disjunction(&lists));
        }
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
        } else if !hidden && !missing && self.obstacles.is_empty() && !pointer && !allowed.read() {
            answer.push_str(&format!(", so you can’t use {name} here"));
        }
        if !self.restrictions.is_empty() {
            let promised = self
                .restrictions
                .iter()
                .flat_map(|r| &r.holders)
                .any(|k| k.by == KeptBy::Result);
            let which = if self.several {
                "The last of these borrows"
            } else if self.restrictions.len() > 1 {
                "Any such borrow"
            } else {
                "This borrow"
            };
            if self.until.is_empty() {
                answer.push_str(&format!(". {which} stays active through the return"));
            } else if promised {
                let when = dates(&self.until);
                answer.push_str(&format!(
                    ". {which} can end {when} or stay active through the return"
                ));
            } else {
                answer.push_str(&format!(". {which} ends {}", dates(&self.until)));
            }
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
