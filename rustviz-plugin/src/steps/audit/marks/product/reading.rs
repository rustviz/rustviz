//! Derive the required phrases and numbered links from the judge's
//! compiler reading. No Claim, spelling routine or sentence from the
//! writer is used, even for the four yes/no answers.
use super::*;
use crate::steps::parts::{Answer, Gap, Type};

pub(super) struct Phrase {
    pub fact: Fact,
    text: String,
    sites: Vec<Site>,
}

impl Phrase {
    fn new(fact: Fact, text: String, sites: impl IntoIterator<Item = Site>) -> Self {
        let mut seen = BTreeSet::new();
        Self {
            fact,
            text,
            sites: sites
                .into_iter()
                .filter(|s| seen.insert((s.start, s.end)))
                .collect(),
        }
    }
}

pub(super) fn verify(caption: &Caption, grid: &Grid, expected: &[Phrase]) -> Result<()> {
    ensure!(caption.items.len() == expected.len(), "number of claims");
    let mut ranges = vec![];
    for (received, w) in caption.items.iter().zip(expected) {
        ensure!(
            received.fact == w.fact && received.text == w.text,
            "wrong words for {:?}, expected {}",
            w.fact,
            w.text
        );
        let mut links = vec![];
        for &site in &w.sites {
            let span = grid.ranges(site)?;
            let i = if let Some(i) = ranges.iter().position(|old| *old == span) {
                i + 1
            } else {
                ranges.push(span);
                ranges.len()
            };
            links.push(i);
        }
        ensure!(
            received.pieces == links,
            "wrong participant or source number"
        );
    }
    ensure!(ranges == caption.pieces, "altered UTF-16 link");
    Ok(())
}

fn together(words: &[String]) -> String {
    match words {
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a @ .., b] => format!("{}, and {b}", a.join(", ")),
        [] => String::new(),
    }
}

fn edits(x: &str, a: &Answer, copy: bool) -> String {
    // Decode the two lists independently. A verb in the first
    // clause is a yes, in the second a no. Only the first verb of
    // either clause gets a name in place of the pronoun.
    let mut groups: [Vec<String>; 2] = [vec![], vec![]];
    if a.read == a.mutable {
        groups[a.read as usize].push(format!("borrow {x} immutably or mutably"));
    } else {
        groups[a.read as usize].push(format!("borrow {x} immutably"));
        groups[a.mutable as usize].push(format!("borrow {x} mutably"));
    }
    for (verb, allowed) in [
        (if copy { "copy" } else { "move" }, a.take),
        ("assign to", a.assign),
    ] {
        let dst = &mut groups[allowed as usize];
        let name = if dst.is_empty() { x } else { "it" };
        dst.push(format!("{verb} {name}"));
    }
    let mut result = String::new();
    if !groups[1].is_empty() {
        result = format!("You can {}.", together(&groups[1]));
    }
    let negative = match groups[0].as_slice() {
        [] => return result,
        [a] => a.clone(),
        [a, b] => format!("{a} or {b}"),
        [a, b, c] => format!("{a}, {b}, or {c}"),
        _ => unreachable!(),
    };
    if !result.is_empty() {
        result.push(' ');
    }
    result + &format!("You can’t {negative}.")
}

impl Case {
    pub(super) fn name(&self, s: Slot) -> &str {
        &self.input.bindings[s].name.spelling
    }
    fn token(&self, s: Slot) -> Site {
        self.input.bindings[s].name.token
    }
    pub(super) fn path(&self, k: usize) -> String {
        format!("{}.{}", self.name(0), self.input.product.fields[k].spelling)
    }
    pub(super) fn title(&self, s: Slot) -> Phrase {
        let ty = match self.input.bindings[s].ty {
            Type::Product(_) => self.input.product.title.as_str(),
            Type::String => "String",
            Type::Shared => "&String",
        };
        Phrase::new(
            Fact::Heading(s),
            format!("{} has type {ty}.", self.name(s)),
            [self.token(s)],
        )
    }
    fn remainder(&self, fact: Fact, cut: Slot) -> Option<Phrase> {
        let mut still = vec![];
        let mut gone = vec![];
        let mut sites = vec![self.token(0)];
        for (k, f) in self.input.product.fields.iter().enumerate() {
            let take = self.history.receipts[..cut]
                .iter()
                .find(|r| r.field == k && r.mode == Mode::Move);
            if let Some(r) = take {
                let s = self.input.statements[r.into - 1];
                gone.push(format!("{} moved on L{}", self.path(k), s.row));
                sites.push(s.selector.unwrap());
            } else {
                still.push(self.path(k));
                sites.push(f.token);
            }
        }
        if gone.is_empty() {
            return None;
        }
        let p = self.name(0);
        let mut text = format!(
            "{}, so you can’t move or borrow {p} as a whole.",
            together(&gone)
        );
        if !still.is_empty() {
            let verb = if still.len() == 1 { "is" } else { "are" };
            text.push_str(&format!(" {} {verb} still in {p}.", together(&still)));
        }
        Some(Phrase::new(fact, text, sites))
    }
    pub(super) fn gap(&self, g: &Gap, slot: Slot) -> Result<Vec<Phrase>> {
        let key = Fact::Gap(g.at.first, slot);
        let x = self.name(slot);
        let token = self.token(slot);
        let a = g
            .answers
            .iter()
            .find(|a| a.place == Place::Root(slot))
            .context("missing variable answer")?;
        let mut text = vec![];
        if slot == 0 {
            text.extend(self.remainder(key, g.at.after));
        } else if let Some(issue) = self.history.receipts[slot - 1].issue {
            let name = self.path(self.history.loans[&issue].field);
            let mut links = vec![token, self.input.statements[issue - 1].selector.unwrap()];
            let claim = if let Some(&id) = a.losses.first() {
                let loss = self.input.statements[id - 1];
                links.push(loss.selector.unwrap());
                format!("{name} moved on L{}, so you can’t use {x}.", loss.row)
            } else {
                format!("{x} is an immutable reference to {name}.")
            };
            text.push(Phrase::new(key, claim, links));
        }
        let binding = &self.input.bindings[slot];
        text.push(Phrase::new(
            key,
            edits(x, a, binding.ty == Type::Shared),
            [token],
        ));
        if !binding.mutable {
            text.push(Phrase::new(
                key,
                format!("{x} isn’t declared with mut."),
                [token],
            ));
        }
        if slot == 0 {
            for (k, field) in self.input.product.fields.iter().enumerate() {
                let path = self.path(k);
                let a = g
                    .answers
                    .iter()
                    .find(|a| a.place == Place::Field(k))
                    .context("missing sibling")?;
                text.push(Phrase::new(key, edits(&path, a, false), [field.token]));
                for keeper in &a.keepers {
                    let last = self.history.loans[&keeper.issue].last;
                    let issue = self.input.statements[keeper.issue - 1];
                    let next = self.input.statements[keeper.next - 1];
                    let end = self.input.statements[last - 1].inspection;
                    let holder = self.name(keeper.holder);
                    text.push(Phrase::new(key,format!("The copy of {holder} on L{} needs this borrow of {path}. It ends on L{end}.",next.row),
                        [issue.selector.unwrap(),next.base,self.token(last)]));
                }
                if let Some(next) = a.demand {
                    let s = self.input.statements[next - 1];
                    let verb = if s.mode == Mode::Move {
                        "moves"
                    } else {
                        "borrows"
                    };
                    text.push(Phrase::new(
                        key,
                        format!("L{} {verb} {path}.", s.row),
                        [s.selector.unwrap(), s.base],
                    ));
                }
            }
        }
        Ok(text)
    }

