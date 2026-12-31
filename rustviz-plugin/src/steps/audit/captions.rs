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
// Pick off the expected labels, one at a time, with the separator
// determined by their number. This also rejects a duplicated owner.
fn owners_on_page(mut text: &str, expected: &[String]) -> Result<()> {
    ensure!(!expected.is_empty(), "no required owner");
    for (j, name) in expected.iter().enumerate() {
        let separator = if j == 0 {
            ""
        } else if expected.len() == 2 {
            " and "
        } else if j + 1 == expected.len() {
            ", and "
        } else {
            ", "
        };
        text = text
            .strip_prefix(separator)
            .and_then(|s| s.strip_prefix(name))
            .context("wrong required owner")?;
    }
    ensure!(text.is_empty(), "extra owner");
    Ok(())
}

// Read the type from a position that denotes a shared referent.
// In particular, &str does not say that its contents are a literal.
fn referent(ty: &crate::steps::words::Ground, text: &str) -> Result<()> {
    use crate::steps::words::Ground;
    let noun = match ty {
        Ground::Unit => "unit value",
        Ground::Str => "string slice",
        _ => ty.spelling(),
    };
    let object = text.strip_prefix("a ").or_else(|| text.strip_prefix("an "));
    ensure!(object == Some(noun), "wrong shared referent");
    Ok(())
}

