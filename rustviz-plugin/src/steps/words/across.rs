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
    pub(super) fn explain(&self) -> String {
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
        for group in list.split_mut(|(o, ..)| !o.single()) {
            group.sort_by_key(|(o, _, _, decl)| (o.causes[0].1[0], *decl));
        }
        let reasons: Vec<_> = list.into_iter().map(|(o, ..)| o).collect();
        let mut facts = vec![];
        for group in reasons.chunk_by(|a, b| a.single() && b.single()) {
            let mut prior = None;
            let mut clauses = Vec::new();
            for reasons in group.chunk_by(Obstruction::together) {
                clauses.push(Obstruction::explain(reasons, prior));
                prior = reasons.last();
            }
            facts.push(conjunction(&clauses));
        }
        facts.join(". ")
    }
}

impl Obstruction {
    fn single(&self) -> bool {
        !self.possible && matches!(self.causes.as_slice(), [(_, lines)] if lines.len()==1)
    }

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
        if let Some(p) = prior {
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
        if !self.obstacles.is_empty() {
            facts.push(self.obstacles.explain());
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
        } else if !self.obstacles.is_empty() {
            answer.push_str(&format!(", {}", unavailable(name, allowed)));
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
