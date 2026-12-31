//! Read the hover's two projections. Even equal sentences may
//! require different events and different numbered text ranges.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) enum Fact {
    Heading(Slot),
    Fixed(Slot),
    Event(Id),
    Element(Id, usize),
    ResultType(Id),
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
    let product = |p: &Product| match p {
        Product::Plain(t) => t.spelling(),
        Product::Variant(t, name) => format!("{} ({name})", t.spelling()),
        Product::EmptyVector(t) => format!("empty {}", t.spelling()),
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
            let origin = match from {
                Supply::Move(x) => format!("{x} moves"),
                Supply::Copy(x) => format!("{x} is copied"),
                Supply::Call(f, ty) => format!(
                    "The result of {f} {}",
                    if ty.moves() { "moves" } else { "goes" }
                ),
                Supply::Calculation => "The result of this calculation goes".into(),
                Supply::Block => "The result of this block goes".into(),
                Supply::Unit => "The unit value () goes".into(),
                Supply::Built(n, ty) => format!(
                    "◇{n} is complete. It {}",
                    if ty.moves() { "moves" } else { "goes" }
                ),
            };
            let destination = text.strip_prefix(&origin).context("field supplier")?;
            let (target, annotation) = match assembly {
                Assembly::Binding(x) => (
                    x.clone(),
                    match p {
                        Product::Variant(_, v) => format!(" of {v}"),
                        _ => String::new(),
                    },
                ),
                Assembly::Number(n) => {
                    (format!("◇{n}, a new {}", p.ty().spelling()), String::new())
                }
            };
            ensure!(
                destination == format!(" into {target} ({position}{annotation})."),
                "field recipient"
            )
        }
        Claim::Fresh(name, p) => {
            let verb = if p.ty().needs_drop() { "owns" } else { "holds" };
            ensure!(
                text.starts_with(&format!("{name} now {verb} "))
                    && text.ends_with(&format!(" {}.", product(p))),
                "wrong construction receipt"
            )
        }
        Claim::ResultType(n, p) => ensure!(
            text.starts_with(&format!("◇{n} is ")) && text.ends_with(&format!(" {}.", product(p))),
            "wrong construction type or variant"
        ),
        Claim::Finish { number: n, ty, to } => {
            let first = format!("◇{n}");
            let rest = text
                .strip_prefix(&first)
                .context("wrong completed product")?;
            match to {
                Delivery::Replace(x) => ensure!(
                    ty.needs_drop()
                        && rest
                            == format!(" moves into {x}. The old value of {x} is dropped first."),
                    "wrong arrival or old drop"
                ),
                Delivery::Unused => ensure!(
                    !ty.needs_drop() && rest == " is complete and isn’t kept.",
                    "wrong discard"
                ),
                to => {
                    let target = match to {
                        Delivery::Named(x) => format!("into {x}"),
                        Delivery::Caller => "to the caller".into(),
                        Delivery::Call(f) => format!("to {f}"),
                        _ => bail!("unknown delivery"),
                    };
                    let verb = if ty.moves() { "moves" } else { "goes" };
                    ensure!(
                        rest == format!(" is complete. It {verb} {target}."),
                        "wrong delivery"
                    )
                }
            }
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
