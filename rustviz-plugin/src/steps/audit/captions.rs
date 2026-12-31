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
    /// Consecutive ends at the storage death on this same dot.
    Storage(Id, usize),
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
    use crate::steps::words::{
        Assembly, BorrowKind, Change, Delivery, Ground, Pointee, Product, ReadFor, Referent,
        Supply, To, WriteFrom,
    };
    let ground = |description: &str, ty: &Ground| {
        let ty = match ty {
            Ground::Unit => "unit value",
            Ground::Str => "string slice",
            _ => ty.spelling(),
        };
        description
            .strip_prefix("a ")
            .or_else(|| description.strip_prefix("an "))
            == Some(ty)
    };
    let product = |p: &Product| match p {
        Product::Plain(t) => t.spelling(),
        Product::Variant(t, name) => format!("{} ({name})", t.spelling()),
        Product::EmptyVector(t) => format!("empty {}", t.spelling()),
    };
    fn borrow<'a>(rest: &'a str, owner: &str, access: history::Access) -> Result<&'a str> {
        let how = if access.kind == BorrowKind::Shared {
            "immutably"
        } else {
            "mutably"
        };
        if access.through {
            rest.strip_prefix(&format!(" {how} reborrows what "))
                .and_then(|s| s.strip_prefix(owner))
                .and_then(|s| s.strip_prefix(" points to"))
                .context("wrong reborrow")
        } else {
            rest.strip_prefix(" borrows ")
                .and_then(|s| s.strip_prefix(owner))
                .and_then(|s| s.strip_prefix(&format!(" {how}")))
                .context("wrong borrow")
        }
    }
    fn subjects<'a>(mut rest: &'a str, names: &[String]) -> Result<&'a str> {
        ensure!(!names.is_empty(), "empty loan");
        for (i, name) in names.iter().enumerate() {
            let punctuation = match (i, names.len()) {
                (0, _) => "",
                (1, 2) => " and ",
                (pos, n) if pos + 1 == n => ", and ",
                _ => ", ",
            };
            rest = rest
                .strip_prefix(punctuation)
                .and_then(|s| s.strip_prefix(name))
                .context("wrong set or order of holders")?;
        }
        Ok(rest)
    }
    let ending = |owner: &str, still: bool| {
        if still {
            format!("this immutable borrow of {owner} ends here, but {owner} is still borrowed.")
        } else {
            format!("this immutable borrow of {owner} ends here.")
        }
    };
    fn copied(p: &Pointee, to: &str) -> String {
        let r = &p.pointer;
        if let Some(name) = &p.owner {
            format!("{name} is copied{to} through {r}")
        } else {
            format!("What {r} points to is copied{to}")
        }
    }
    fn store<'a>(p: &Pointee, ty: &Kind, text: &'a str) -> Result<&'a str> {
        let r = &p.pointer;
        let suffix = match (&p.owner, ty.needs_drop()) {
            (Some(x), true) => {
                format!(" into {x} through {r}. The old value of {x} is dropped first.")
            }
            (Some(x), false) => format!(" into {x} through {r}."),
            (None, true) => format!(" into what {r} points to. The old value is dropped first."),
            (None, false) => format!(" into what {r} points to."),
        };
        text.strip_suffix(&suffix)
            .context("wrong replacement or target")
    }
    match claim {
        Claim::IndirectCopy(p, purpose) => {
            let (destination, tail) = match purpose {
                ReadFor::Transfer(To::Named(x)) => (format!(" into {x}"), "."),
                ReadFor::Transfer(To::Caller) => (" to the caller".into(), "."),
                ReadFor::Calculation => (String::new(), " for this calculation."),
                ReadFor::Assignment => (String::new(), " before the assignment."),
                ReadFor::Unused => (String::new(), " and the copy isn’t kept."),
            };
            ensure!(
                text.strip_suffix(tail) == Some(copied(p, &destination).as_str()),
                "wrong indirect copy"
            )
        }
        Claim::SavedCopy {
            pointer: r,
            owner: x,
        } => ensure!(
            text == format!("The copy read through {r} goes into {x}."),
            "wrong write back"
        ),
        Claim::IndirectWrite(p, ty, source) => {
            let verb = store(p, ty, text)?;
            match source {
                WriteFrom::Binding(name) => {
                    let op = if ty.moves() { "moves" } else { "is copied" };
                    ensure!(verb == format!("{name} {op}"), "wrong incoming binding")
                }
                WriteFrom::Call(name) if ty.moves() => {
                    let noun = verb
                        .strip_prefix(&format!("{name} moves "))
                        .context("wrong incoming result")?;
                    ensure!(
                        matches!(ty,Kind::Value(t) if ground(noun,t)),
                        "wrong result type"
                    )
                }
                WriteFrom::Call(name) => ensure!(
                    verb == format!("The result of {name} goes"),
                    "wrong scalar result"
                ),
                WriteFrom::Literal => ensure!(verb == "This value goes", "wrong constant"),
                WriteFrom::Calculation => ensure!(
                    verb == "The result of this calculation goes",
                    "wrong calculation"
                ),
                WriteFrom::Saved(q) => ensure!(
                    verb == format!("The copy read through {q} goes"),
                    "wrong saved copy"
                ),
            }
        }
        Claim::Contribute {
            from,
            position,
            product: p,
            assembly,
        } => {
            let origin = match from {
                Supply::Through(p) => copied(p, ""),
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
                Delivery::Through(p) => {
                    let verb = store(p, ty, rest)?;
                    ensure!(
                        verb == if ty.moves() { " moves" } else { " goes" },
                        "wrong indirect delivery"
                    )
                }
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
        Claim::Borrow {
            name,
            owner,
            access,
            weakened,
        } => {
            ensure!(
                access.kind != BorrowKind::Reserved,
                "reservation to a local"
            );
            if *weakened {
                let target = if access.through {
                    format!("The value behind {owner}")
                } else {
                    owner.clone()
                };
                ensure!(access.kind==BorrowKind::Mutable && text==format!("{target} is borrowed mutably, and {name} is an immutable reference to it."),"wrong weakening");
            } else {
                let rest = text.strip_prefix(name).context("wrong new reference")?;
                ensure!(borrow(rest, owner, *access)? == ".", "extra loan");
            }
        }
        Claim::CallBorrow {
            closes,
            weakened,
            call,
            owner,
            access,
            joined,
            still,
        } => {
            let rest = text.strip_prefix(call).context("wrong borrowing call")?;
            let target = if access.through {
                format!("what {owner} points to")
            } else {
                owner.clone()
            };
            if *closes {
                ensure!(access.through && access.kind!=BorrowKind::Reserved && !joined && !still,
                    "wrong end before call");
                if *weakened {
                    ensure!(access.kind==BorrowKind::Mutable && rest==format!(" receives an immutable reference. The value behind {owner} is borrowed mutably."),"wrong permission from block");
                } else {
                    ensure!(borrow(rest,owner,*access)?==".","extra duration after close");
                }
            } else if *weakened {
                let base = if access.through {
                    format!("The value behind {owner}")
                } else {
                    owner.clone()
                };
                ensure!(access.kind==BorrowKind::Mutable && !still && rest==format!(" receives an immutable reference. {base} is borrowed mutably until {call} returns."),"wrong permissions on a forwarded loan");
            } else if access.kind == BorrowKind::Reserved && !joined {
                ensure!(!still && rest==format!(" reserves a mutable borrow of {target}. The reservation still allows reads."),"wrong reservation");
            } else {
                let rest = borrow(rest, owner, *access)?
                    .strip_prefix(" until it returns.")
                    .context("wrong duration")?;
                if *still {
                    ensure!(
                        rest == format!(" After that, {target} is still borrowed."),
                        "outstanding loan"
                    );
                } else {
                    ensure!(rest.is_empty(), "extra loan");
                }
            }
        }
        Claim::Returned {
            call,
            owner,
            access,
            still,
        } => {
            let target = if access.through {
                format!("what {owner} points to")
            } else {
                owner.clone()
            };
            match access.kind {
                BorrowKind::Shared => ensure!(
                    text == format!("{call} has returned, so {}", ending(&target, *still)),
                    "wrong return"
                ),
                BorrowKind::Mutable => ensure!(!still && text==format!("{call} has returned, so this mutable borrow of {target} ends here."),"wrong mutable end"),
                BorrowKind::Reserved => ensure!(!still && text==format!("The borrow of {target} becomes exclusive for the call and ends when {call} returns."),"wrong activation"),
            }
        }
        Claim::MutableReference(name, referent) => {
            let obj = text
                .strip_prefix(&format!("{name} is a mutable reference to "))
                .and_then(|t| t.strip_suffix(&format!(". You can read or write through {name}.")))
                .context("wrong mutable pointer")?;
            match referent {
                Referent::Local(owner) => ensure!(obj == owner, "wrong referent"),
                Referent::External(ty) => ensure!(ground(obj, ty), "wrong pointee type"),
                Referent::Literal => bail!("mutable reference to a literal"),
            }
        }
        Claim::Heading(x, kind @ (Kind::Mutable(ty) | Kind::Shared(ty))) => {
            let (mode, transfer) = if matches!(kind, Kind::Mutable(_)) {
                ("mut ", "moved")
            } else {
                ("", "copied")
            };
            let rest = text
                .strip_prefix(&format!(
                    "{x}: &{mode}{}, which can be {transfer}.",
                    ty.spelling()
                ))
                .context("wrong pointer heading")?;
            if matches!(ty, Ground::Str) {
                ensure!(rest.is_empty(), "unsized contents");
            } else {
                use crate::steps::words::Transfer;
                let by_value = match ty {
                    Ground::String => false,
                    Ground::Whole(w) => w.transfer == Transfer::Copy,
                    _ => true,
                };
                let noun = if by_value {
                    rest.strip_prefix(" You can copy ")
                        .and_then(|s| s.strip_suffix(&format!(" through {x}.")))
                } else {
                    rest.strip_prefix(" You can’t move ")
                        .and_then(|s| s.strip_suffix(&format!(" out through {x}.")))
                };
                ensure!(
                    noun.is_some_and(|part| ground(part, ty)),
                    "wrong transfer through pointer"
                )
            }
        }
        Claim::Parameter(x, Kind::Mutable(ty)) => {
            let noun = text
                .strip_prefix("The caller passes a mutable reference to ")
                .and_then(|s| s.strip_suffix(&format!(" as {x}.")))
                .context("wrong parameter")?;
            ensure!(ground(noun, ty), "wrong parameter type");
        }
        Claim::OutOfBlock {source, name, loan} => {
            let valid = if let Some(a) = loan {
                ensure!(a.kind==BorrowKind::Mutable,"nonexclusive block loan");
                if a.through {
                    text==format!("Rust borrows through {source} for {name}.")
                } else {
                    text==format!("Rust borrows {source} mutably for {name}.")
                }
            } else {
                text==format!("{source} moves out of the block.")
            };
            ensure!(valid,"wrong pointer leaving block")
        }
        Claim::FromBlock {name,line} => ensure!(
            text == format!("{name} gets the mutable reference from L{line}."),
            "wrong pointer arriving"
        ),
        Claim::SameValue(q, r) => ensure!(
            text == format!("{q} and {r} point to the same value."),
            "wrong shared target"
        ),
        Claim::FixedReference(x) => ensure!(
            text == format!(
                "{x} isn’t mut, so you can’t reassign it. The mut in &mut is for writing through {x}."
            ),
            "wrong fixed pointer"
        ),
        Claim::Reference(name, Referent::Local(owner)) => ensure!(
            text == format!("{name} is an immutable reference to {owner}."),
            "wrong referent"
        ),
        Claim::Release {
            access,
            last,
            owner,
            line,
            still,
        } => {
            let target = if access.through {
                format!("what {owner} points to")
            } else {
                owner.clone()
            };
            let end = text
                .strip_prefix(&format!("{last} isn’t used after L{line}, so "))
                .context("last named use")?;
            match access.kind {
                BorrowKind::Shared => ensure!(end == ending(&target, *still), "release endpoints"),
                BorrowKind::Mutable => ensure!(
                    !still && end == format!("this mutable borrow of {target} ends here."),
                    "wrong mutable end"
                ),
                BorrowKind::Reserved => bail!("reservation in local"),
            }
        }
        Claim::Survives { owner, held, waiting } => {
            let target = owner.as_deref().unwrap_or("The value it pointed to");
            let body = waiting.iter().rev().try_fold(text, |rest, call| {
                rest.strip_suffix(&format!(" {call} still needs the reference.")).context("missing waiting call")
            })?;
            let rest = body
                .strip_prefix(target)
                .and_then(|s| s.strip_prefix(" stays borrowed"))
                .context("wrong surviving place")?;
            if held.is_empty() {
                ensure!(rest == ".", "spurious holder")
            } else {
                let names = rest.strip_prefix(", because ").context("missing reason")?;
                let end = subjects(names, held)?;
                ensure!(
                    end == if held.len() == 1 {
                        " is still used."
                    } else {
                        " are still used."
                    },
                    "wrong surviving holders"
                );
            }
        }
        Claim::Read(x) => ensure!(text == format!("{x} is read here."), "wrong read"),
        Claim::Invalid {
            through,
            mutable,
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
                Change::Activation | Change::Reservation | Change::Borrow => "was borrowed mutably",
                Change::SharedBorrow => "was borrowed immutably",
                Change::Read => "was read",
                Change::Update => "was updated",
            };
            let subject = match (through, cause) {
                (false, _) | (_, Change::Move | Change::End) => owner.clone(),
                (true, _) => format!("The value behind {owner}"),
            };
            ensure!(
                text.starts_with(&format!("{subject} {prefix} on L{line}, ")),
                "wrong invalidation"
            );
            let until = if *mutable {
                " until you assign it a new value"
            } else {
                ""
            };
            let hidden = hidden
                .as_ref()
                .map(|(spelling, by)| format!(", and here {spelling} means {by}"))
                .unwrap_or_default();
            ensure!(
                text == format!(
                    "{subject} {prefix} on L{line}, so you can’t use {name}{until}{hidden}."
                ),
                "invalid reference"
            );
        }
        Claim::Borrowed {
            restriction,
            owner,
            holders,
            several,
            until,
            hidden,
        } => {
            let mut rest = text;
            if let Some((spelling, by)) = hidden {
                rest = rest
                    .strip_prefix(&format!(
                        "{owner} still has its value, but here {spelling} means {by}. "
                    ))
                    .context("hidden owner")?;
            }
            if !holders.is_empty() {
                let subject = if restriction.through {
                    format!("The value behind {owner}")
                } else {
                    owner.clone()
                };
                rest = rest
                    .strip_prefix(&format!("{subject} is borrowed immutably by "))
                    .context("immutable loan")?;
                rest = subjects(rest, holders)?;
                rest = rest.strip_prefix('.').context("last holder")?;
            }
            if let Some((kept, kind)) = &restriction.mutable {
                let holder = kept.first().context("missing keeper")?;
                let prefix = match kind {
                    BorrowKind::Mutable if restriction.indirect || kept.len() > 1 => {
                        ensure!(holders.is_empty() && !several, "incompatible borrow");
                        let target = if restriction.through {
                            format!("The value behind {owner}")
                        } else {
                            owner.clone()
                        };
                        let by = rest
                            .strip_prefix(&format!("{target} is still borrowed mutably through "))
                            .context("wrong antecedent")?;
                        rest = subjects(by, kept)?;
                        let mut predicate = String::new();
                        if hidden.is_none() && !restriction.through {
                            predicate.push_str(&format!(", so you can’t use {owner} here"));
                        }
                        predicate.push('.');
                        predicate
                    }
                    BorrowKind::Mutable => {
                        ensure!(holders.is_empty() && !several, "overlapping mutable loan");
                        if restriction.through {
                            format!("The value behind {owner} is borrowed mutably by {holder}.")
                        } else if hidden.is_some() {
                            format!("{owner} is borrowed mutably by {holder}.")
                        } else {
                            format!("{owner} is borrowed mutably by {holder}, so you can’t use {owner} here.")
                        }
                    }
                    BorrowKind::Reserved if kept.len() != 1 || restriction.indirect => {
                        bail!("ambiguous reservation")
                    }
                    BorrowKind::Reserved if restriction.through => {
                        format!("{holder} has reserved a mutable borrow of what {owner} points to.")
                    }
                    BorrowKind::Reserved => {
                        format!("{holder} has reserved a mutable borrow of {owner}.")
                    }
                    BorrowKind::Shared => bail!("extra immutable loan"),
                };
                rest = rest
                    .trim_start()
                    .strip_prefix(&prefix)
                    .context("mutable holder")?;
            }
            let end = if *several {
                "The last of these borrows"
            } else {
                "This borrow"
            };
            rest = rest
                .strip_prefix(&format!(" {end} ends on L{until}."))
                .context("loan date")?;
            if hidden.is_none() {
                ensure!(
                    !restriction.replace || restriction.through,
                    "replacement under a direct loan"
                );
                let active = matches!(restriction.mutable, Some((_, BorrowKind::Mutable)));
                let required=match (restriction.through,active) {
                    (true,true) if restriction.replace=>format!(" You can reassign {owner}, but you can’t move it or read or write through it here."),
                    (true,false) if restriction.replace=>format!(" You can reassign {owner} or read through it, but you can’t write through it or move it here."),
                    (true,true)=>format!(" You can’t move {owner} or read or write through it here."),
                    (true,false)=>format!(" You can read through {owner}, but you can’t write through it or move it here."),
                    (false,true)=>String::new(),
                    (false,false) if restriction.mutable.is_some()=>format!(" You can still read {owner}, but you can’t change or move it here."),
                    _=>format!(" While it’s borrowed, you can only read {owner} or borrow it immutably."),
                };
                ensure!(rest == required, "wrong permission");
            } else {
                ensure!(rest.is_empty(), "permission on hidden name");
            }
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
