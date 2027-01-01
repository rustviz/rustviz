//! Read the hover's two projections. Even equal sentences may
//! require different events and different numbered text ranges.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) enum Fact {
    Heading(Slot),
    Fixed(Slot),
    Event(Id),
    /// A branching page identifies the marked occurrence in each
    /// participating visit, never a receipt taken from another visit.
    At(usize),
    Prior(usize),
    Way(usize, usize),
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
    pub sites: Vec<Site>,
}

impl Sentence {
    // On a forked page the event at this mark is resolved separately
    // in each specified visit. These keys occur only in the SVG.
    pub fn printed(&self) -> Self {
        let mut w = self.clone();
        w.fact = match self.fact {
            Fact::Event(_) if matches!(self.claim, Claim::Replaced(..)) => {
                Fact::Prior(self.sites[0].start)
            }
            Fact::Event(_) => Fact::At(self.sites[0].start),
            Fact::Function(_) => Fact::Function(self.sites[0].start),
            other => other,
        };
        w
    }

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

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    text: String,
    pub fact: Fact,
    pieces: Vec<usize>,
}

#[derive(Clone, Deserialize)]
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

fn names(claim: &Claim, text: &str) -> Result<()> {
    use crate::steps::words::{
        Assembly, BorrowKind, Change, Delivery, Exit, Ground, Product, Receipt, Referent,
        ResultForm, Supply, To,
    };
    let verify_dates = |text: &str, lines: &[usize]| -> Result<()> {
        ensure!(
            !lines.is_empty() && lines.windows(2).all(|p| p[0] < p[1]),
            "missing or disordered losses"
        );
        let last = lines[lines.len() - 1];
        let expected = match lines.len() {
            1 => format!("L{last}"),
            2 => format!("L{} or L{last}", lines[0]),
            _ => format!("L{last} or earlier"),
        };
        ensure!(text == expected, "wrong loss dates");
        Ok(())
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
        Claim::Then => ensure!(text == "The if block.", "wrong first alternative"),
        Claim::Else => ensure!(text == "The else branch.", "wrong second alternative"),
        Claim::Skip => ensure!(text == "Skip the block.", "wrong implicit alternative"),
        Claim::Arm(index) => ensure!(
            *index > 0 && text == format!("Arm {index}."),
            "wrong arm number"
        ),
        Claim::Test(name) => ensure!(text == format!("{name} is read here."), "test subject"),
        Claim::MaybeEmpty(name) => ensure!(
            text == format!("{name} may be uninitialized, so you can’t use {name}."),
            "conditional initialization"
        ),
        Claim::Unavailable {
            name,
            lines,
            possible,
            empty,
            mutable,
        } => {
            let rate = match (empty, possible) {
                (true, _) => "may be uninitialized or may have moved",
                (_, true) => "may have moved",
                _ => "moved",
            };
            let until = if *mutable {
                " until you assign it a new value"
            } else {
                ""
            };
            let dates = text
                .strip_prefix(&format!("{name} {rate} on "))
                .and_then(|s| s.strip_suffix(&format!(", so you can’t use {name}{until}.")))
                .context("wrong loss, certainty or advice")?;
            verify_dates(dates, lines)?;
        }
        Claim::MaybeReplaced { name, ty, still }
        | Claim::Leaves(name, ty, Exit::MaybeDropped { still }) => {
            let (prefix, when) = match claim {
                Claim::Leaves(..) => (format!("{name} goes out of scope. If it"), "here"),
                _ => (format!("If {name}"), "first"),
            };
            let (verb, noun) = if *ty == Kind::STRING {
                ("owns", "String")
            } else {
                ("has", "value")
            };
            let prefix = if *still {
                format!("{prefix} still")
            } else {
                prefix
            };
            ensure!(
                text == format!("{prefix} {verb} a {noun}, that {noun} is dropped {when}."),
                "wrong conditional destruction"
            );
        }
        Claim::Leaves(name, ty, Exit::Departed { lines, possible }) => {
            let noun = if *ty == Kind::STRING {
                "String"
            } else {
                "value"
            };
            let how = if *possible { "may have moved" } else { "moved" };
            let dates = text
                .strip_prefix(&format!("{name} goes out of scope. Its {noun} {how} on "))
                .and_then(|s| s.strip_suffix('.'))
                .context("wrong departure")?;
            verify_dates(dates, lines)?;
        }
        Claim::Full(name, ty) => {
            let verb = if ty.needs_drop() { "owns" } else { "holds" };
            ensure!(
                text.starts_with(&format!("{name} {verb} ")),
                "wrong possession"
            );
        }
        Claim::Return(Kind::STR) => ensure!(
            text == "An immutable reference to a string slice is returned to the caller.",
            "wrong string literal return"
        ),
        Claim::Copy(s, To::Caller) => ensure!(
            text == format!("{s} is copied to the caller."),
            "wrong copy to the caller"
        ),
        Claim::Copy(s, To::Named(d)) => {
            ensure!(text == format!("{s} is copied into {d}."), "wrong copy")
        }
        Claim::Move(s, To::Caller) => ensure!(
            text == format!("{s} moves to the caller."),
            "wrong move to the caller"
        ),
        Claim::Move(s, To::Named(d)) => {
            ensure!(text == format!("{s} moves into {d}."), "wrong move")
        }
        Claim::Copy(s, To::DiscardingCall(name)) => ensure!(
            text == format!("{s} is copied into {name}. The reference it returns isn’t used."),
            "wrong copy into a call"
        ),
        Claim::Move(s, To::DiscardingCall(name)) => ensure!(
            text == format!("{s} moves into {name}. The reference it returns isn’t used."),
            "wrong move into a call"
        ),
        Claim::FieldBorrow { field, as_slice } => {
            let start = if *as_slice {
                "The caller receives a slice of the String in self."
            } else {
                "The caller receives an immutable reference to self."
            };
            ensure!(
                text.strip_prefix(start).and_then(|s| s.strip_suffix('.')) == Some(field.as_str()),
                "wrong field or conversion in returned reference"
            );
        }
        Claim::SliceRead(s, to) => {
            let destination = match to {
                To::Caller => "to the caller".to_owned(),
                To::Named(x) => format!("into {x}"),
                To::DiscardingCall(x) => format!("into {x}. The reference it returns isn’t used"),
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
            result,
            access,
            joined,
            still,
        } => {
            ensure!(
                !*as_slice || access.direct_shared(),
                "unexpected slice receiver"
            );
            let how = if *as_slice { " as a string slice" } else { "" };
            if let Some(c) = result {
                ensure!(access.direct_shared(), "unexpected result loan");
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
                        ensure!(!*joined && !*still && text == format!("{owner} is borrowed immutably{how} by {call}. {subject} {sent} {name}, so this borrow ends on L{date}. While it’s borrowed, you can only read {owner} or borrow it immutably."), "result borrow date");
                        return Ok(());
                    }
                    Receipt::Unused if *joined => {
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
            let rest = text.strip_prefix(call).context("wrong borrowing call")?;
            let target = if access.through {
                format!("what {owner} points to")
            } else {
                owner.clone()
            };
            if access.kind == BorrowKind::Reserved && !joined {
                ensure!(!still && rest==format!(" reserves a mutable borrow of {target}. The reservation still allows reads."),"wrong reservation");
            } else {
                let verb = if access.through {
                    " reborrows "
                } else {
                    " borrows "
                };
                let mode = match access.kind {
                    BorrowKind::Shared => "immutably",
                    _ => "mutably",
                };
                let rest = rest
                    .strip_prefix(verb)
                    .and_then(|s| s.strip_prefix(&target))
                    .context("wrong borrow target")?;
                let rest = rest
                    .strip_prefix(&format!(" {mode}{how} until it returns."))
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
            unused,
            access,
            still,
        } => {
            if *unused {
                ensure!(
                    access.direct_shared()
                        && text
                            == format!(
                                "The result of {call} isn’t used, so {}",
                                ending(owner, *still)
                            ),
                    "discarded result end"
                );
                return Ok(());
            }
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
                BorrowKind::Reserved => ensure!(!still && text==format!("{call} borrows {target} mutably for the call. That borrow ends when {call} returns."),"wrong activation"),
            }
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
                matches!(
                    call.strip_suffix("()").unwrap_or(call).rsplit("::").next(),
                    Some("as_str" | "r#as_str")
                ) && owners.as_slice() == std::slice::from_ref(owner)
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
            let head = if let ResultForm::Through(receiver) = form {
                let Receipt::Binding(x) = to else {
                    bail!("missing destination for String view")
                };
                ensure!(
                    matches!(
                        call.strip_suffix("()").unwrap_or(call).rsplit("::").next(),
                        Some("as_str" | "r#as_str")
                    ),
                    "wrong slice method"
                );
                format!("{x} is assigned a slice of the String that {receiver} refers to.")
            } else if matches!(form, ResultForm::Converted) {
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
            ensure!(ground(object, ty), "wrong shared referent");
        }
        Claim::Reference(name, Referent::External(ty)) => {
            let object = text
                .strip_prefix(&format!("{name} is an immutable reference to "))
                .and_then(|s| s.strip_suffix('.'))
                .context("wrong shared parameter")?;
            ensure!(ground(object, ty), "wrong shared referent");
        }
        Claim::Reference(name, Referent::Literal) => ensure!(
            text == format!("{name} is an immutable reference to a string literal."),
            "wrong literal"
        ),
        Claim::Reference(name, Referent::Result(call)) => ensure!(
            text == format!("{name} holds the immutable reference returned by {call}."),
            "wrong result"
        ),
        Claim::MutableReference(name, referent) => {
            let obj = text
                .strip_prefix(&format!("{name} is a mutable reference to "))
                .and_then(|t| t.strip_suffix(&format!(". You can read or write through {name}.")))
                .context("wrong mutable pointer")?;
            match referent {
                Referent::Local(owner) => ensure!(obj == owner, "wrong referent"),
                Referent::External(ty) => ensure!(ground(obj, ty), "wrong pointee type"),
                Referent::Literal
                | Referent::Result(_)
                | Referent::ResultSlice(_)
                | Referent::LocalSlice(_) => bail!("wrong mutable origin"),
            }
        }
        Claim::Heading(x, Kind::Mutable(ty)) => ensure!(
            text == format!("{x}: &mut {}, which can be moved.", ty.spelling()),
            "mutable parameter heading"
        ),
        Claim::Parameter(x, Kind::Mutable(ty)) => {
            let noun = text
                .strip_prefix("The caller passes a mutable reference to ")
                .and_then(|s| s.strip_suffix(&format!(" as {x}.")))
                .context("wrong parameter")?;
            ensure!(ground(noun, ty), "wrong parameter type");
        }
        Claim::FixedReference(x) => ensure!(
            text == format!("{x} isn’t mut, so you can’t reassign it."),
            "wrong fixed pointer"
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
            mutable,
            via,
            name,
            owner,
            cause,
            line,
            hidden,
        } => {
            let (reason, rest) = text
                .split_once(&format!(" on L{line}, so you can’t use {name}"))
                .context("wrong invalidation date or binding")?;
            let valid = match cause {
                Change::Move => reason == format!("{owner} moved"),
                Change::Assignment => reason == format!("{owner} was reassigned"),
                Change::End => reason == format!("{owner} went out of scope"),
                Change::Activation { method, at } if at < line => {
                    reason
                        == format!(
                            "{method} borrowed {owner} mutably once its arguments were ready,"
                        )
                }
                Change::Activation { at, .. } => {
                    at == line && reason == format!("{owner} was borrowed mutably")
                }
                Change::Borrow => reason == format!("{owner} was borrowed mutably"),
            };
            ensure!(valid, "wrong cause of lost use");
            let rest = if *mutable {
                rest.strip_prefix("’s old value")
                    .context("wrong value of mutable binding")?
            } else {
                rest
            };
            let rest = if let Some((spelling, by)) = hidden {
                rest.strip_prefix(&format!(", and here {spelling} means {by}"))
                    .context("missing shadow")?
            } else {
                rest
            };
            if let Some((call, owners)) = via {
                let subject = if *mutable { "that value" } else { name };
                let names = rest
                    .strip_prefix(&format!(
                        ". By {call}’s signature, using {subject} would keep "
                    ))
                    .and_then(|s| s.strip_suffix(" borrowed."))
                    .context("no reason for the loss")?;
                owners_on_page(names, owners)?;
            } else {
                ensure!(rest == ".", "unexpected result supplier");
            }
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
                for (i, holder) in holders.iter().enumerate() {
                    let punctuation = match (i, holders.len()) {
                        (0, _) => "",
                        (1, 2) => " and ",
                        (pos, n) if pos == n - 1 => ", and ",
                        _ => ", ",
                    };
                    rest = rest
                        .strip_prefix(punctuation)
                        .and_then(|t| t.strip_prefix(holder))
                        .context("wrong set or order of holders")?;
                }
                rest = rest.strip_prefix('.').context("last holder")?;
            }
            if let Some((holder, kind)) = &restriction.mutable {
                let prefix = match kind {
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
            if hidden.is_none() {
                let end = if *several {
                    "The last of these borrows"
                } else {
                    "This borrow"
                };
                rest = rest
                    .strip_prefix(&format!(" {end} ends on L{until}."))
                    .context("loan date")?;
                if restriction.replace {
                    ensure!(restriction.through, "replacement under a direct loan");
                    rest = rest
                        .strip_prefix(&format!(" You can replace {owner}."))
                        .context("shallow replacement")?;
                }
                let active = matches!(restriction.mutable, Some((_, BorrowKind::Mutable)));
                let required=match (restriction.through,active) {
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

#[test]
fn arm_names_can_be_checked_without_the_writer() {
    let labels = [
        (Claim::Then, "The if block."),
        (Claim::Else, "The else branch."),
        (Claim::Skip, "Skip the block."),
        (Claim::Arm(1), "Arm 1."),
        (Claim::Arm(8), "Arm 8."),
    ];
    for (claim, want) in &labels {
        for (_, text) in &labels {
            assert_eq!(names(claim, text).is_ok(), want == text);
        }
        assert!(names(claim, "Move x.").is_err());
    }
    assert!(names(&Claim::Arm(0), "Arm 0.").is_err());
}

#[test]
fn a_literal_and_a_copied_reference_cannot_be_described_as_mutable_or_moved() {
    use crate::steps::words::To;
    let claims = [
        Claim::Return(Kind::STR),
        Claim::Copy("x".into(), To::Caller),
        Claim::Move("x".into(), To::Caller),
        Claim::Copy("x".into(), To::Named("y".into())),
        Claim::Move("x".into(), To::Named("y".into())),
    ];
    for (i, line) in [
        "An immutable reference to a string slice is returned to the caller.",
        "x is copied to the caller.",
        "x moves to the caller.",
        "x is copied into y.",
        "x moves into y.",
        "A mutable reference to a string slice is returned to the caller.",
        "x is copied into x.",
        "y moves into x.",
    ]
    .iter()
    .enumerate()
    {
        for (j, claim) in claims.iter().enumerate() {
            assert_eq!(names(claim, line).is_ok(), i == j, "{claim:?} / {line}");
        }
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