fn names(claim: &Claim, text: &str) -> Result<()> {
    use crate::steps::words::{
        Assembly, Change, Delivery, Product, Receipt, Referent, ResultForm, Supply, To,
    };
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
        Claim::SliceRead(s, to) => {
            let destination = match to {
                To::Caller => "to the caller".to_owned(),
                To::Named(x) => format!("into {x}"),
            };
            ensure!(
                text == format!("A slice of the String that {s} refers to goes {destination}."),
                "wrong slice transfer"
            )
        }
        Claim::Borrow {
            name,
            owner,
            slice: true,
        } => ensure!(
            text == format!("{name} borrows {owner} immutably as a string slice."),
            "wrong slice borrow"
        ),
        Claim::Borrow {
            name,
            owner,
            slice: false,
        } => ensure!(
            text == format!("{name} borrows {owner} immutably."),
            "borrow endpoints"
        ),
        Claim::CallBorrow {
            as_slice,
            call,
            owner,
            still,
            result,
        } => {
            let how = if *as_slice { " as a string slice" } else { "" };
            if let Some(c) = result {
                match &c.to {
                    Receipt::Binding(name) | Receipt::Argument(name) => {
                        let sent = if matches!(c.to, Receipt::Binding(_)) {
                            "goes to"
                        } else {
                            "is passed to"
                        };
                        let date = c.until;
                        let subject = if c.slice_result {
                            "Rust takes a slice through the returned reference. That slice"
                        } else {
                            "Its result"
                        };
                        ensure!(!c.joined && !*still && text == format!("{owner} is borrowed immutably{how} by {call}. {subject} {sent} {name}, so this borrow ends on L{date}. While it’s borrowed, you can only read {owner} or borrow it immutably."), "result borrow date");
                        return Ok(());
                    }
                    Receipt::Unused if c.joined => {
                        ensure!(
                            text == format!(
                                "{call} borrows {owner} immutably{how}. Its result isn’t used, so {}",
                                ending(owner, *still)
                            ),
                            "discarded result borrow end"
                        );
                        return Ok(());
                    }
                    Receipt::Caller => bail!("loan passed to caller"),
                    Receipt::Unused => {}
                }
            }
            let first = format!("{call} borrows {owner} immutably{how} until it returns.");
            let expected = if *still {
                format!("{first} After that, {owner} is still borrowed.")
            } else {
                first
            };
            ensure!(text == expected, "call borrow endpoints")
        }
        Claim::Returned {
            call,
            owner,
            still,
            unused,
        } => {
            let head = if *unused {
                format!("The result of {call} isn’t used")
            } else {
                format!("{call} has returned")
            };
            ensure!(
                text == format!("{head}, so {}", ending(owner, *still)),
                "wrong return"
            )
        }
        Claim::ReferenceResult {
            call,
            to,
            owners,
            form: ResultForm::Into(owner),
        } => {
            let Receipt::Binding(name) = to else {
                bail!("no receiver of the slice")
            };
            ensure!(
                matches!(call.as_str(), "as_str" | "r#as_str")
                    && owners.as_slice() == std::slice::from_ref(owner)
                    && text == format!("{name} is assigned an immutable reference into {owner}."),
                "wrong String slice"
            );
        }
        Claim::ReferenceResult {
            call,
            to,
            owners,
            form,
        } => {
            let head = if matches!(form, ResultForm::Converted) {
                let before = format!("{call} returns an immutable reference to a String.");
                match to {
                    Receipt::Binding(x) => {
                        format!("{before} {x} is assigned a slice of that String.")
                    }
                    Receipt::Argument(f) => {
                        format!("{before} A slice of that String is passed to {f}.")
                    }
                    Receipt::Caller => {
                        format!("{before} The caller receives a slice of that String.")
                    }
                    Receipt::Unused => bail!("unused conversion"),
                }
            } else {
                match to {
                    Receipt::Binding(x) => {
                        format!("{x} is assigned the immutable reference that {call} returns.")
                    }
                    Receipt::Argument(f) => {
                        format!("The immutable reference that {call} returns is passed to {f}.")
                    }
                    Receipt::Caller => {
                        format!("The immutable reference that {call} returns goes to the caller.")
                    }
                    Receipt::Unused => {
                        format!("The immutable reference that {call} returns isn’t used.")
                    }
                }
            };
            let tail = text
                .strip_prefix(&head)
                .context("wrong supplier or receiver")?;
            if owners.is_empty() || matches!(to, Receipt::Unused) {
                ensure!(tail.is_empty(), "extra requirements");
            } else {
                let prefix = match to {
                    Receipt::Binding(x) => format!(" By {call}’s signature, using {x} keeps "),
                    Receipt::Argument(_) => " Using it keeps ".to_owned(),
                    _ => bail!("local owners on an escaping result"),
                };
                let kept = tail
                    .strip_prefix(&prefix)
                    .and_then(|s| s.strip_suffix(" borrowed."))
                    .context("missing owners")?;
                owners_on_page(kept, owners)?;
            }
        }
        Claim::Parameter(name, Kind::Shared(ty)) => {
            let object = text
                .strip_prefix("The caller copies an immutable reference to ")
                .and_then(|s| s.strip_suffix(&format!(" into {name}.")))
                .context("wrong parameter transfer")?;
            referent(ty, object)?;
        }
        Claim::Reference(name, Referent::External(ty)) => {
            let object = text
                .strip_prefix(&format!("{name} is an immutable reference to "))
                .and_then(|s| s.strip_suffix('.'))
                .context("wrong shared parameter")?;
            referent(ty, object)?;
        }
        Claim::Reference(name, Referent::Literal) => ensure!(
            text == format!("{name} is an immutable reference to a string literal."),
            "wrong literal"
        ),
        Claim::Reference(name, Referent::Result(call)) => ensure!(
            text == format!("{name} holds the immutable reference returned by {call}."),
            "wrong result"
        ),
        Claim::Reference(name, Referent::ResultSlice(call)) => ensure!(
            text == format!("{name} holds a slice of the String that {call}’s result refers to."),
            "wrong slice supplier"
        ),
        Claim::Reference(name, Referent::LocalSlice(owner)) => ensure!(
            text == format!("{name} is an immutable reference into {owner}."),
            "wrong String owner"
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
            via,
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
            let rest = text
                .strip_prefix(&format!(
                    "{owner} {prefix} on L{line}, so you can’t use {name}"
                ))
                .context("wrong invalidation")?;
            let rest = if let Some((spelling, by)) = hidden {
                rest.strip_prefix(&format!(", and here {spelling} means {by}"))
                    .context("missing shadow")?
            } else {
                rest
            };
            if let Some((call, owners)) = via {
                let names = rest
                    .strip_prefix(&format!(
                        ". By {call}’s signature, using {name} would keep "
                    ))
                    .and_then(|s| s.strip_suffix(" borrowed."))
                    .context("no reason for the loss")?;
                owners_on_page(names, owners)?;
            } else {
                ensure!(rest == ".", "unexpected result supplier");
            }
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

#[test]
fn read_parameter_and_referent_without_using_the_writer() {
    use crate::steps::words::{Ground, Referent};
    let x = "x".to_string();
    let claims = [
        Claim::Parameter(x.clone(), Kind::Shared(Ground::String)),
        Claim::Reference(x.clone(), Referent::External(Ground::String)),
        Claim::Reference(x.clone(), Referent::External(Ground::Str)),
        Claim::Reference(x, Referent::Literal),
    ];
    for (i, line) in [
        "The caller copies an immutable reference to a String into x.",
        "x is an immutable reference to a String.",
        "x is an immutable reference to a string slice.",
        "x is an immutable reference to a string literal.",
        "The caller moves an immutable reference to a String into x.",
        "The caller copies an immutable reference to a String into y.",
        "The caller copies an immutable reference to a string literal into x.",
    ]
    .iter()
    .enumerate()
    {
        for (j, claim) in claims.iter().enumerate() {
            assert_eq!(names(claim, line).is_ok(), i == j, "{claim:?} / {line}");
        }
    }
}
