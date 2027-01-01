//! Read the hover's two projections. Even equal sentences may
//! require different events and different numbered text ranges.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) enum Fact {
    Heading(Slot),
    ResultColumn(usize),
    TestColumn(usize),
    TestEnd(usize, Option<usize>),
    Fixed(Slot),
    Event(Id),
    /// A branching page identifies the marked occurrence in each
    /// participating visit, never a receipt taken from another visit.
    At(usize),
    /// The borrow occurrence, with its return on the same mark.
    DirectAt(usize),
    /// The borrowing occurrence and the anchor of this return.
    ReleaseAt(usize, usize),
    OneEnd(usize, usize, usize),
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
            Fact::Direct(..) => Fact::DirectAt(self.sites[0].start),
            // The first link is the return. The next one identifies
            // which issue it ends, including repeated call inputs.
            Fact::Release(_) => Fact::ReleaseAt(self.sites[1].start, self.sites[0].start),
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

fn holders_in_order<'a>(mut rest: &'a str, names: &[String]) -> Result<&'a str> {
    ensure!(!names.is_empty(), "no holders");
    for (i, holder) in names.iter().enumerate() {
        let punctuation = match (i, names.len()) {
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
    Ok(rest)
}

// Check the participants and date independently of say(). Preserve
// repetitions and declaration order, including numbered shadowed names.
fn names(claim: &Claim, text: &str) -> Result<()> {
    use crate::steps::words::{
        Assembly, BorrowKind, Change, Delivery, Exit, Ground, Product, Referent, Supply, To,
    };
    let expected_dates = |lines: &[usize]| -> Result<String> {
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
        Ok(expected)
    };
    let verify_dates = |text: &str, lines: &[usize]| -> Result<()> {
        ensure!(text == expected_dates(lines)?, "wrong loss dates");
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
        Claim::TestColumn { call, keyword } => ensure!(
            matches!(*keyword, "if let" | "match")
                && text
                    == format!(
                        "The result of {call} is a temporary. The {keyword} tests this value."
                    ),
            "wrong tested temporary"
        ),
        Claim::Tested {
            call,
            ty: Kind::Value(ty),
            keyword,
        } => {
            let description = text
                .strip_prefix(&format!("{call} returns "))
                .and_then(|s| s.strip_suffix(&format!(". The {keyword} checks its variant.")))
                .context("wrong test of a call result")?;
            ensure!(
                matches!(*keyword, "if let" | "match") && ground(description, ty),
                "wrong tested type"
            )
        }
        Claim::TestEnd(call) => ensure!(
            text == format!("The temporary holding the result of {call} is dropped here."),
            "wrong temporary dropped"
        ),
        Claim::ResultColumn {
            name,
            keyword,
            still,
        } => {
            let subject = if *still {
                format!("{name} can still")
            } else {
                format!("{name} can")
            };
            ensure!(
                matches!(*keyword,"if"|"match") &&
                text == format!("{subject} have a value here, so the result of the `{keyword}` has a column of its own."),
                "wrong reason for the separate column"
            );
        }
        Claim::OldValue(name, ty) => {
            let what = match *ty {
                Kind::STRING => "String",
                _ => "value",
            };
            ensure!(
                ty.needs_drop() && text == format!("The old {what} of {name} is dropped."),
                "wrong preceding drop"
            );
        }
        Claim::AfterDrop(name) => ensure!(
            text == format!("Then the result moves into {name}."),
            "wrong arrival after drop"
        ),
        Claim::SuppliesArgument {
            call,
            ty: Kind::Value(ty),
        } => {
            let noun = text
                .strip_suffix(&format!(" to {call}."))
                .and_then(|s| s.strip_prefix("This arm supplies "))
                .context("missing argument supply")?;
            ensure!(ground(noun, ty), "wrong argument type");
        }
        Claim::Provides(Kind::Value(ty)) => {
            let noun = text
                .strip_prefix("This arm supplies ")
                .and_then(|t| t.strip_suffix('.'))
                .context("missing arm supply")?;
            ensure!(ground(noun, ty), "wrong type supplied by arm");
        }
        Claim::Install {
            name,
            keyword,
            moved,
        } => {
            let verb = if *moved {
                "moves into"
            } else {
                "is assigned to"
            };
            ensure!(
                text == format!("The value of the {keyword} expression {verb} {name}."),
                "wrong assignment of result"
            );
        }
        Claim::Move(x, to) | Claim::Copy(x, to) => {
            let suffix = match to {
                To::Named(y) => format!("into {y}."),
                To::Caller => "to the caller.".into(),
            };
            let how = if matches!(claim, Claim::Move(..)) {
                "moves"
            } else {
                "is copied"
            };
            ensure!(text == format!("{x} {how} {suffix}"), "wrong transfer");
        }
        Claim::Result(call, ty, to) => match to {
            To::Caller if ty == &Kind::STRING => ensure!(
                text == format!("The String from {call} moves to the caller."),
                "wrong String return"
            ),
            To::Named(y) if !ty.moves() => ensure!(
                text == format!("The {} from {call} goes into {y}.", ty.spelling()),
                "wrong result"
            ),
            _ => {
                let Kind::Value(g) = ty else {
                    bail!("nonground call result")
                };
                let end = match to {
                    To::Named(y) => format!(" into {y}."),
                    To::Caller => " to the caller.".into(),
                };
                let verb = if ty.moves() { "moves" } else { "returns" };
                let noun = text
                    .strip_prefix(&format!("{call} {verb} "))
                    .and_then(|s| s.strip_suffix(&end))
                    .context("wrong call transfer")?;
                ensure!(ground(noun, g), "wrong result type");
            }
        },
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
        Claim::Borrow { name, owner } => ensure!(
            text == format!("{name} borrows {owner} immutably."),
            "borrow endpoints"
        ),
        Claim::CallBorrow {
            call,
            owner,
            access,
            readers,
            joined,
            still,
        } => {
            let rest = text.strip_prefix(call).context("wrong borrowing call")?;
            let target = if access.through {
                format!("what {owner} points to")
            } else {
                owner.clone()
            };
            if access.kind == BorrowKind::Reserved && !joined {
                ensure!(!still, "reservation after return");
                let reason = rest
                    .strip_prefix(&format!(" reserves a mutable borrow of {target}. "))
                    .context("wrong reservation")?;
                if readers.is_empty() {
                    ensure!(
                        reason == "The reservation still allows reads.",
                        "wrong reservation reason"
                    );
                } else {
                    ensure!(!access.through, "named borrow of a pointee");
                    let answer = reason
                        .strip_prefix("That’s allowed while ")
                        .context("missing overlap")?;
                    let tail = holders_in_order(answer, readers)?;
                    let (verb, end) = match readers.as_slice() {
                        [one] => ("borrows", format!("{one}’s last use")),
                        _ => ("borrow", "their last uses".into()),
                    };
                    ensure!(
                        tail == format!(
                            " {verb} {target}, because {call} only uses {target} after {end}."
                        ),
                        "wrong order of uses"
                    );
                }
            } else {
                ensure!(
                    readers.is_empty(),
                    "overlap claim without a separate reservation"
                );
                let verb = if access.through {
                    " reborrows "
                } else {
                    " borrows "
                };
                let how = match access.kind {
                    BorrowKind::Shared => "immutably",
                    _ => "mutably",
                };
                let rest = rest
                    .strip_prefix(verb)
                    .and_then(|s| s.strip_prefix(&target))
                    .context("wrong borrow target")?;
                let rest = rest
                    .strip_prefix(&format!(" {how} until it returns."))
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
        Claim::OneReturn(call) => ensure!(
            text == format!("{call} has returned. One immutable borrow ends here."),
            "wrong number of ends"
        ),
        Claim::SelectedEnd(x) => ensure!(
            text == format!("The immutable borrow of {x} ends here on this way."),
            "wrong alternative"
        ),
        Claim::EitherOwner {
            name,
            first,
            second,
        } => ensure!(
            text == format!("{name} is an immutable reference to {first} or {second}."),
            "wrong owners"
        ),
        Claim::MaybeBorrowed {
            owner,
            holder,
            moved,
            mutable,
        } => {
            let by = format!("borrowed immutably by {holder}");
            let (fact, consequence) = match moved {
                None => (
                    format!("{owner} may be {by}"),
                    "borrow it mutably here".to_owned(),
                ),
                Some(line) => (
                    format!(
                        "{owner} may have moved on L{line}, so you can’t use {owner} here. \
                             On the other way {owner} is {by}"
                    ),
                    format!("assign to {owner} either"),
                ),
            };
            let rest = text.strip_prefix(&fact).context("wrong alternatives")?;
            if *mutable {
                ensure!(
                    rest == format!(", so you can’t {consequence}."),
                    "wrong restriction"
                );
            } else {
                ensure!(rest == ".", "extra restriction on a fixed owner");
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
            text == format!(
                "{x} isn’t mut, so you can’t reassign it. You can still change what it points to."
            ),
            "wrong fixed pointer"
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
            on_way,
        } => {
            let rest = if *on_way {
                text.strip_prefix("On this way ")
                    .context("missing qualification on a last use")?
            } else {
                text
            };
            ensure!(
                rest == format!(
                    "{last} isn’t used after L{line}, so {}",
                    ending(owner, *still)
                ),
                "release endpoints"
            );
        }
        Claim::Away {
            names,
            owner,
            still,
        } => {
            let rest = text
                .strip_prefix("On this way ")
                .context("wrong qualifier")?;
            let rest = holders_in_order(rest, names)?;
            let rest = rest
                .strip_prefix(if names.len() > 1 {
                    " aren’t"
                } else {
                    " isn’t"
                })
                .context("wrong number of holders")?;
            let end = if *still {
                ending(owner, true)
            } else {
                format!("the immutable borrow of {owner} ends here.")
            };
            ensure!(
                rest == format!(" used any more, so {end}"),
                "wrong alternative end"
            );
        }
        Claim::InvalidOnWays {
            name,
            owner,
            causes,
            possible,
        } => {
            ensure!(!causes.is_empty(), "missing cause");
            let mut tail = text.strip_prefix(owner).context("wrong owner")?;
            if *possible {
                tail = tail.strip_prefix(" may have").context("wrong certainty")?;
            }
            for (n, (cause, lines)) in causes.iter().enumerate() {
                if n != 0 {
                    tail = tail.strip_prefix(" or").context("missing alternative")?;
                }
                let expected = match cause {
                    Change::Move => " moved",
                    Change::Activation => bail!("separate description of activation"),
                    Change::Borrow if *possible => " been borrowed mutably",
                    Change::Borrow => " was borrowed mutably",
                    Change::End if *possible => " gone out of scope",
                    Change::End => " went out of scope",
                    Change::Assignment if *possible => " been reassigned",
                    Change::Assignment => " was reassigned",
                };
                tail = tail
                    .strip_prefix(&format!("{expected} on {}", expected_dates(lines)?))
                    .context("wrong cause or line")?;
            }
            ensure!(
                tail == format!(", so you can’t use {name} here."),
                "wrong lost reference"
            );
        }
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
                Change::Borrow => "was borrowed mutably",
                Change::Activation => "was borrowed exclusively",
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
                rest = holders_in_order(rest, holders)?;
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
                    .strip_prefix(&format!(" {end} ends on {}.", expected_dates(until)?))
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
