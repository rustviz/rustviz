//! Read the hover's two projections. Even equal sentences may
//! require different events and different numbered text ranges.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) enum Fact {
    Heading(Slot),
    Fixed(Slot),
    Event(Id),
    Element(Id, usize),
    /// Issue and loan end, both checked against the observed call.
    Direct(Id, Id),
    /// Index in the observed sequence of loan ends.
    Release(Id),
    Function(Id),
    End(Slot),
    Gap(usize, Slot),
}

#[derive(Clone)]
pub(super) struct Sentence {
    pub fact: Fact,
    pub claim: Claim,
    sites: Vec<Site>,
}

impl Sentence {
    pub fn at(fact: Fact, claim: Claim, site: Site) -> Self {
        Self {
            fact,
            claim,
            sites: vec![site],
        }
    }

    pub fn event(id: Id, claim: Claim, site: Site) -> Self {
        Self::at(Fact::Event(id), claim, site)
    }

    pub fn to(mut self, site: Option<Site>) -> Self {
        if let Some(s) = site {
            if !self.sites.contains(&s) {
                self.sites.push(s);
            }
        }
        self
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    text: String,
    pub fact: Fact,
    pieces: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Caption {
    pub items: Vec<Item>,
    pieces: Vec<Vec<[usize; 3]>>,
}

// Check the participants and date independently of say(). Preserve
// repetitions and declaration order, including numbered shadowed names.
fn names(claim: &Claim, text: &str) -> Result<()> {
    use crate::steps::words::{Assembly, Change, Delivery, Product, Referent, Supply};
    let product = |p: &Product| {
        let suffix = p
            .variant
            .as_ref()
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        format!("{}{suffix}", p.ty.spelling())
    };
    let ending = |owner: &str, still: bool| {
        if still {
            format!("this immutable borrow of {owner} ends here, but {owner} is still borrowed.")
        } else {
            format!("this immutable borrow of {owner} ends here.")
        }
    };
    match claim {
        Claim::Contribute {
            from,
            position,
            product: p,
            assembly,
        } => {
            let mut field = format!("{position} of {}", p.ty.spelling());
            if let Some(name) = &p.variant {
                field.push_str(&format!("::{name}"));
            }
            let origin = match from {
                Supply::Move(x) => format!("{x} moves "),
                Supply::Copy(x) => format!("{x} is copied "),
                Supply::Call(f) => format!("{f} supplies "),
                Supply::Calculation => "This calculation supplies ".into(),
                Supply::Literal => "This literal supplies ".into(),
                Supply::Unit => "This expression supplies () as ".into(),
                Supply::Built(n, other) => {
                    ensure!(
                        text.contains(&format!(" {}. It supplies ", product(other))),
                        "missing inner variant"
                    );
                    format!("◇{n} makes ")
                }
            };
            ensure!(text.starts_with(&origin), "field supplier");
            let end = match assembly {
                Assembly::Binding(x) => format!("{field} for {x}."),
                Assembly::Number(n) if matches!(from, Supply::Move(_) | Supply::Copy(_)) => {
                    format!("to ◇{n} for {field}.")
                }
                Assembly::Number(n) => format!("{field} at ◇{n}."),
            };
            ensure!(text.ends_with(&end), "field recipient")
        }
        Claim::Fresh(name, p) => {
            let verb = if p.ty.needs_drop() { "owns" } else { "holds" };
            ensure!(
                text.starts_with(&format!("{name} now {verb} "))
                    && text.ends_with(&format!(" {}.", product(p))),
                "wrong construction receipt"
            )
        }
        Claim::Made(n, p) => ensure!(
            text.starts_with(&format!("◇{n} makes "))
                && text.ends_with(&format!(" {}.", product(p))),
            "wrong construction"
        ),
        Claim::Receives(x, n) => ensure!(
            text == format!("{x} receives the result of ◇{n}."),
            "wrong installation"
        ),
        Claim::Finish {
            number: n,
            product: p,
            to,
        } => {
            let start = match to {
                Delivery::AfterDrop(x) => format!("After the old value of {x} drops, ◇{n} makes "),
                _ => format!("◇{n} makes "),
            };
            let end = match to {
                Delivery::Named(x) | Delivery::AfterDrop(x) => format!(" for {x}."),
                Delivery::BeforeDrop(x) => {
                    format!(" before the old value of {x} drops. Then {x} receives it.")
                }
                Delivery::Caller => " for the caller.".into(),
                Delivery::Call(f) => format!(" and passes it to {f}."),
                Delivery::Unused => ". Its value isn’t kept.".into(),
            };
            ensure!(
                text.starts_with(&start) && text.ends_with(&format!(" {}{end}", product(p))),
                "result, target or order"
            )
        }
        Claim::Full(name, ty) => {
            let verb = if ty.needs_drop() { "owns" } else { "holds" };
            ensure!(
                text.starts_with(&format!("{name} {verb} ")),
                "wrong possession"
            );
        }
        Claim::Borrow { name, owner } => ensure!(
            text == format!("{name} borrows {owner} immutably."),
            "borrow endpoints"
        ),
        Claim::CallBorrow { call, owner, still } => {
            let first = format!("{call} borrows {owner} immutably until it returns.");
            let expected = if *still {
                format!("{first} After that, {owner} is still borrowed.")
            } else {
                first
            };
            ensure!(text == expected, "call borrow endpoints")
        }
        Claim::Returned { call, owner, still } => ensure!(
            text == format!("{call} has returned, so {}", ending(owner, *still)),
            "wrong return"
        ),
        Claim::Reference(name, Referent::Local(owner)) => ensure!(
            text == format!("{name} is an immutable reference to {owner}."),
            "wrong referent"
        ),
        Claim::Release {
            last,
            owner,
            line,
            still,
        } => ensure!(
            text == format!(
                "{last} isn’t used after L{line}, so {}",
                ending(owner, *still)
            ),
            "release endpoints"
        ),
        Claim::Invalid {
            name,
            owner,
            cause,
            line,
            hidden,
        } => {
            let prefix = match cause {
                Change::Move => "moved",
                Change::Assignment => "was reassigned",
                Change::End => "went out of scope",
            };
            ensure!(
                text.starts_with(&format!("{owner} {prefix} on L{line}, ")),
                "wrong invalidation"
            );
            let tail = if let Some((spelling, by)) = hidden {
                format!("{name}, and here {spelling} means {by}.")
            } else {
                format!("{name}.")
            };
            ensure!(text.ends_with(&format!(" use {tail}")), "invalid reference");
        }
        Claim::Borrowed {
            owner,
            holders,
            several,
            until,
            hidden,
        } => {
            let (head, tail) = if let Some((spelling, by)) = hidden {
                (
                    format!("{owner} still has its value, but here {spelling} means {by}. "),
                    String::new(),
                )
            } else {
                (
                    String::new(),
                    format!(" {} ends on L{until}. While it’s borrowed, you can only read {owner} or borrow it immutably.",if *several{"The last of these borrows"}else{"This borrow"}),
                )
            };
            let list = text
                .strip_prefix(&format!("{head}{owner} is borrowed immutably by "))
                .and_then(|t| t.strip_suffix(&format!(".{tail}")))
                .context("owner or date")?;
            let ordered = list.replace(", and ", ", ").replace(" and ", ", ");
            ensure!(
                ordered.split(", ").eq(holders.iter().map(String::as_str)),
                "wrong set or order of holders"
            );
        }
        _ => {}
    }
    Ok(())
}

impl Caption {
    pub fn read(tag: &mut Tag<'_>) -> Result<Self> {
        let cap: Caption = serde_json::from_str(tag.read("data-rv-details")?)?;
        ensure!(!cap.items.is_empty(), "empty hover");
        let title = cap
            .items
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        tag.expect("data-tooltip-text", title)?;
        Ok(cap)
    }

    // First occurrence gives a range its number. Every later
    // occurrence must refer to that very entry, in either order.
    pub fn verify<'a>(
        &self,
        grid: &Grid,
        expected: impl IntoIterator<Item = &'a Sentence>,
    ) -> Result<()> {
        let mut numbers = BTreeMap::new();
        let mut actual = self.items.iter();
        for sentence in expected {
            let item = actual.next().context("missing sentence")?;
            names(&sentence.claim, &item.text)
                .with_context(|| format!("wrong participants for {:?}", sentence.fact))?;
            // Check the three name positions against the declarations
            // even if the shared vocabulary itself swapped two names.
            if let Claim::Shadow {
                name, spelling, by, ..
            } = &sentence.claim
            {
                ensure!(
                    item.text.starts_with(&format!("{name} "))
                        && item
                            .text
                            .ends_with(&format!(" here {spelling} means {by}.")),
                    "wrong hidden declaration or selected name"
                );
            }
            ensure!(
                item.fact == sentence.fact && item.text == sentence.claim.say(),
                "wrong sentence or fact for {:?}",
                sentence.fact
            );
            ensure!(item.pieces.len() == sentence.sites.len(), "link count");
            for (&n, &site) in item.pieces.iter().zip(&sentence.sites) {
                let next = numbers.len() + 1;
                let known = numbers.entry((site.start, site.end)).or_insert(next);
                ensure!(*known == n, "wrong range number");
                if n == next {
                    ensure!(
                        self.pieces.get(n - 1) == Some(&grid.ranges(site)?),
                        "wrong source range"
                    );
                }
            }
        }
        ensure!(
            actual.next().is_none() && numbers.len() == self.pieces.len(),
            "extra text or range"
        );
        Ok(())
    }
}