    pub(super) fn dot_words(&self, key: Fact) -> Result<Vec<Phrase>> {
        let mut result = self.phrases(key, false);
        if key == Fact::End(0) {
            for g in &self.history.gaps {
                if let Some(start) = g.at.before_brace {
                    let b = self.input.block;
                    result.push(Phrase::new(
                        Fact::Gap(b.last, 0),
                        "Try one edit just before this closing brace.".to_owned(),
                        [Site {
                            start,
                            first: b.last,
                            ..b
                        }],
                    ));
                    result.extend(self.gap(g, 0)?);
                }
            }
        }
        Ok(result)
    }

    pub(super) fn phrases(&self, key: Fact, on_arrow: bool) -> Vec<Phrase> {
        let mut result = vec![];
        match key {
            Fact::Receipt(0) => {
                let name = &self.input.product.name;
                result.push(Phrase::new(
                    key,
                    format!(
                        "The caller moves a value of type {} into {}.",
                        self.input.product.title,
                        self.name(0)
                    ),
                    [self.token(0), name.token],
                ));
            }
            Fact::Receipt(i) => {
                let s = self.input.statements[i - 1];
                let into = self.name(i);
                let path = match s.from {
                    Place::Field(k) => self.path(k),
                    Place::Root(j) => self.name(j).to_owned(),
                };
                let text = match s.mode {
                    Mode::Borrow => format!("{into} borrows {path} immutably."),
                    Mode::Move => format!("{path} moves into {into}."),
                    Mode::Copy => format!("{path} is copied into {into}."),
                };
                result.push(Phrase::new(
                    key,
                    text,
                    std::iter::once(s.base)
                        .chain(s.selector)
                        .chain([self.token(i)]),
                ));
                if s.mode == Mode::Move && !on_arrow {
                    result.extend(self.remainder(key, i));
                }
            }
            Fact::Release(issue) => {
                let loan = &self.history.loans[&issue];
                let path = self.path(loan.field);
                let mut text = format!(
                    "{} isn’t used again, so this immutable borrow of {path} ends here.",
                    self.name(loan.last)
                );
                for (&k, l) in &self.history.loans {
                    if l.field == loan.field && k <= loan.last && loan.last < l.last {
                        text.push_str(&format!(" Another borrow of {path} is still in use."));
                        break;
                    }
                }
                result.push(Phrase::new(
                    key,
                    text,
                    [
                        self.input.statements[issue - 1].selector.unwrap(),
                        self.token(issue),
                        self.token(loan.last),
                    ],
                ));
            }
            Fact::End(slot) => {
                let close = self.history.closes.iter().find(|c| c.slot == slot).unwrap();
                let b = self.input.block;
                let mut links = vec![
                    Site {
                        start: b.end - 1,
                        first: b.last,
                        ..b
                    },
                    self.token(slot),
                ];
                let mut text = format!("{} goes out of scope.", self.name(slot));
                for d in &close.drops {
                    links.push(self.input.product.fields[d.field].token);
                    if slot == 0 {
                        text += &format!(" {} is dropped here.", self.path(d.field));
                    } else {
                        text += " Its String is dropped here.";
                    }
                }
                if slot == 0 {
                    for (k, &owner) in self.history.owners.iter().enumerate() {
                        if let Place::Root(id) = owner {
                            let s = self.input.statements[id - 1];
                            links.push(s.selector.unwrap());
                            text += &format!(" {} moved on L{}.", self.path(k), s.row);
                        }
                    }
                }
                result.push(Phrase::new(key, text, links));
            }
            _ => unreachable!(),
        }
        result
    }
}
