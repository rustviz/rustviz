//! Read the text a student sees against one obligation. Consume each
//! phrase in order, including every article, negative, date and final
//! stop. Only the fact vocabulary is common with the writer.
use super::*;
use crate::steps::answer::Permissions;
use crate::steps::words::{
    Alternative, Assembly, BorrowDate, BorrowKind, BorrowedPlace, Borrowing, BranchName, CallInput,
    CallInputs, Change, Continuation, Coverage, Delivery, ElementRead, ElementUse, EndCause, Exit,
    Ground, Hidden, Join, KeptBy, Line, Movement, Need, NextValue, Pointee, Product, ReadFor,
    Readers, Receipt, Referent, Remaining, Repetition, Restriction, ResultForm, ResultUse, Supply,
    Survival, To, WriteFrom,
};

fn string(ty: &Kind) -> bool {
    matches!(ty, Kind::Value(Ground::String))
}

fn verb(ty: &Kind) -> &'static str {
    if takes(ty) {
        "moves"
    } else {
        "goes"
    }
}

fn possession(ty: &Kind) -> &'static str {
    if drops(ty) {
        "owns"
    } else {
        "holds"
    }
}

// Units and slices have a different noun in running text.
fn ground(ty: &Ground) -> &str {
    match ty {
        Ground::Unit => "()",
        Ground::Str => "str",
        Ground::String => "String",
        Ground::Char => "char",
        Ground::Bool => "bool",
        Ground::Isize => "isize",
        Ground::Usize => "usize",
        Ground::F32 => "f32",
        Ground::F64 => "f64",
        Ground::I8 => "i8",
        Ground::U8 => "u8",
        Ground::I16 => "i16",
        Ground::U16 => "u16",
        Ground::I32 => "i32",
        Ground::U32 => "u32",
        Ground::I64 => "i64",
        Ground::U64 => "u64",
        Ground::I128 => "i128",
        Ground::U128 => "u128",
        Ground::Whole(w) => &w.name,
        Ground::Slice(t) => &t.name,
    }
}

fn spelled(ty: &Kind) -> String {
    match ty {
        Kind::Shared(t) => format!("&{}", ground(t)),
        Kind::Mutable(t) => format!("&mut {}", ground(t)),
        Kind::Value(t) => ground(t).into(),
    }
}

pub(super) fn number(n: usize) -> String {
    n.to_string()
        .bytes()
        .map(|c| ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'][usize::from(c - b'0')])
        .collect()
}

fn suffix(n: usize) -> String {
    if n > 1 {
        number(n)
    } else {
        String::new()
    }
}

pub(super) fn temporary(t: &Kind, n: usize) -> String {
    format!("the temporary {}{}", spelled(t), suffix(n))
}

fn base(product: &Product) -> &Kind {
    match product {
        Product::EmptyVector(t)
        | Product::Plain(t)
        | Product::Variant(t, _)
        | Product::List(t, _)
        | Product::Repeat { vector: t, .. } => t,
    }
}

fn article(name: &str) -> bool {
    let first = name.split([':', ' ', '#']).next().unwrap_or("");
    let initial = first.chars().next().map(|c| c.to_ascii_lowercase());
    matches!(initial, Some('a' | 'e' | 'i' | 'o'))
        || first.len() == 1
            && matches!(initial, Some('f' | 'h' | 'l' | 'm' | 'n' | 'r' | 's' | 'x'))
}

fn abbreviated(name: &str) -> String {
    let letters: Vec<_> = name.chars().collect();
    if letters.len() <= 32 || name.contains(" (L") {
        return name.into();
    }
    for head in ["Option<", "Result<", "Vec<", "Box<"] {
        if name.starts_with(head) {
            return format!("{head}…>");
        }
    }
    if letters.first() == Some(&'(') {
        return "(…)".into();
    }
    letters[..16]
        .iter()
        .copied()
        .chain(['…'])
        .chain(letters[letters.len() - 10..].iter().copied())
        .collect()
}

mod across;

// Uniform premises have already been proved on every contributing
// visit. For a clause assembled across visits require an exact,
// nonempty subset and read its modal verb from that set here.
fn partial(Coverage { arrivals, on }: Coverage) -> Result<bool> {
    ensure!(
        on != 0 && on & !arrivals == 0,
        "clause without matching arrivals"
    );
    Ok(on.count_ones() < arrivals.count_ones())
}

// An uncertain absence after a certain move requires an assignment
// on a nonempty subset. Testing the later state alone cannot decide
// whether the move needs a qualifier.
fn refill(m: &Movement) -> Result<bool> {
    let uncertain = partial(m.occurred)?;
    ensure!(
        m.vacant != 0 && m.vacant & !m.occurred.on == 0,
        "loss without move"
    );
    Ok(!uncertain && m.vacant != m.occurred.arrivals)
}

struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn take(&mut self, phrase: impl AsRef<str>) -> Result<()> {
        let expected = phrase.as_ref();
        self.0 = self
            .0
            .strip_prefix(expected)
            .with_context(|| format!("expected {expected:?}"))?;
        Ok(())
    }

    fn done(self) -> Result<()> {
        ensure!(self.0.is_empty(), "extra words");
        Ok(())
    }

    fn object(&mut self, t: &Ground, cap: bool, short: bool) -> Result<()> {
        let (an, word) = match t {
            Ground::Unit => (false, "unit value".to_owned()),
            Ground::Str => (false, "string slice".to_owned()),
            Ground::Slice(t) => {
                let item = t
                    .name
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .context("missing slice brackets")?;
                (false, format!("slice of {item} values"))
            }
            Ground::Whole(w) => {
                let name = if short {
                    abbreviated(&w.name)
                } else {
                    w.name.clone()
                };
                (article(&name), name)
            }
            _ => {
                let name = ground(t);
                (name.starts_with(['i', 'f']), name.into())
            }
        };
        self.take(if cap { "A" } else { "a" })?;
        if an {
            self.take("n")?;
        }
        self.take(" ")?;
        self.take(word)
    }

    fn noun(&mut self, ty: &Kind, cap: bool, short: bool) -> Result<()> {
        match ty {
            Kind::Value(t) => self.object(t, cap, short),
            Kind::Mutable(t) => {
                self.take(if cap { "A" } else { "a" })?;
                self.take(" mutable reference to ")?;
                self.object(t, false, false)
            }
            Kind::Shared(t) => {
                self.take(if cap { "An" } else { "an" })?;
                self.take(" immutable reference to ")?;
                self.object(t, false, false)
            }
        }
    }

    fn length(&mut self, t: &Kind, count: Option<u128>) -> Result<()> {
        if count == Some(0) {
            self.take("an empty ")?;
            return self.take(spelled(t));
        }
        self.noun(t, false, false)?;
        if let Some(n) = count {
            self.take(" with ")?;
            if n == 1 {
                self.take("one element")?;
            } else {
                self.take(format!("{n} elements"))?;
            }
        }
        Ok(())
    }

    fn product(&mut self, p: &Product) -> Result<()> {
        match p {
            Product::EmptyVector(t) => {
                self.take("an empty ")?;
                self.take(spelled(t))
            }
            Product::List(t, n) => self.length(t, Some(*n as u128)),
            Product::Repeat {
                vector,
                element,
                length,
                effect,
            } => {
                self.length(vector, *length)?;
                match effect {
                    Repetition::Dropped => self.take(". vec! drops the supplied value"),
                    Repetition::Evaluated => self.take(". vec! still evaluates the value once"),
                    Repetition::Kept => self.take(". vec! keeps the supplied value"),
                    Repetition::Clones { count, source } => {
                        self.take(". ")?;
                        match *count {
                            1 => self.take("One of them is a clone")?,
                            2 => self.take("Two of them are clones")?,
                            n => self.take(format!("{n} of them are clones"))?,
                        }
                        self.take(" of ")?;
                        if let Some(name) = source {
                            return self.take(name);
                        }
                        self.take("the supplied ")?;
                        self.take(if string(element) {
                            "String"
                        } else if matches!(element, Kind::Shared(_)) {
                            "reference"
                        } else {
                            "value"
                        })
                    }
                    Repetition::CloneForLength => {
                        self.take(". ")?;
                        if drops(element) {
                            self.take("At length zero, vec! drops the ")?;
                            if string(element) {
                                self.take("String. Otherwise it keeps the String")?;
                            } else {
                                self.take("supplied value. Otherwise it keeps that value")?;
                            }
                        } else {
                            self.take("For a nonempty list, vec! keeps the supplied value")?;
                        }
                        self.take(" and clones it for the other positions")
                    }
                    Repetition::LengthOnly => Ok(()),
                    Repetition::DropIfEmpty => {
                        self.take(". At length zero, vec! drops the supplied value")
                    }
                }
            }
            Product::Plain(t) => self.noun(t, false, false),
            Product::Variant(t, v) => {
                self.noun(t, false, false)?;
                self.take(format!(" ({v})"))
            }
        }
    }

    fn destination(&mut self, to: &To) -> Result<()> {
        match to {
            To::Caller => self.take(" to the caller"),
            To::Named(x) if x.ends_with(']') => self.take(format!(" for {x}")),
            To::Named(x) => self.take(format!(" into {x}")),
            To::DiscardingCall(x) => {
                self.take(format!(" into {x}"))?;
                self.take(". The reference it returns isn’t used")
            }
        }
    }

    fn target(&mut self, owner: &str, through: bool) -> Result<()> {
        if through {
            self.take("what ")?;
        }
        self.take(owner)?;
        if through {
            self.take(" points to")?;
        }
        Ok(())
    }

    fn borrowing(&mut self, place: &str, access: Borrowing) -> Result<()> {
        let how = match access.kind {
            BorrowKind::Shared => "immutably",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutably",
        };
        if access.through {
            self.take(how)?;
            self.take(" reborrows ")?;
            self.target(place, true)
        } else {
            self.take("borrows ")?;
            self.take(place)?;
            self.take(" ")?;
            self.take(how)
        }
    }

    fn release(
        &mut self,
        owner: &str,
        access: Borrowing,
        why: &EndCause,
        issued: &[usize],
        still: Option<Remaining>,
        arguments: &Option<CallInputs>,
    ) -> Result<()> {
        if arguments.is_some() {
            ensure!(
                matches!(why, EndCause::Call(_) | EndCause::Unused(_))
                    && access.kind == BorrowKind::Shared,
                "unrelated argument"
            );
        }
        if access.kind == BorrowKind::Reserved && !matches!(why, EndCause::Reassigned(_)) {
            ensure!(
                still.is_none() && issued.is_empty(),
                "outstanding activation"
            );
            let EndCause::Call(name) = why else {
                bail!("reservation without call")
            };
            self.take(name)?;
            self.take(" borrows ")?;
            self.target(owner, access.through)?;
            self.take(" mutably for the call. That borrow ends when ")?;
            self.take(name)?;
            return self.take(" returns");
        }
        match why {
            EndCause::Assembly(n) => self.take(format!("◇{n} is complete, so "))?,
            EndCause::AfterCopy => self.take("Rust has copied the element, so ")?,
            EndCause::AfterReading => self.take("The reference has been read, so ")?,
            EndCause::Unused(call) => {
                ensure!(
                    access.kind == BorrowKind::Shared
                        || access.kind == BorrowKind::Mutable && !access.through,
                    "wrong discarded result"
                );
                self.take("The result of ")?;
                self.take(call)?;
                self.take(" isn’t used, so ")?;
            }
            EndCause::Call(call) => {
                self.take(call)?;
                self.take(" has returned, so ")?;
            }
            EndCause::Last {
                names,
                here,
                line,
                next,
            } => self.last_use(names, *here, *next, *line)?,
            EndCause::Reassigned(by) => {
                ensure!(access.through && still.is_none(), "unrelated reassignment");
                self.take(owner)?;
                self.take(" is reassigned, so the ")?;
                self.take(if access.kind != BorrowKind::Shared {
                    "mutable"
                } else {
                    "immutable"
                })?;
                self.take(" borrow")?;
                if let Some(name) = by {
                    self.take(" made for ")?;
                    self.take(name)?;
                } else {
                    self.dates(issued)?;
                }
                self.take(" no longer restricts ")?;
                return self.take(owner);
            }
            EndCause::Lifetime => {}
        }
        self.end(
            owner,
            access,
            still,
            issued,
            arguments,
            matches!(why, EndCause::Lifetime),
        )
    }

    fn end(
        &mut self,
        owner: &str,
        access: Borrowing,
        still: Option<Remaining>,
        issued: &[usize],
        arguments: &Option<CallInputs>,
        first: bool,
    ) -> Result<()> {
        self.take(if first { "Th" } else { "th" })?;
        self.take(if issued.is_empty() && arguments.is_none() {
            "is "
        } else {
            "e "
        })?;
        self.take(match access.kind {
            BorrowKind::Shared => "immutable",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutable",
        })?;
        self.take(" borrow of ")?;
        self.target(owner, access.through)?;
        if !issued.is_empty() {
            self.dates(issued)?;
        }
        match arguments {
            None => {}
            Some(CallInputs::Positions(inputs)) => {
                ensure!(!inputs.is_empty(), "no carrying input");
                self.take(" used for ")?;
                let receiver = inputs[0] == CallInput::Receiver;
                if receiver {
                    self.take("the receiver")?;
                    if inputs.len() > 1 {
                        self.take(" and ")?;
                    }
                }
                let args = &inputs[usize::from(receiver)..];
                match args {
                    [] => {}
                    [CallInput::OnlyArgument] => self.take("the argument")?,
                    _ => {
                        let mut last = 0;
                        let mut numbers = vec![];
                        for input in args {
                            let CallInput::Number(n) = *input else {
                                bail!("unexpected receiver or sole argument")
                            };
                            ensure!(n > last, "wrong argument order");
                            numbers.push(n.to_string());
                            last = n;
                        }
                        self.take("argument")?;
                        self.take(if args.len() == 1 { " " } else { "s " })?;
                        self.list(&numbers)?;
                    }
                }
            }
            Some(CallInputs::Formatted(names)) => {
                self.take(" used to format ")?;
                self.list(names)?;
            }
        }
        self.take(" ends here")?;
        if let Some(place) = still {
            self.take(", but ")?;
            self.target(owner, place.place == BorrowedPlace::Referent)?;
            self.take(if partial(place.coverage)? {
                " may still be borrowed"
            } else {
                " is still borrowed"
            })?;
        }
        Ok(())
    }

    fn last_use(
        &mut self,
        names: &[String],
        here: Option<Alternative>,
        next: NextValue,
        date: Option<usize>,
    ) -> Result<()> {
        self.qualifier(here)?;
        if next == NextValue::Varies {
            self.take(if here.is_some() { "th" } else { "Th" })?;
            self.take(if names.len() == 1 {
                "is value of "
            } else {
                "ese values of "
            })?;
        }
        self.list(names)?;
        self.take(if names.len() == 1 {
            " isn’t used "
        } else {
            " aren’t used "
        })?;
        match next {
            NextValue::Varies => self.take("again")?,
            NextValue::On(n) => {
                ensure!(names.len() == 1, "one replacement for several names");
                self.take(format!("again before it gets a new value on L{n}"))?;
            }
            NextValue::None => match date {
                Some(n) => self.take(format!("after L{n}"))?,
                None => self.take("any more")?,
            },
        }
        self.take(", so ")
    }

    fn qualifier(&mut self, here: Option<Alternative>) -> Result<()> {
        match here {
            Some(Alternative::Branch) => self.take("In this branch, "),
            Some(Alternative::Arm) => self.take("In this arm, "),
            None => Ok(()),
        }
    }

    fn subject(&mut self, owner: &str, through: bool) -> Result<()> {
        if through {
            self.take("What ")?;
            self.take(owner)?;
            self.take(" points to")
        } else if owner.starts_with("the temporary ") {
            self.take("The ")?;
            self.take(&owner[4..])
        } else {
            self.take(owner)
        }
    }

    fn kept(&mut self, names: &[String], target: &str, through: bool) -> Result<()> {
        self.list(names)?;
        self.take(if names.len() == 1 {
            " keeps "
        } else {
            " keep "
        })?;
        self.target(target, through)?;
        self.take(" borrowed")
    }

    fn restriction(&mut self, x: &str, r: &Restriction) -> Result<()> {
        if r.holders.iter().map(|k| k.need).max() == Some(Need::Enclosed) {
            let names = r
                .holders
                .iter()
                .map(|k| {
                    if k.need == Need::Input {
                        format!("the lifetime of {}", k.name)
                    } else if let Some(from) = k.from.as_ref().filter(|f| !f.ends_with(']')) {
                        format!("{} (from {from})", k.name)
                    } else {
                        k.name.clone()
                    }
                })
                .collect::<Vec<_>>();
            if partial(r.coverage)? {
                self.list(&names)?;
                self.take(" may keep ")?;
                self.target(x, r.access.through)?;
                self.take(" borrowed")?;
            } else {
                self.kept(&names, x, r.access.through)?;
            }
            return self.take(match r.access.kind {
                BorrowKind::Shared => " immutably",
                BorrowKind::Mutable => " mutably",
                _ => bail!("a reservation cannot hold an element"),
            });
        }
        let kinds = r.holders.iter().map(|k| k.need);
        let lifetime = kinds
            .clone()
            .any(|n| matches!(n, Need::Lifetime | Need::Input));
        let derived = kinds.clone().any(|n| n == Need::Derived);
        let immutable = r.access.kind == BorrowKind::Shared;
        if r.access.kind == BorrowKind::Reserved {
            ensure!(
                !partial(r.coverage)? && !lifetime && !derived,
                "uncertain reservation"
            );
            let [call] = r.holders.as_slice() else {
                bail!("reservation without a unique call")
            };
            ensure!(
                matches!(call.by, KeptBy::Call(_)),
                "reservation without a call"
            );
            self.take(&call.name)?;
            self.take(" has reserved a mutable borrow of ")?;
            return self.target(x, r.access.through);
        }
        ensure!(!immutable || !derived, "wrong kind of reborrow");
        if let [k] = r.holders.as_slice() {
            if let Some(name) = k.from.as_ref().filter(|_| !immutable) {
                ensure!(!lifetime && derived, "wrong source for restriction");
                if name.ends_with(']') {
                    self.take(format!("Using {} from {name}", k.name))?;
                } else {
                    self.take(format!("By {name}’s signature, using {}", k.name))?;
                }
                self.take(if partial(r.coverage)? {
                    " may keep "
                } else {
                    " keeps "
                })?;
                self.target(x, r.access.through)?;
                return self.take(" borrowed mutably");
            }
        }
        self.subject(x, r.access.through)?;
        let chain = !immutable && (derived || r.holders.len() > 1);
        match (partial(r.coverage)?, lifetime || chain) {
            (false, false) => self.take(" is borrowed ")?,
            (true, false) => self.take(" may be borrowed ")?,
            (false, true) => self.take(" is still borrowed ")?,
            (true, true) => self.take(" may still be borrowed ")?,
        }
        self.take(if immutable { "immutably" } else { "mutably" })?;
        self.take(if lifetime {
            " for "
        } else if chain {
            " through "
        } else {
            " by "
        })?;
        let mut names = vec![];
        for k in &r.holders {
            let mut name = String::new();
            if matches!(k.need, Need::Input) {
                ensure!(
                    matches!(k.by, KeptBy::Name(_) | KeptBy::Result),
                    "call has no input lifetime here"
                );
                name.push_str("the lifetime of ");
            }
            name.push_str(&k.name);
            if let Some(call) = &k.from {
                ensure!(
                    k.need < Need::Lifetime && matches!(k.by, KeptBy::Name(_)),
                    "unexpected call"
                );
                if !call.ends_with(']') {
                    name.push_str(&format!(" (from {call})"));
                }
            }
            names.push(name);
        }
        let count = r
            .holders
            .iter()
            .filter(|k| k.from.as_ref().is_some_and(|c| !c.ends_with(']')))
            .count();
        if immutable && !lifetime && count != 0 && count < names.len() {
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    self.take(if i + 1 == names.len() {
                        ", and by "
                    } else {
                        ", by "
                    })?;
                }
                self.take(name)?;
            }
            Ok(())
        } else {
            self.list(&names)
        }
    }

    // Recognize an offer only at this production in the grammar.
    // An arbitrary string search would not identify its subject.
    fn offer(&mut self, prefix: &str, allowed: Permissions) -> Result<bool> {
        let present = self.0.starts_with(prefix);
        ensure!(
            present == allowed.offers_assignment(),
            "missing or false assignment offer"
        );
        if present {
            self.take(prefix)?;
        }
        Ok(present)
    }

    fn permission(&mut self, x: &str, limits: &[Restriction], allowed: Permissions) -> Result<()> {
        let through = limits
            .first()
            .context("missing restriction")?
            .access
            .through;
        ensure!(
            limits.iter().all(|r| r.access.through == through),
            "different places"
        );
        let exclusive = limits.iter().any(|r| r.access.kind == BorrowKind::Mutable);
        if through {
            self.through_permission(x, exclusive, allowed)?;
        } else if let Some(r) = limits
            .iter()
            .find(|r| r.access.kind == BorrowKind::Reserved)
        {
            self.take(". Until ")?;
            self.take(&r.holders[0].name)?;
            self.take(format!(
                " begins, you can only read {x} or borrow it immutably"
            ))?;
        } else if !exclusive {
            self.take(format!(
                ". While it’s borrowed, you can only read {x} or borrow it immutably"
            ))?;
        }
        Ok(())
    }

    fn through_permission(&mut self, x: &str, exclusive: bool, allowed: Permissions) -> Result<()> {
        let assign = self.offer(". You can reassign ", allowed)?;
        if exclusive {
            if assign {
                self.take(format!("{x}, but you can’t move it"))?;
            } else {
                self.take(format!(". You can’t move {x}"))?;
            }
            self.take(" or read or write through it here")?;
        } else {
            if assign {
                self.take(format!("{x} or read through it"))?;
            } else {
                self.take(format!(". You can read through {x}"))?;
            }
            self.take(", but you can’t write through it or move it here")?;
        }
        Ok(())
    }

    fn list(&mut self, names: &[String]) -> Result<()> {
        ensure!(!names.is_empty(), "missing holder");
        for (index, name) in names.iter().enumerate() {
            if index > 0 {
                if names.len() > 2 {
                    self.take(",")?;
                }
                if index + 1 == names.len() {
                    self.take(" and")?;
                }
                self.take(" ")?;
            }
            self.take(name)?;
        }
        Ok(())
    }

    fn alternatives(&mut self, names: &[String]) -> Result<()> {
        ensure!(!names.is_empty(), "missing alternatives");
        for (index, s) in names.iter().enumerate() {
            if index != 0 {
                if names.len() > 2 {
                    self.take(",")?;
                }
                if index + 1 == names.len() {
                    self.take(" or")?;
                }
                self.take(" ")?;
            }
            self.take(s)?;
        }
        Ok(())
    }

    fn objects(&mut self, alternatives: &[Referent]) -> Result<()> {
        ensure!(alternatives.len() >= 2, "single alternative");
        let alternatives: Vec<_> = alternatives
            .iter()
            .enumerate()
            .filter(|(i, value)| !alternatives[..*i].contains(value))
            .map(|(_, r)| r)
            .collect();
        for (i, r) in alternatives.iter().enumerate() {
            if i > 0 {
                if alternatives.len() > 2 {
                    self.take(",")?;
                }
                if i + 1 == alternatives.len() {
                    self.take(" or")?;
                }
                self.take(" ")?;
            }
            self.object_name(r)?;
        }
        Ok(())
    }

    fn object_name(&mut self, r: &Referent) -> Result<()> {
        match r {
            Referent::External(_, parameter) => {
                self.take("what ")?;
                self.take(parameter)?;
                self.take(" pointed to on entry")?;
            }
            Referent::Element(name, how) => {
                if *how == ElementRead::Slice {
                    self.take("a string slice from ")?;
                    self.take(name)?;
                } else {
                    self.take("what the reference ")?;
                    if *how == ElementRead::Copy {
                        self.take("copied ")?;
                    }
                    self.take("from ")?;
                    self.take(name)?;
                    self.take(" points to")?;
                }
            }
            Referent::Literal => self.take("a string literal")?,
            Referent::Constant => self.take("a constant")?,
            Referent::Result(name) if name.ends_with(']') => self.take(name)?,
            Referent::ResultSlice(name) if name.ends_with(']') => {
                self.take("a slice of ")?;
                self.take(name)?;
            }
            Referent::Result(name) | Referent::Reborrow(name) | Referent::ResultSlice(name) => {
                if matches!(r, Referent::ResultSlice(_)) {
                    self.take("a slice of ")?;
                }
                self.take("what ")?;
                self.take(name)?;
                self.take(if matches!(r, Referent::ResultSlice(_)) {
                    " returned a reference to"
                } else {
                    "’s result points to"
                })?;
            }
            Referent::LocalSlice(name) => {
                self.take("a slice of ")?;
                self.take(name)?;
            }
            Referent::Local(n) => self.take(n)?,
        }
        Ok(())
    }

    fn targets(&mut self, p: &Pointee) -> Result<()> {
        if !p.alternatives.is_empty() {
            ensure!(
                p.owner.is_none() && p.alternatives.len() >= 2,
                "wrong set of referents"
            );
            self.take(" (")?;
            self.objects(&p.alternatives)?;
            self.take(")")?;
        }
        Ok(())
    }

    // The address and its owner are two different obligations.
    // Only an incoming referent has no name on this page.
    fn copied(&mut self, p: &Pointee, transfer: Option<&To>) -> Result<()> {
        if p.element {
            self.take("One element is copied")?;
            if let Some(to) = transfer {
                self.destination(to)?;
            }
            self.take(" through ")?;
            self.take(&p.pointer)?;
            return self.targets(p);
        }
        if let Some(x) = &p.owner {
            self.take(x)?;
        } else {
            self.take("What ")?;
            self.take(&p.pointer)?;
            self.take(" points to")?;
        }
        self.targets(p)?;
        self.take(" is copied")?;
        if let Some(to) = transfer {
            self.destination(to)?;
        }
        if p.owner.is_some() {
            self.take(" through ")?;
            self.take(&p.pointer)?;
        }
        Ok(())
    }

    fn replacement(&mut self, owner: Option<&str>) -> Result<()> {
        self.take("The old value")?;
        if let Some(x) = owner {
            self.take(" of ")?;
            self.take(x)?;
        }
        self.take(" is dropped. Then ")
    }

    fn stored(&mut self, p: &Pointee) -> Result<()> {
        self.take(" into ")?;
        if let Some(x) = &p.owner {
            self.take(x)?;
            self.take(" through ")?;
            self.take(&p.pointer)?;
        } else {
            self.target(&p.pointer, true)?;
        }
        self.targets(p)
    }

    fn contribution(
        &mut self,
        from: &Supply,
        position: &str,
        product: &Product,
        assembly: &Assembly,
    ) -> Result<()> {
        match from {
            Supply::Address {
                owner,
                access,
                weakened,
            } => {
                if *weakened {
                    ensure!(
                        access.kind == BorrowKind::Mutable,
                        "weakening a shared borrow"
                    );
                    self.subject(owner, access.through)?;
                    self.take(" is borrowed mutably. An immutable reference goes")?;
                } else {
                    self.take(match access.kind {
                        BorrowKind::Shared => "An immutable reference to ",
                        BorrowKind::Mutable => "A mutable reference to ",
                        BorrowKind::Reserved => bail!("reservation in a position"),
                    })?;
                    self.target(owner, access.through)?;
                    self.take(" goes")?;
                }
            }
            Supply::Through(p) => self.copied(p, None)?,
            Supply::Move(x) => self.take(format!("{x} moves"))?,
            Supply::Copy(x) => self.take(format!("{x} is copied"))?,
            Supply::Call(f, t) => {
                ensure!(matches!(t, Kind::Value(_)), "missing returned address");
                self.take(format!("The result of {f} {}", verb(t)))?
            }
            Supply::Reference {
                element: Some(copy),
                ..
            } => {
                ensure!(
                    copy.use_as == ElementUse::Part,
                    "wrong element contribution"
                );
                self.take(if copy.as_slice {
                    "A string slice from "
                } else {
                    "An immutable reference from "
                })?;
                self.take(copy.expression.as_ref().unwrap_or(&copy.owner))?;
                self.take(" goes")?;
            }
            Supply::Reference {
                call,
                mutable,
                slice,
                ..
            } => {
                match (mutable, slice) {
                    (false, false) => self.take("The immutable reference")?,
                    (false, true) => self.take("A slice through the reference")?,
                    (true, false) => self.take("The mutable reference")?,
                    _ => bail!("mutable slice adjustment"),
                }
                self.take(format!(" from {call}"))?;
                self.take(if *mutable { " moves" } else { " goes" })?;
            }
            Supply::Calculation => self.take("The result of this calculation goes")?,
            Supply::Value => self.take("This value goes")?,
            Supply::Block => self.take("The result of this block goes")?,
            Supply::Unit => self.take("The unit value () goes")?,
            Supply::Built(n, t) => self.take(format!("◇{n} is complete. It {}", verb(t)))?,
        }
        self.take(" into ")?;
        if let Product::Repeat { .. } = product {
            self.take("vec! for ")?;
        }
        match assembly {
            Assembly::Binding(name) => self.take(name)?,
            Assembly::Number(n) => {
                self.take(format!("◇{n}, a new "))?;
                self.take(spelled(base(product)))?;
            }
        }
        self.take(format!(" ({position}"))?;
        if let (Assembly::Binding(_), Product::Variant(_, v)) = (assembly, product) {
            self.take(format!(" of {v}"))?;
        }
        self.take(")")?;
        if let Supply::Reference {
            owners,
            alternatives,
            element: None,
            ..
        } = from
        {
            if !owners.is_empty() || !alternatives.is_empty() {
                self.take(". Using it")?;
                self.requirements(owners, alternatives, false)?;
            }
        }
        Ok(())
    }

    fn delivered(&mut self, n: usize, t: &Kind, to: &Delivery) -> Result<()> {
        match to {
            Delivery::Through(p) if drops(t) => self.replacement(p.owner.as_deref())?,
            Delivery::Replace(x) => {
                ensure!(drops(t) && takes(t), "replacement without glue");
                self.replacement(Some(x))?;
            }
            _ => {}
        }
        self.take(format!("◇{n}"))?;
        match to {
            Delivery::Through(p) => {
                self.take(" ")?;
                self.take(verb(t))?;
                return self.stored(p);
            }
            Delivery::Replace(x) => return self.take(format!(" moves into {x}")),
            Delivery::Unused => {
                ensure!(!drops(t), "lost drop");
                return self.take(" is complete and isn’t kept");
            }
            Delivery::Named(_) | Delivery::Call(_) | Delivery::Caller => {}
        }
        self.take(" is complete. It ")?;
        self.take(verb(t))?;
        match to {
            Delivery::Named(x) => self.take(format!(" into {x}")),
            Delivery::Call(f) => self.take(format!(" to {f}")),
            Delivery::Caller => self.take(" to the caller"),
            _ => bail!("delivery form"),
        }
    }

    fn received(&mut self, f: &str, t: &Kind, to: &To) -> Result<()> {
        if matches!(to, To::Caller) && string(t) {
            self.take(format!("The String from {f} moves"))?;
        } else if takes(t) {
            self.take(format!("{f} moves "))?;
            self.noun(t, false, false)?;
        } else if matches!(to, To::Caller) {
            self.take(format!("{f} returns "))?;
            self.noun(t, false, false)?;
        } else {
            self.take(format!("The {} from {f} goes", spelled(t)))?;
        }
        self.destination(to)
    }

    fn change(
        &mut self,
        cause: &Change,
        possible: bool,
        plural: bool,
        lines: &[usize],
    ) -> Result<()> {
        ensure!(!plural || !possible, "uncertain plural subject");
        match cause {
            Change::Move => self.take(" moved")?,
            Change::Assignment => self.take(if possible {
                " been reassigned"
            } else if plural {
                " were reassigned"
            } else {
                " was reassigned"
            })?,
            Change::End => self.take(if possible {
                " gone out of scope"
            } else {
                " went out of scope"
            })?,
            Change::Checked(call) => {
                self.take(if possible { " been" } else { " was" })?;
                self.take(" checked for a mutable borrow when ")?;
                self.take(call)?;
                self.take(" started")?;
            }
            Change::Borrow | Change::Activation(_) | Change::Reservation => {
                self.take(if possible {
                    " been borrowed mutably"
                } else if plural {
                    " were borrowed mutably"
                } else {
                    " was borrowed mutably"
                })?;
                if let Change::Activation(Some(name)) = cause {
                    self.take(" once ")?;
                    self.take(name)?;
                    self.take("’s arguments were ready,")?;
                }
            }
            Change::SharedBorrow | Change::Formatting | Change::Read | Change::Update => {
                self.take(if possible {
                    " been"
                } else if plural {
                    " were"
                } else {
                    " was"
                })?;
                self.take(match cause {
                    Change::SharedBorrow => " borrowed immutably",
                    Change::Formatting => " borrowed immutably by the call that ended",
                    Change::Read => " read",
                    _ => " updated",
                })?;
            }
        }
        self.dates(lines)
    }

    fn dates(&mut self, lines: &[usize]) -> Result<()> {
        ensure!(
            !lines.is_empty() && lines.windows(2).all(|p| p[0] < p[1]),
            "missing or repeated dates"
        );
        self.take(" on L")?;
        match lines {
            [a] => self.take(a.to_string()),
            [a, b] => self.take(format!("{a} or L{b}")),
            [.., last] => self.take(format!("{last} or earlier")),
            [] => unreachable!(),
        }
    }

    fn possible_drop(&mut self, name: &str, t: &Kind, still: bool) -> Result<()> {
        ensure!(drops(t), "drop without destructor");
        self.take(format!("If {name}"))?;
        if still {
            self.take(" still")?;
        }
        self.take(if string(t) {
            " owns a String, that String"
        } else {
            " has a value, that value"
        })?;
        self.take(" is dropped")
    }

    fn movement(&mut self, moves: &Movement, empty: bool) -> Result<()> {
        if empty {
            ensure!(
                partial(moves.occurred)?,
                "empty despite a move on every visit"
            );
            self.take(" may have no value yet or")?;
        }
        if partial(moves.occurred)? {
            self.take(" may have")?;
        }
        self.take(" moved")?;
        self.dates(&moves.lines)?;
        if refill(moves)? {
            self.take(" and may not have a new value")?;
        }
        Ok(())
    }

    fn leaves(&mut self, name: Option<&str>, t: &Kind, why: &Exit) -> Result<()> {
        self.take(" goes out of scope")?;
        match why {
            Exit::Plain => Ok(()),
            Exit::MaybeDropped { still, moves } => {
                self.take(". ")?;
                if let Some(m) = moves {
                    ensure!(
                        drops(t) && m.vacant != m.occurred.arrivals,
                        "no possible drop"
                    );
                    if refill(m)? {
                        ensure!(*still, "initially empty after a move");
                        self.take(name.context("no name for new value")?)?;
                        self.take(" moved")?;
                        self.dates(&m.lines)?;
                        return self.take(". If it has a new value, that value is dropped here");
                    }
                } else {
                    ensure!(!*still, "partial drop without a reason");
                }
                self.possible_drop("it", t, *still)?;
                self.take(" here")
            }
            Exit::Departed(m) => {
                ensure!(takes(t), "move on a Copy type");
                if refill(m)? {
                    ensure!(!drops(t), "missing possible drop");
                    self.take(". ")?;
                    self.take(name.context("no name for new value")?)?;
                } else {
                    self.take(if string(t) {
                        ". Its String"
                    } else {
                        ". Its value"
                    })?;
                }
                self.movement(m, false)
            }
            Exit::Dropped => {
                ensure!(drops(t), "drop on a plain type");
                self.take(if string(t) {
                    ". The String it owns is dropped here"
                } else {
                    ". Its value is dropped here"
                })
            }
            Exit::Moved(line) => {
                ensure!(takes(t), "move on a Copy type");
                if string(t) {
                    self.take(format!(
                        ". Its String moved on L{line}, so it owns nothing to drop"
                    ))
                } else {
                    self.take(format!(". Its value moved on L{line}"))
                }
            }
        }
    }

    fn receipt(
        &mut self,
        call: &str,
        brackets: bool,
        to: &Receipt,
        owners: &[String],
        alternatives: &[Vec<String>],
        form: &ResultForm,
    ) -> Result<()> {
        if matches!(form, ResultForm::Into(_) | ResultForm::Through(_)) {
            let method = call.strip_suffix("()").unwrap_or(call).rsplit("::").next();
            ensure!(
                matches!(method, Some("as_str" | "r#as_str")),
                "wrong slice method"
            );
        }
        if let Receipt::Element(copy) = to {
            ensure!(
                brackets && matches!(form, ResultForm::Original),
                "unexpected element reference"
            );
            let from = copy.expression.as_ref().unwrap_or(&copy.owner);
            match &copy.use_as {
                ElementUse::Argument(to) if copy.as_slice => {
                    self.take("A string slice from ")?;
                    self.take(from)?;
                    self.take(" is passed to ")?;
                    self.take(to)?;
                }
                ElementUse::Scalar(to) => {
                    self.take("Rust copies the value of ")?;
                    self.take(call)?;
                    if let Some(dest) = to {
                        self.take(format!(" into {dest}"))?;
                    }
                }
                ElementUse::Copy(_) | ElementUse::Argument(_) => {
                    self.take(copy.expression.as_deref().unwrap_or("Rust"))?;
                    self.take(match copy.use_as {
                        ElementUse::Argument(_) => " passes an immutable reference from ",
                        _ => " copies a reference out of ",
                    })?;
                    self.take(&copy.owner)?;
                    match &copy.use_as {
                        ElementUse::Copy(name) => {
                            self.take(" into ")?;
                            self.take(name)?;
                        }
                        ElementUse::Argument(name) => {
                            self.take(" to ")?;
                            self.take(name)?;
                        }
                        _ => (),
                    }
                }
                ElementUse::Binding(_) | ElementUse::Caller => {
                    if let ElementUse::Binding(to) = &copy.use_as {
                        self.take(to)?;
                    } else {
                        self.take("The caller")?;
                    }
                    self.take(if copy.as_slice {
                        " receives a string slice from "
                    } else {
                        " receives an immutable reference from "
                    })?;
                    self.take(from)?;
                }
                ElementUse::Unused => {
                    self.take("The immutable reference from ")?;
                    self.take(from)?;
                    self.take(" isn’t used")?;
                }
                ElementUse::Part => {
                    self.take(copy.expression.as_deref().unwrap_or("Rust"))?;
                    self.take(if copy.as_slice {
                        " supplies a string slice from "
                    } else {
                        " supplies an immutable reference from "
                    })?;
                    self.take(&copy.owner)?;
                }
            }
            return Ok(());
        }
        match (to, form) {
            (Receipt::Binding(x), ResultForm::Into(owner)) => {
                ensure!(owners == std::slice::from_ref(owner), "wrong String owner");
                self.take(x)?;
                self.take(" is assigned an immutable reference into ")?;
                return self.take(owner);
            }
            (Receipt::Binding(x), ResultForm::Through(r)) => {
                self.take(x)?;
                self.take(" is assigned a slice of the String that ")?;
                self.take(r)?;
                self.take(" refers to")?;
            }
            (_, ResultForm::Into(_) | ResultForm::Through(_)) => bail!("no receiver of the slice"),
            (_, ResultForm::Converted) if brackets => {
                ensure!(call.ends_with(']'), "missing closing bracket");
                match to {
                    Receipt::Binding(name) => self.take(format!(
                        "{name} is assigned a slice of the String at {call}"
                    ))?,
                    Receipt::Argument(name) => self.take(format!(
                        "A slice of the String at {call} is passed to {name}"
                    ))?,
                    Receipt::Caller => self.take(format!(
                        "The caller receives a slice of the String at {call}"
                    ))?,
                    Receipt::Element(_) | Receipt::Unused | Receipt::Part => {
                        bail!("no destination of indexed slice")
                    }
                }
            }
            (_, ResultForm::Converted) => {
                self.take(call)?;
                self.take(" returns an immutable reference to a String. ")?;
                match to {
                    Receipt::Binding(x) => {
                        self.take(format!("{x} is assigned a slice of that String"))?
                    }
                    Receipt::Argument(f) => {
                        self.take(format!("A slice of that String is passed to {f}"))?
                    }
                    Receipt::Caller => self.take("The caller receives a slice of that String")?,
                    Receipt::Unused | Receipt::Part | Receipt::Element(_) => {
                        bail!("unexpected conversion")
                    }
                }
            }
            (_, ResultForm::SharedReborrow) => {
                self.take(call)?;
                self.take(" returns a mutable reference. ")?;
                match to {
                    Receipt::Argument(f) => {
                        self.take("An immutable reborrow is passed to ")?;
                        self.take(f)?;
                    }
                    Receipt::Binding(x) => {
                        self.take(format!("{x} receives an immutable reborrow"))?
                    }
                    Receipt::Caller => self.take("The caller receives an immutable reborrow")?,
                    _ => bail!("unexpected weakening"),
                }
            }
            (Receipt::Binding(x), ResultForm::Mutable) => {
                self.take(x)?;
                self.take(" is assigned the mutable reference that ")?;
                self.take(call)?;
                self.take(" returns")?;
            }
            (Receipt::Unused, ResultForm::Mutable) => {
                self.take("The mutable reference that ")?;
                self.take(call)?;
                self.take(" returns isn’t used")?;
            }
            (Receipt::Caller | Receipt::Argument(_), ResultForm::Mutable) => {
                self.take("The mutable reference that ")?;
                self.take(call)?;
                if let Receipt::Argument(name) = to {
                    self.take(" returns is passed to ")?;
                    self.take(name)?;
                } else {
                    self.take(" returns goes to the caller")?;
                }
            }
            (_, ResultForm::Mutable) => bail!("unexpected use of a mutable result"),
            (_, ResultForm::Original) if brackets => {
                let (base, _) = call.split_once('[').context("missing index")?;
                ensure!(call.ends_with(']'), "incomplete index");
                match to {
                    Receipt::Binding(x) => {
                        self.take(x)?;
                        self.take(" is assigned a reference ")?;
                        if matches!(owners, [one] if one == base) {
                            self.take("into ")?;
                            self.take(base)?;
                        } else {
                            self.take("to ")?;
                            self.take(call)?;
                        }
                    }
                    Receipt::Argument(f) => {
                        self.take("An immutable reference to ")?;
                        self.take(call)?;
                        self.take(format!(" is passed to {f}"))?;
                    }
                    Receipt::Caller => {
                        self.take("The caller receives an immutable reference to ")?;
                        self.take(call)?;
                    }
                    Receipt::Unused => {
                        self.take(format!("The immutable reference to {call} isn’t used"))?
                    }
                    Receipt::Element(_) | Receipt::Part => bail!("not an index receipt"),
                }
            }
            (Receipt::Binding(x), ResultForm::Original) => {
                self.take(x)?;
                self.take(" is assigned the immutable reference that ")?;
                self.take(call)?;
                self.take(" returns")?;
            }
            (_, ResultForm::Original) => {
                self.take("The immutable reference that ")?;
                self.take(call)?;
                self.take(" returns")?;
                match to {
                    Receipt::Argument(f) => self.take(format!(" is passed to {f}"))?,
                    Receipt::Caller => self.take(" goes to the caller")?,
                    Receipt::Unused => self.take(" isn’t used")?,
                    Receipt::Binding(_) | Receipt::Element(_) | Receipt::Part => {
                        bail!("unexpected contribution")
                    }
                }
            }
        }
        if !owners.is_empty() || !alternatives.is_empty() {
            match to {
                Receipt::Unused | Receipt::Element(_) => return Ok(()),
                Receipt::Caller => self.take(". Using it")?,
                Receipt::Part => bail!("a contribution has its own text"),
                Receipt::Binding(x) if brackets => self.take(format!(". Using {x}"))?,
                Receipt::Binding(x) => self.take(format!(". By {call}’s signature, using {x}"))?,
                Receipt::Argument(_) => self.take(". Using it")?,
            }
            self.requirements(owners, alternatives, false)?;
        }
        Ok(())
    }

    // Read each group as a whole before admitting a separator.
    // A list of single names can still use an ordinary disjunction.
    fn requirements(
        &mut self,
        common: &[String],
        options: &[Vec<String>],
        extra_use: bool,
    ) -> Result<()> {
        ensure!(!common.is_empty() || !options.is_empty(), "missing owner");
        let keep = if extra_use { " would keep " } else { " keeps " };
        if !common.is_empty() {
            self.take(keep)?;
            self.list(common)?;
            self.take(" borrowed")?;
        }
        if options.is_empty() {
            return Ok(());
        }
        let n = options.iter().filter(|g| !g.is_empty()).count();
        ensure!(n > 0 && options.len() > 1, "missing alternative owner");
        let optional = n < options.len();
        if common.is_empty() {
            self.take(if optional && !extra_use {
                " may keep "
            } else {
                keep
            })?;
        } else if optional {
            self.take(if extra_use {
                " and might also keep "
            } else {
                " and may also keep "
            })?;
        } else {
            self.take(if extra_use {
                " and also keep "
            } else {
                " and also keeps "
            })?;
        }
        let grouped = n > 1 && options.iter().any(|g| g.len() > 1);
        if grouped {
            self.take("either ")?;
        }
        for (i, g) in options.iter().filter(|g| !g.is_empty()).enumerate() {
            if i > 0 {
                if grouped || n > 2 {
                    self.take(",")?;
                }
                if grouped || i + 1 == n {
                    self.take(" or")?;
                }
                self.take(" ")?;
            }
            self.list(g)?;
        }
        self.take(" borrowed")?;
        if optional && common.is_empty() && extra_use {
            self.take(" on some paths")?;
        }
        Ok(())
    }

    fn would_keep(
        &mut self,
        why: &crate::steps::words::WouldKeep,
        name: &str,
        old: bool,
    ) -> Result<()> {
        if let Some(call) = &why.signature {
            self.take(". By ")?;
            self.take(call)?;
            self.take("’s signature, using ")?;
        } else {
            self.take(". Using ")?;
        }
        self.take(if old { "that value" } else { name })?;
        self.requirements(&why.owners, &why.alternatives, true)
    }

    fn joined(&mut self, join: &Join, allowed: Permissions, hidden: bool) -> Result<()> {
        match join {
            Join::Across(a) => self.across(a, allowed, hidden)?,
            Join::MaybeEmpty(name) if hidden => {
                self.take(format!("{name} may have no value yet"))?
            }
            Join::MaybeEmpty(name) => {
                self.take(format!(
                    "{name} may have no value yet, so you can’t use {name}"
                ))?;
                self.offer(" until you assign it a new value", allowed)?;
            }
            Join::Unavailable { name, moves, empty } => {
                self.take(name)?;
                self.movement(moves, *empty)?;
                if !hidden {
                    self.take(format!(", so you can’t use {name}"))?;
                    self.offer(" until you assign it a new value", allowed)?;
                }
            }
        }
        Ok(())
    }

    fn borrow_date(&mut self, date: BorrowDate) -> Result<()> {
        let line = match date {
            BorrowDate::End(n) => {
                self.take(", so this borrow ends on L")?;
                n
            }
            BorrowDate::AtChoice { line } => {
                self.take(". The borrow is still active at the test on L")?;
                line
            }
            BorrowDate::Reassigned { .. } => bail!("unexpected replacement"),
            BorrowDate::Return => {
                return self.take(". This borrow stays active through the return")
            }
        };
        self.take(line.to_string())
    }

    fn position(&mut self, argument: Option<CallInput>) -> Result<()> {
        match argument {
            None => Ok(()),
            Some(CallInput::Receiver) => self.take(" as its receiver"),
            Some(CallInput::OnlyArgument) => self.take(" for its argument"),
            Some(CallInput::Number(n)) => self.take(format!(" for argument {n}")),
        }
    }

    fn reservation(
        &mut self,
        owner: &str,
        access: Borrowing,
        call: &str,
        readers: &Option<Readers>,
    ) -> Result<()> {
        self.take(" reserves a mutable borrow of ")?;
        self.target(owner, access.through)?;
        if let Some(Readers::Across { groups }) = readers {
            let mut certain = None;
            let mut possible = Vec::new();
            let mut masks = BTreeSet::new();
            for (coverage, holders) in groups {
                ensure!(
                    !holders.is_empty()
                        && coverage.arrivals == groups[0].0.arrivals
                        && masks.insert(coverage.on),
                    "inconsistent reservation readers"
                );
                if partial(*coverage)? {
                    possible.push(holders);
                } else {
                    certain = Some(holders);
                }
            }
            ensure!(!masks.is_empty(), "no reader");
            if let Some(names) = certain {
                self.take(". Rust still needs ")?;
                self.target(owner, access.through)?;
                self.take(" for ")?;
                self.list(names)?;
            }
            for (i, group) in possible.iter().enumerate() {
                if i == 0 && certain.is_some() {
                    self.take(", and may also need it for ")?;
                } else {
                    self.take(". Rust may still need ")?;
                    self.target(owner, access.through)?;
                    self.take(" for ")?;
                }
                self.list(group)?;
            }
            self.take(if possible.is_empty() {
                ". Each immutable borrow ends before "
            } else {
                ". Any such borrow ends before "
            })?;
            self.take(call)?;
            self.take(" uses its mutable borrow")?;
        } else if let Some(Readers::Present {
            holders,
            lifetime,
            carried,
            loans,
        }) = readers
        {
            if *lifetime {
                self.take(". Rust still needs ")?;
                self.target(owner, access.through)?;
                self.take(" for ")?;
                self.list(holders)?;
                self.take(", but ")?;
            } else {
                self.take(". That’s allowed while ")?;
                if *carried {
                    self.kept(holders, owner, access.through)?;
                } else {
                    self.list(holders)?;
                    self.take(if holders.len() == 1 {
                        " borrows "
                    } else {
                        " borrow "
                    })?;
                    self.target(owner, access.through)?;
                }
                self.take(", because ")?;
            }
            // Application::readers counts the intervals covering
            // this reservation. Copies can share one loan, and
            // one result can require several loans.
            ensure!(!holders.is_empty() && *loans > 0, "loan count");
            match *loans {
                1 => self.take("this immutable borrow ends")?,
                2 => self.take("both immutable borrows end")?,
                count => self.take(format!("all {count} immutable borrows end"))?,
            }
            self.take(" before ")?;
            self.take(call)?;
            self.take(" uses its mutable borrow")?;
        } else {
            self.take(". The reservation still allows reads")?;
        }
        Ok(())
    }

    fn continuing(
        &mut self,
        c: &Continuation,
        owner: &str,
        access: Borrowing,
        call: &str,
        slice: bool,
        argument: Option<CallInput>,
        joined: bool,
        still: Option<Remaining>,
        readers: &Option<Readers>,
    ) -> Result<()> {
        let reserved = access.kind == BorrowKind::Reserved && !joined;
        if reserved {
            self.take(call)?;
            self.reservation(owner, access, call, readers)?;
        }
        match &c.to {
            Receipt::Element(copy) => {
                ensure!(
                    copy.owner == owner
                        && !joined
                        && !slice
                        && c.delivery == ResultUse::Direct
                        && access.kind == BorrowKind::Shared,
                    "unexpected borrow for element"
                );
                self.subject(owner, access.through)?;
                self.take(" is borrowed immutably for ")?;
                self.take(copy.expression.as_deref().unwrap_or("this access"))?;
                return match c.until {
                    BorrowDate::End(_) => {
                        if copy.use_as.reads_reference() {
                            self.take(". This borrow ends once the reference is read")
                        } else {
                            self.take(". This borrow ends once the element is copied")
                        }
                    }
                    BorrowDate::Reassigned { assignment } if access.through => {
                        self.take(format!(". From the assignment on L{assignment}, this borrow no longer restricts "))?;
                        self.take(owner)
                    }
                    BorrowDate::AtChoice { line } => self.take(format!(
                        ". The borrow is still active at the test on L{line}"
                    )),
                    _ => bail!("unexpected end for element copy"),
                };
            }
            _ => {}
        }
        if matches!(c.to, Receipt::Caller) || c.until == BorrowDate::Return {
            ensure!(
                matches!(
                    c.to,
                    Receipt::Caller | Receipt::Argument(_) | Receipt::Binding(_)
                ) && c.until == BorrowDate::Return
                    && access.through
                    && !joined
                    && still.is_none()
                    && c.delivery != ResultUse::Slice,
                "wrong receiver for returned loan"
            );
        }
        if call.ends_with(']') {
            ensure!(
                !joined
                    && argument.is_none()
                    && !slice
                    && c.delivery != ResultUse::SharedReborrow
                    && (c.delivery != ResultUse::Slice
                        || matches!(c.to, Receipt::Binding(_) | Receipt::Argument(_)))
                    && still.is_none()
                    && access.kind == BorrowKind::Shared
                    && call.strip_prefix(owner).is_some_and(|s| s.starts_with('[')),
                "unexpected loan for index"
            );
            match &c.to {
                Receipt::Binding(x) if c.delivery != ResultUse::Slice => {
                    self.take(format!("{x} borrows "))?
                }
                Receipt::Binding(_)
                | Receipt::Element(_)
                | Receipt::Part
                | Receipt::Argument(_)
                | Receipt::Unused
                | Receipt::Caller => self.take("Rust borrows ")?,
            }
            self.target(owner, access.through)?;
            self.take(" immutably")?;
            if matches!(c.to, Receipt::Unused) {
                return self.take(format!(" for {call}. The reference isn’t used"));
            }
            if c.delivery == ResultUse::Slice {
                let (Receipt::Binding(x) | Receipt::Argument(x)) = &c.to else {
                    bail!("missing recipient of the slice")
                };
                self.take(format!(" to take a slice of {call} for {x}"))?;
            } else {
                self.take(" through ")?;
                self.take(call)?;
                if let Receipt::Argument(f) = &c.to {
                    self.take(format!(" for {f}"))?;
                } else if c.to == Receipt::Part {
                    self.take(". The reference becomes part of the new value")?;
                }
            }
            return match c.until {
                BorrowDate::End(n) => self.take(format!(". This borrow ends on L{n}")),
                BorrowDate::Reassigned { assignment } => {
                    ensure!(access.through, "replacement of a direct owner");
                    self.take(format!(". From the assignment on L{assignment}, this borrow no longer restricts {owner}"))
                }
                BorrowDate::AtChoice { line } => self.take(format!(
                    ". The borrow is still active at the test on L{line}"
                )),
                BorrowDate::Return => self.take(". This borrow stays active through the return"),
            };
        }
        match &c.to {
            Receipt::Element(_) => bail!("unexpected element copy"),
            Receipt::Binding(_) | Receipt::Argument(_) | Receipt::Part => {
                ensure!(!joined && still.is_none(), "borrow still required");
                if reserved {
                    self.take(format!(". The mutable borrow starts when {call} begins"))?;
                } else {
                    self.subject(owner,access.through)?;
                    if access.kind==BorrowKind::Mutable {
                        self.take(format!(" is borrowed mutably by {call}"))?;
                    } else {
                        self.take(" is borrowed immutably")?;
                        if slice { self.take(" as a string slice")?; }
                        self.take(format!(" by {call}"))?;
                        self.position(argument)?;
                    }
                }
                self.take(". ")?;
                if c.delivery==ResultUse::Slice {
                    self.take("Rust takes a slice through the returned reference. That slice")?;
                } else if c.delivery==ResultUse::SharedReborrow {
                    self.take("An immutable reborrow of its result")?;
                } else {self.take("Its result")?;}
                match &c.to {
                    Receipt::Part => self.take(" becomes part of the new value")?,
                    Receipt::Binding(name) => self.take(format!(" goes to {name}"))?,
                    Receipt::Argument(name) => self.take(format!(" is passed to {name}"))?,
                    _ => bail!("unexpected reference destination"),
                }
                if let BorrowDate::Reassigned { assignment } = c.until {
                    ensure!(access.through, "replacement of a direct owner");
                    return self.take(format!(". From the assignment on L{assignment}, this borrow no longer restricts {owner}"));
                }
                self.borrow_date(c.until)?;
                if access.kind != BorrowKind::Shared || owner.starts_with("the temporary ") {
                    return Ok(());
                }
                self.take(". While it’s borrowed, you can only read ")?;
                self.target(owner, access.through)?;
                self.take(" or borrow it immutably")
            }
            Receipt::Unused if reserved => self.take(". Its mutable borrow lasts for the call. The result isn’t used"),
            Receipt::Caller if reserved => self.take(format!(". When {call} begins, the mutable borrow starts. It stays active through the return")),
            Receipt::Unused => {
                self.take(call)?;
                self.take(" ")?;
                self.borrowing(owner, access)?;
                if slice {
                    self.take(" as a string slice")?;
                }
                self.position(argument)?;
                if joined {
                    self.take(". Its result isn’t used, so ")?;
                    self.end(owner, access, still, &[], &None, false)
                } else {
                    ensure!(still.is_none(), "extra return on a reservation");
                    self.take(" until it returns")
                }
            }
            Receipt::Caller => {
                self.take(call)?;
                self.take(" ")?;
                self.borrowing(owner, access)?;
                if slice {
                    self.take(" as a string slice")?;
                }
                self.position(argument)?;
                self.take(". This borrow stays active through the return")
            }
        }
    }

    fn line(&mut self, claim: &Line, allowed: Permissions) -> Result<()> {
        use Line::*;
        match claim {
            Joined(join, hidden) => {
                ensure!(
                    hidden.is_none() || (!allowed.read() && allowed.refuses_assignment()),
                    "grant for a hidden name"
                );
                self.joined(join, allowed, hidden.is_some())?;
                if let Some((spelling, selected)) = hidden {
                    self.take(format!(". Here {spelling} means {selected}"))?;
                }
            }
            Empty(x) => self.take(format!("{x} has no value yet"))?,
            Full(x, t) => {
                self.take(format!("{x} {} ", possession(t)))?;
                self.noun(t, false, true)?;
            }
            Lost { name, line } => {
                self.take(format!("{name} moved on L{line}, so you can’t use {name}"))?;
                self.offer(" until you assign it a new value", allowed)?;
            }
            Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                self.take(name)?;
                match value {
                    Hidden::Full => self.take(" has a value, but")?,
                    Hidden::Empty => self.take(" has no value, and")?,
                    Hidden::Moved(line) => self.take(format!(" moved on L{line}, and"))?,
                }
                self.take(format!(" here {spelling} means {by}"))?;
            }
            MutableReference(x, Referent::Reborrow(f)) | Reference(x, Referent::Reborrow(f)) => {
                let mutable = matches!(claim, MutableReference(..));
                self.take(x)?;
                self.take(if mutable {
                    " holds a mutable "
                } else {
                    " holds an immutable "
                })?;
                self.take("reborrow of the reference returned by ")?;
                self.take(f)?;
                if mutable {
                    self.take(format!(". You can read or write through {x}"))?;
                }
            }
            MutableReference(x, Referent::Result(f)) => {
                self.take(x)?;
                self.take(" holds the mutable reference returned by ")?;
                self.take(f)?;
                self.take(". You can read or write through ")?;
                self.take(x)?;
            }
            Reference(x, Referent::Element(list, how)) => {
                self.take(x)?;
                self.take(match how {
                    ElementRead::Copy => " holds an immutable reference copied out of ",
                    ElementRead::Reference => " holds an immutable reference from ",
                    ElementRead::Slice => " holds a string slice from ",
                })?;
                self.take(list)?;
            }
            Reference(x, Referent::Result(f)) => {
                self.take(x)?;
                self.take(if f.ends_with(']') {
                    " holds an immutable reference to "
                } else {
                    " holds the immutable reference returned by "
                })?;
                self.take(f)?;
            }
            Reference(x, Referent::ResultSlice(f)) if f.ends_with(']') => {
                self.take(format!("{x} holds a slice of the String at {f}"))?;
            }
            Reference(x, Referent::ResultSlice(f)) => {
                self.take(x)?;
                self.take(" holds a slice of the String that ")?;
                self.take(f)?;
                self.take("’s result refers to")?;
            }
            Reference(x, Referent::LocalSlice(owner)) => {
                self.take(x)?;
                self.take(" is an immutable reference into ")?;
                self.take(owner)?;
            }
            Reference(x, referent) | MutableReference(x, referent) => {
                let mutable = matches!(claim, MutableReference(..));
                ensure!(
                    !mutable || !matches!(referent, Referent::Literal | Referent::Constant),
                    "mutable reference to a literal"
                );
                self.take(x)?;
                self.take(if mutable {
                    " is a mutable reference to "
                } else {
                    " is an immutable reference to "
                })?;
                match referent {
                    Referent::Local(owner) => self.take(owner)?,
                    Referent::External(t, _) => self.object(t, false, false)?,
                    Referent::Literal => self.take("a string literal")?,
                    Referent::Constant => self.take("a constant")?,
                    _ => bail!("unexpected reference supplier"),
                }
                if mutable {
                    self.take(format!(". You can read or write through {x}"))?;
                }
            }
            Borrowed {
                restrictions,
                via,
                elements,
                owner,
                several,
                until,
                hidden,
            } => {
                if let Some((spelling, by)) = hidden {
                    self.take(format!(
                        "{owner} has a value, but here {spelling} means {by}. "
                    ))?;
                }
                ensure!(!restrictions.is_empty(), "missing restriction");
                for (i, r) in restrictions.iter().enumerate() {
                    ensure!(
                        r.coverage == Coverage::LOCAL,
                        "alternative at a uniform gap"
                    );
                    if i > 0 {
                        ensure!(
                            i == 1
                                && restrictions[0].access.kind == BorrowKind::Shared
                                && r.access.kind == BorrowKind::Reserved,
                            "simultaneous exclusive and shared"
                        );
                        self.take(". ")?;
                    }
                    self.restriction(owner, r)?;
                    if let Some(list) = via {
                        self.take(" because Rust uses one lifetime for the elements of ")?;
                        self.take(list)?;
                    }
                    if r.access.kind == BorrowKind::Mutable && !r.access.through && hidden.is_none()
                    {
                        self.take(format!(", so you can’t use {owner} here"))?;
                    }
                }
                self.take(if *several {
                    ". The last of these borrows"
                } else {
                    ". This borrow"
                })?;
                let promised = restrictions
                    .iter()
                    .flat_map(|r| &r.holders)
                    .any(|k| k.by == KeptBy::Result);
                ensure!(
                    promised == until.is_empty(),
                    "wrong date for the return lifetime"
                );
                if promised {
                    self.take(" stays active through the return")?;
                } else {
                    self.take(" ends")?;
                    self.dates(until)?;
                }
                for item in elements {
                    ensure!(
                        item.owners.len() >= 2
                            && item.owners.contains(owner)
                            && item.names.iter().all(|name| restrictions
                                .iter()
                                .flat_map(|r| &r.holders)
                                .any(|h| h.name == *name)),
                        "missing element holder or owner"
                    );
                    self.take(". ")?;
                    self.list(&item.owners)?;
                    self.take(" stay borrowed while ")?;
                    self.alternatives(&item.names)?;
                    self.take(" is used")?;
                }
                if hidden.is_none() {
                    self.permission(owner, restrictions, allowed)?;
                }
            }
            Invalid {
                carried: true,
                via,
                name,
                owner,
                through,
                cause,
                line,
                hidden,
            } => {
                ensure!(via.is_none(), "unexpected signature behind a carried loan");
                self.take(format!("Using {name} here would keep "))?;
                self.target(owner, *through)?;
                self.take(" borrowed across the ")?;
                self.take(match cause {
                    Change::Move => "move",
                    Change::End => "end of its scope",
                    Change::Assignment => "assignment",
                    Change::Update => "update",
                    Change::Borrow => "mutable borrow",
                    Change::Reservation => "reservation of a mutable borrow",
                    Change::Activation(_) => "start of the mutable borrow",
                    Change::Checked(_) => "check for a mutable borrow",
                    Change::Formatting => "call, which ends",
                    Change::SharedBorrow => "immutable borrow",
                    Change::Read => "read",
                })?;
                self.take(format!(" on L{line}"))?;
                if self.offer(". You can assign ", allowed)? {
                    self.take(name)?;
                    self.take(" a new value")?;
                }
                if let Some((x, by)) = hidden {
                    self.take(format!(". Here {x} means {by}"))?;
                }
            }
            Invalid {
                carried: false,
                via,
                name,
                owner,
                through,
                cause,
                line,
                hidden,
            } => {
                if let (false, Change::Activation(Some(method))) = (*through, cause) {
                    self.take(method)?;
                    self.take(" borrowed ")?;
                    self.take(owner)?;
                    self.take(" mutably once its arguments were ready, on L")?;
                    self.take(line.to_string())?;
                } else {
                    self.subject(owner, *through)?;
                    self.change(cause, false, false, &[*line])?;
                }
                self.take(format!(", so you can’t use {name}"))?;
                let old = via.is_some() && allowed.offers_assignment();
                if via.is_some() {
                    self.offer("’s old value", allowed)?;
                } else {
                    self.offer(" until you assign it a new value", allowed)?;
                }
                if let Some((spelling, by)) = hidden {
                    self.take(format!(", and here {spelling} means {by}"))?;
                }
                if let Some(why) = via {
                    ensure!(
                        crate::steps::audit::names_binding(&why.owners, owner),
                        "result does not require this place"
                    );
                    self.would_keep(why, name, old)?;
                }
            }
        }
        Ok(())
    }

    fn stretch(&mut self, x: &str, fact: &crate::steps::words::Stretch) -> Result<()> {
        use crate::steps::words::Stretch::*;
        match fact {
            Parameter(ty) => self.take(format!("{x} is a parameter of type {}", spelled(ty))),
            Full(ty) => {
                self.take(format!("{x} {} ", possession(ty)))?;
                self.noun(ty, false, true)
            }
            Receiving(ty) => {
                self.take(format!("This assignment gives {x} "))?;
                self.noun(ty, false, true)
            }
            Waiting { name, keyword } => self.take(format!(
                "The {keyword} result is waiting for the assignment to {name}"
            )),
            WaitingToStore { pointer, keyword } => self.take(format!(
                "The {keyword} result is waiting for the write through {pointer}"
            )),
            Subject { call, keyword } => {
                self.take(format!("The {keyword} still holds the result of {call}"))
            }
            Building => self.take(format!("The value for {x} is still being built")),
            Empty => self.take(format!("{x} has no value yet")),
            Moved { moves, call } => {
                ensure!(
                    !refill(moves)? && !partial(moves.occurred)?,
                    "qualified loss on a whole stroke"
                );
                self.take(format!("{x} moved"))?;
                if let Some(name) = call {
                    self.take(format!(" into {name}"))?;
                }
                self.dates(&moves.lines)?;
                self.take(". It has no value here")
            }
            Borrow { access, until } => {
                self.take("This ")?;
                self.take(match access.kind {
                    BorrowKind::Shared => "immutable",
                    BorrowKind::Mutable => "mutable",
                    BorrowKind::Reserved => bail!("reservation described as active"),
                })?;
                self.take(" borrow of ")?;
                self.target(x, access.through)?;
                self.take(" ends")?;
                self.dates(until)
            }
            Reserved {
                through,
                call,
                continues,
            } => {
                self.take(format!("{call} reserves a mutable borrow of "))?;
                self.target(x, *through)?;
                if *continues {
                    self.take(". Reads are still allowed until the call starts")
                } else {
                    self.take(format!(". That borrow ends when {call} returns"))
                }
            }
            Conflict(facts) => {
                self.conflicts(facts, false)?;
                self.take(format!(
                    ". A borrow needed to use {x} can’t extend this far"
                ))
            }
            Temporary(row) => self.take(format!("The value in {x} is dropped on L{row}")),
            ForCaller { mutable } => {
                self.take(format!("What {x} points to is borrowed "))?;
                self.take(if *mutable { "mutably" } else { "immutably" })?;
                self.take(" for the caller")
            }
            Returning => self.take(format!("{x} goes out of scope as the function returns")),
        }
    }

    fn sentence(&mut self, claim: &Claim) -> Result<()> {
        use Claim::*;
        match claim {
            AtBreak(line, allowed) => self.line(line, *allowed)?,
            OtherBinding(spelling) => {
                self.take(format!("Here {spelling} means another variable"))?
            }
            Between(name, fact) => self.stretch(name, fact)?,
            Possible(name, fact) => {
                use crate::steps::words::Stretch;
                match fact {
                    Stretch::Moved { moves, .. } => {
                        ensure!(
                            moves.vacant != moves.occurred.arrivals,
                            "whole stroke qualified"
                        );
                        self.take(name)?;
                        self.movement(moves, false)?;
                    }
                    Stretch::ForCaller { mutable } => {
                        self.take(format!("On some paths, what {name} points to is borrowed "))?;
                        self.take(if *mutable { "mutably" } else { "immutably" })?;
                        self.take(" for the caller")?;
                    }
                    Stretch::Empty => self.take(format!("{name} may have no value yet"))?,
                    Stretch::Borrow { access, until } => {
                        self.take("On some paths ")?;
                        self.take(match access.kind {
                            BorrowKind::Shared => "an immutable",
                            BorrowKind::Mutable => "a mutable",
                            _ => bail!("reservation as active loan"),
                        })?;
                        self.take(" borrow of ")?;
                        self.target(name, access.through)?;
                        self.take(" ends")?;
                        self.dates(until)?;
                    }
                    Stretch::Reserved { through, call, .. } => {
                        self.take(format!("{call} may have reserved a mutable borrow of "))?;
                        self.target(name, *through)?;
                    }
                    Stretch::Conflict(facts) => {
                        self.conflicts(facts, false)?;
                        self.take(format!(", so {name} may no longer be usable"))?;
                    }
                    Stretch::Receiving(ty) => {
                        self.take(format!("On some paths this assignment gives {name} "))?;
                        self.noun(ty, false, true)?;
                    }
                    _ => bail!("column changed roles"),
                }
            }
            Function(f) => return self.take(f),
            CallStarts(f) => self.take(format!("The call to {f} starts here"))?,
            IndirectCopy(p, purpose) => {
                let (dest, rest) = match purpose {
                    ReadFor::Transfer(to) => (Some(to), ""),
                    ReadFor::Test => (None, " for this test"),
                    ReadFor::Calculation => (None, " for this calculation"),
                    ReadFor::Unused => (None, " and the copy isn’t kept"),
                    ReadFor::Assignment => (None, " before the assignment"),
                };
                self.copied(p, dest)?;
                self.take(rest)?;
            }
            IndirectWrite(p, t, from) => {
                let drop = drops(t);
                if drop {
                    ensure!(takes(t), "copy with a destructor");
                    self.replacement(p.owner.as_deref())?;
                }
                match from {
                    WriteFrom::Binding(x) | WriteFrom::Value(x) if drop => {
                        self.take(format!("the value from {x} moves"))?;
                    }
                    WriteFrom::Binding(x) => {
                        self.take(x)?;
                        self.take(if takes(t) { " moves" } else { " is copied" })?;
                    }
                    WriteFrom::Call(f) if drop => self.take(format!("the result of {f} moves"))?,
                    WriteFrom::Choice(keyword) => {
                        ensure!(matches!(*keyword, "if" | "match"), "wrong stored choice");
                        self.take(if drop { "the" } else { "The" })?;
                        self.take(format!(" result of the {keyword} expression "))?;
                        self.take(if takes(t) { "moves" } else { "goes" })?;
                    }
                    _ if drop => bail!("wrong supplier of replacement"),
                    WriteFrom::Through(source) => self.copied(source, None)?,
                    WriteFrom::Call(f) if takes(t) => {
                        self.take(f)?;
                        self.take(" moves ")?;
                        self.noun(t, false, false)?;
                    }
                    WriteFrom::Call(f) => self.take(format!("The result of {f} goes"))?,
                    WriteFrom::Calculation => self.take("The result of this calculation goes")?,
                    WriteFrom::Literal => self.take("This value goes")?,
                    WriteFrom::Saved(r) => self.take(format!("The copy read through {r} goes"))?,
                    WriteFrom::Value(x) => self.take(format!("The value from {x} goes"))?,
                }
                self.stored(p)?;
            }
            BorrowForAssignment(x, access, _) => {
                self.take("This assignment ")?;
                self.borrowing(x, *access)?;
            }
            ForAssignment(x, moved) => {
                self.take(x)?;
                self.take(if *moved { " moves out" } else { " is copied" })?;
                self.take(" for this assignment")?;
            }
            Received(source, dest) => {
                self.take(format!("The value from {source} goes into {dest}"))?
            }
            SavedCopy { pointer, owner } => {
                self.take(format!("The copy read through {pointer} goes into {owner}"))?;
            }
            Heading(x, t) => {
                self.take(format!("{x}: {}, which can be ", spelled(t)))?;
                self.take(if takes(t) { "moved" } else { "copied" })?;
                match t {
                    Kind::Value(_)
                    | Kind::Shared(Ground::Str | Ground::Slice(_))
                    | Kind::Mutable(Ground::Str | Ground::Slice(_)) => {}
                    Kind::Shared(base) | Kind::Mutable(base) => {
                        if takes(&Kind::Value(base.clone())) {
                            self.take(". You can’t move the ")?;
                            self.take(ground(base))?;
                            self.take(format!(" out of *{x}"))?;
                        } else {
                            self.take(format!(". *{x} is "))?;
                            self.object(base, false, false)?;
                            self.take(", so reading it makes a copy")?;
                        }
                    }
                }
            }
            Scope(x, line) => {
                self.take(x)?;
                self.take(" comes into scope after the ; on L")?;
                self.take(line.to_string())?;
            }
            Fixed(x) => {
                self.take(x)?;
                self.take(" isn’t mut, so you can’t reassign it or borrow it mutably")?;
            }
            FixedReference(x) => {
                self.take(x)?;
                self.take(
                    " isn’t mut, so you can’t reassign it. The mut in &mut is for writing through ",
                )?;
                self.take(x)?;
            }
            Parameter(x, t @ Kind::Mutable(_)) => {
                self.take("The caller passes ")?;
                self.noun(t, false, false)?;
                self.take(format!(" as {x}"))?;
            }
            Parameter(x, t) => {
                self.take("The caller ")?;
                self.take(if takes(t) { "moves " } else { "copies " })?;
                self.noun(t, false, false)?;
                self.take(format!(" into {x}"))?;
            }
            Empty(x) => self.take(format!("{x} has no value yet"))?,
            Test(x) => self.take(format!("{x} is read here"))?,
            Mention {
                name,
                reference,
                pointer_moves,
            } => {
                self.take(format!("This pattern doesn’t read {name}"))?;
                if *pointer_moves {
                    ensure!(*reference, "moving reference kind");
                    self.take(". Rust still checks the lifetime of the reference")?;
                } else if *reference {
                    self.take(". The reference still has to be valid here")?;
                }
            }
            RightSide(op) | SkipSide(op) => {
                self.take("The right side of ")?;
                self.take(match op {
                    history::Logical::And => "&&",
                    history::Logical::Or => "||",
                })?;
                if matches!(claim, SkipSide(_)) {
                    self.take(" is skipped")?;
                }
            }
            Then => self.take("The if block")?,
            Else => self.take("The else branch")?,
            Skip => self.take("Skip the block")?,
            Arm(index) => {
                ensure!(*index > 0, "zero arm number");
                self.take(format!("Arm {index}"))?;
            }
            Provides { branch, call, ty } => {
                self.take(match branch {
                    BranchName::IfBlock => "The if block supplies ",
                    BranchName::ElseBranch => "The else branch supplies ",
                    BranchName::MatchArm => "This arm supplies ",
                })?;
                if *ty == Kind::STR {
                    self.take("a string literal of type &str")?;
                } else if ty.literal_address() {
                    self.take("an immutable reference to a constant")?;
                    if call.is_some() {
                        self.take(" for the call")?;
                    }
                } else {
                    ensure!(!reference(ty), "expected a value");
                    self.noun(ty, false, false)?;
                }
                if let Some(name) = call {
                    self.take(" to ")?;
                    self.take(name)?;
                }
            }
            TestColumn { call, keyword } => {
                ensure!(matches!(*keyword, "match" | "if let"), "wrong inspection");
                self.take(format!(
                    "The result of {call} is a temporary. The {keyword} tests this value"
                ))?;
            }
            Tested { call, ty, keyword } => {
                ensure!(
                    matches!(*keyword, "match" | "if let") && !reference(ty),
                    "wrong test"
                );
                self.take(format!("{call} returns "))?;
                self.noun(ty, false, false)?;
                self.take(format!(". The {keyword} checks its variant"))?;
            }
            TestEnd(call) => self.take(format!(
                "The temporary holding the result of {call} is dropped here"
            ))?,
            StoreColumn { pointer, keyword } => {
                ensure!(matches!(*keyword, "if" | "match"), "wrong choice for store");
                self.take(format!(
                    "The {keyword} expression finishes before Rust writes through {pointer}"
                ))?;
                self.take(". Its result has a column of its own")?;
            }
            ResultColumn {
                name,
                keyword,
                still,
            } => {
                ensure!(matches!(*keyword, "if" | "match"), "wrong choice");
                self.take(format!("{name} can"))?;
                if *still {
                    self.take(" still")?;
                }
                self.take(format!(
                    " have a value here, so the result of the {keyword} expression has a column of its own"
                ))?;
            }
            OldValue(name, ty) => {
                ensure!(drops(ty), "missing old value");
                self.take(if string(ty) {
                    "The old String"
                } else {
                    "The old value"
                })?;
                self.take(format!(" of {name} is dropped"))?;
            }
            AfterDrop(name) => self.take(format!("Then the result moves into {name}"))?,
            Install {
                name,
                keyword,
                moved,
            } => {
                self.take(format!("The value of the {keyword} expression "))?;
                self.take(if *moved {
                    "moves into "
                } else {
                    "is assigned to "
                })?;
                self.take(name)?;
            }
            MaybeReplaced { name, ty, still } => {
                self.possible_drop(name, ty, *still)?;
                self.take(" first")?;
            }
            ConstantReference(x) => {
                self.take(x)?;
                self.take(" is assigned an immutable reference to a constant")?;
            }
            Assigned(x, t) => {
                self.take(format!("{x} is assigned "))?;
                if matches!(t, Kind::Shared(Ground::Str)) {
                    self.take("an immutable reference to a string literal")?;
                } else {
                    self.noun(t, false, false)?;
                }
            }
            Move(x, to) => {
                self.take(format!("{x} moves"))?;
                self.destination(to)?;
            }
            SameValue(q, r) => {
                self.take(q)?;
                self.take(" and ")?;
                self.take(r)?;
                self.take(" point to the same value")?;
            }
            OutOfBlock {
                source, name, loan, ..
            } => {
                if let Some(access) = loan {
                    ensure!(access.kind == BorrowKind::Mutable, "block access");
                    self.take("Rust borrows ")?;
                    if access.through {
                        self.take("through ")?;
                        self.take(source)?;
                    } else {
                        self.take(source)?;
                        self.take(" mutably")?;
                    }
                    self.take(" for ")?;
                    self.take(name)?;
                } else {
                    self.take(source)?;
                    self.take(" moves out of the block")?;
                }
            }
            FromBlock { name, line } => {
                self.take(name)?;
                self.take(format!(" gets the mutable reference from L{line}"))?;
            }
            SliceRead(x, to) => {
                self.take("A slice of the String that ")?;
                self.take(x)?;
                self.take(" refers to goes")?;
                self.destination(to)?;
            }
            ReturnBorrow(x, access) => {
                self.take("Rust reborrows what ")?;
                self.take(x)?;
                ensure!(access.through, "return without reborrow");
                self.take(" points to and gives the caller this ")?;
                self.take(match access.kind {
                    BorrowKind::Shared => "immutable",
                    BorrowKind::Mutable => "mutable",
                    _ => bail!("reservation without a call"),
                })?;
                self.take(" reference")?;
            }
            FieldBorrow { place, as_slice } => {
                self.take("The caller receives ")?;
                self.take(if *as_slice {
                    "a slice of the String in "
                } else {
                    "an immutable reference to "
                })?;
                self.take(place)?;
            }
            IndexKey(name) => {
                self.take("Rust copies ")?;
                self.take(name)?;
                self.take(" to use as the index")?;
            }
            IndexRead(name) => {
                self.take("Rust borrows through ")?;
                self.take(name)?;
                self.take(" immutably to read the element")?;
            }
            IndexThrough { name, index } => {
                self.take("Rust borrows through ")?;
                self.take(name)?;
                self.take(" immutably for ")?;
                self.take(index)?;
            }
            Bound { name, index, end } => {
                self.take(format!("Rust copies {name} as the "))?;
                self.take(if *end { "end" } else { "start" })?;
                self.take(" of the range in ")?;
                self.take(index)?;
            }
            Copy(x, To::Named(call)) if call.ends_with(']') => {
                self.take(format!("Rust copies {x} as the index in "))?;
                self.take(call)?;
            }
            Copy(x, to) => {
                self.take(format!("{x} is copied"))?;
                self.destination(to)?;
            }
            UnusedCopy(x) => self.take(format!("{x} is copied, but the copy isn’t used"))?,
            UnusedMove(x) => self.take(format!("{x} moves here. Its value isn’t kept"))?,
            UnusedResult(f, t) => {
                ensure!(!drops(t), "unmarked drop");
                self.take(format!("The {} from {f} isn’t kept", spelled(t)))?;
            }
            Result(f, t, to) => self.received(f, t, to)?,
            Return(t) => {
                self.noun(t, true, false)?;
                self.take(" is returned to the caller")?;
            }
            Replaced(x, t) => {
                ensure!(drops(t), "replacement without drop");
                if string(t) {
                    self.take(format!("The String that {x} owned"))?;
                } else {
                    self.take(format!("The old value of {x}"))?;
                }
                self.take(" is dropped here")?;
            }
            Leaves(x, t, why) => {
                self.take(x)?;
                self.leaves(Some(x), t, why)?;
            }
            TemporaryEnd(t, n) => {
                self.take(format!("The temporary {}{}", spelled(t), suffix(*n)))?;
                self.leaves(
                    None,
                    t,
                    if super::contract::drops(t) {
                        &Exit::Dropped
                    } else {
                        &Exit::Plain
                    },
                )?;
            }
            ReferenceResult {
                call,
                brackets,
                to,
                owners,
                alternatives,
                form,
            } => {
                self.receipt(call, *brackets, to, owners, alternatives, form)?;
            }
            Borrow {
                through_return: _,
                slice,
                name,
                owner,
                access,
                weakened,
            } => {
                ensure!(!slice || access.direct_shared(), "invalid slice loan");
                if *weakened {
                    self.subject(owner, access.through)?;
                    self.take(" is borrowed mutably, and ")?;
                    self.take(name)?;
                    self.take(" is an immutable reference to it")?;
                } else {
                    self.take(name)?;
                    self.take(" ")?;
                    self.borrowing(owner, *access)?;
                    if *slice {
                        self.take(" as a string slice")?;
                    }
                }
            }
            CallBorrow {
                result,
                as_slice,
                argument,
                readers,
                separate_end,
                call,
                owner,
                access,
                joined,
                still,
                weakened,
            } => {
                ensure!(*joined || still.is_none(), "missing possible restriction");
                if let Some(n) = argument {
                    ensure!(
                        !matches!(n, CallInput::Number(0))
                            && !*separate_end
                            && !weakened
                            && access.kind == BorrowKind::Shared,
                        "not a direct shared argument"
                    );
                }
                ensure!(
                    !as_slice || access.kind == BorrowKind::Shared || *weakened,
                    "invalid slice operand"
                );
                if readers.is_some() {
                    ensure!(
                        access.kind == BorrowKind::Reserved
                            && !*separate_end
                            && !*weakened
                            && !*joined
                            && still.is_none(),
                        "coexistence requires a distinct reservation"
                    );
                }
                if let Some(c) = result {
                    ensure!(!separate_end && !weakened, "unexpected result loan");
                    self.continuing(
                        c, owner, *access, call, *as_slice, *argument, *joined, *still, readers,
                    )?;
                    return self.take(".");
                }
                self.take(call)?;
                if *weakened {
                    self.take(" receives an immutable reference. ")?;
                    self.subject(owner, access.through)?;
                    self.take(" is borrowed mutably")?;
                    if !separate_end {
                        self.take(format!(" until {call} returns"))?;
                    }
                } else if *separate_end {
                    self.take(" ")?;
                    self.borrowing(owner, *access)?;
                } else if matches!(access.kind, BorrowKind::Reserved) && !joined {
                    self.reservation(owner, *access, call, readers)?;
                } else {
                    self.take(" ")?;
                    self.borrowing(owner, *access)?;
                    if *as_slice {
                        self.take(" as a string slice")?;
                    }
                    self.position(*argument)?;
                    self.take(" until it returns")?;
                    if let Some(place) = still {
                        self.take(". After that, ")?;
                        self.target(owner, place.place == BorrowedPlace::Referent)?;
                        self.take(if partial(place.coverage)? {
                            " may still be borrowed"
                        } else {
                            " is still borrowed"
                        })?;
                    }
                }
            }
            Release {
                owner,
                access,
                why,
                issued,
                still,
                arguments,
            } => self.release(owner, *access, why, issued, *still, arguments)?,
            OneReturn(call) => self.take(format!(
                "{call} has returned. One immutable borrow ends here"
            ))?,
            SelectedEnd(owner) => {
                self.take(format!("This immutable borrow of {owner} ends here"))?
            }
            Survives { how, held, waiting } => {
                let object = *how != Survival::Reason || !held.is_empty();
                ensure!(object || !waiting.is_empty(), "empty survival");
                match how {
                    Survival::Certain { owners, .. } => {
                        ensure!(
                            !owners.is_empty() && owners.iter().all(|g| !g.is_empty()),
                            "no subject"
                        );
                        let mut groups = Vec::new();
                        for group in owners {
                            let mut names = Vec::new();
                            for name in group {
                                names.push(match name {
                                    Some(n) => n.clone(),
                                    None => "a value borrowed from the caller".to_owned(),
                                });
                            }
                            groups.push(names);
                        }
                        match &groups[..] {
                            [both] if both.len() > 1 => {
                                self.list(both)?;
                                self.take(" stay borrowed")?;
                            }
                            _ if groups.iter().any(|g| g.len() > 1) => {
                                self.take("Rust")?;
                                self.requirements(&[], &groups, false)?;
                            }
                            [_] if owners[0] == [None] => {
                                self.take("What it pointed to stays borrowed")?
                            }
                            _ => {
                                self.alternatives(
                                    &groups.into_iter().flatten().collect::<Vec<_>>(),
                                )?;
                                self.take(" stays borrowed")?;
                            }
                        }
                    }
                    Survival::Possible(pointer) => {
                        self.take(pointer)?;
                        self.take(" may have pointed to a value still borrowed")?;
                    }
                    Survival::Reason if object => self.take("Rust may still need that value")?,
                    Survival::Reason => {}
                }
                if !held.is_empty() {
                    if matches!(how, Survival::Certain { used: true, .. }) {
                        self.take(", because ")?;
                        self.list(held)?;
                        self.take(if held.len() == 1 { " is" } else { " are" })?;
                        self.take(" still used")?;
                    } else {
                        self.take(" for ")?;
                        self.list(held)?;
                    }
                }
                for (i, call) in waiting.iter().enumerate() {
                    if object || i != 0 {
                        self.take(". ")?;
                    }
                    self.take(call)?;
                    self.take(if matches!(how, Survival::Certain { .. }) {
                        " still needs"
                    } else {
                        " may still need"
                    })?;
                    self.take(" the reference")?;
                }
            }
            Read(x) => self.take(format!("{x} is read here"))?,
            Contribute {
                from,
                position,
                product,
                assembly,
            } => self.contribution(from, position, product, assembly)?,
            Fresh(x, p) => {
                self.take(format!("{x} now {} ", possession(base(p))))?;
                self.product(p)?;
            }
            ResultType(n, p) => {
                self.take(format!("◇{n} is "))?;
                self.product(p)?;
            }
            Finish { number, ty, to } => self.delivered(*number, ty, to)?,
        }
        if matches!(
            claim,
            Borrow {
                through_return: true,
                ..
            } | OutOfBlock {
                through_return: true,
                ..
            } | BorrowForAssignment(_, _, true)
        ) {
            self.take(". This borrow stays active through the return")?;
        }
        self.take(".")
    }
}

pub(super) fn check(claim: &Claim, text: &str) -> Result<()> {
    let mut input = Reader(text);
    let parsed = input.sentence(claim).and_then(|_| input.done());
    if matches!(claim, Claim::AtBreak(Line::Shadow { .. }, _)) {
        parsed.context("wrong hidden declaration or selected name")
    } else {
        parsed
    }
}

pub(super) fn notice(reason: Notice, names: &[String], text: &str) -> Result<()> {
    let mut input = Reader(text);
    let several = names.len() > 1;
    ensure!(!names.is_empty(), "empty reason");
    input.take(if reason == Notice::InternalError {
        "Not drawn because "
    } else {
        "Not drawn, because "
    })?;
    input.take(match reason {
        Notice::Outside => "RustViz doesn't cover everything used here yet",
        Notice::Impl if several => "each belongs to a trait implementation",
        Notice::Impl => "it belongs to a trait implementation",
        Notice::MutableReceiver if several => "each takes `self` by mutable reference",
        Notice::MutableReceiver => "it takes `self` by mutable reference",
        Notice::Receiver => "this version needs a shared receiver like `&self`",
        Notice::MutableSupplier => {
            "a call returns a reference tied to a borrow through a mutable reference"
        }
        Notice::DropCall if several => "each calls `drop`",
        Notice::DropCall => "it calls `drop`",
        Notice::EarlyReturn => "this version shows `return` only at the end of the function",
        Notice::Loop => "this version doesn’t show loops",
        Notice::Generic => "this version doesn’t show functions with type or const parameters",
        Notice::Destructure => "a `let` statement uses a destructuring pattern",
        Notice::LetChain => "a chain of conditions includes a `let`",
        Notice::IfWildcard => "this version doesn’t show `if let _`",
        Notice::Guard => "a `match` arm has a guard",
        Notice::PatternOr => "a pattern uses `|`",
        Notice::PatternRange => "a pattern uses a range",
        Notice::PatternConstant => "a pattern names a constant",
        Notice::CoveredArm => "earlier patterns already cover a `match` arm",
        Notice::WildSubject => "this version shows a lone `_` arm only when matching a variable",
        Notice::WildValue => {
            "this version shows a lone `_` arm only when the `match` has type `()`"
        }
        Notice::SingleCase => {
            "this version doesn’t show a single `match` arm with a pattern other than `_`"
        }
        Notice::ReceiverChoice => {
            "the expression before the dot in a method call contains an `if` or `match`"
        }
        Notice::IndexChoice => "an `if` or `match` occurs inside the brackets of an index or slice",
        Notice::IndexedChoice => "the expression before the brackets contains an `if` or `match`",
        Notice::FieldChoice => "a field value contains an `if` or `match`",
        Notice::UnitArgument => "an `if` or `match` supplies `()` as an argument",
        Notice::Unreachable => "this version doesn’t show `unreachable!`",
        Notice::TestChoice => "an `if` or `match` occurs inside another test",
        Notice::CalculationChoice => "an `if` or `match` is part of a calculation",
        Notice::AssignmentValue => {
            "a `let` uses an assignment containing an `if` or `match` as its value"
        }
        Notice::IfArgument => "an `if` stands inside an argument",
        Notice::MatchArgument => "a `match` stands inside an argument",
        Notice::IfWithReference => "an `if` supplies an argument to a call that takes a reference",
        Notice::MatchWithReference => {
            "a `match` supplies an argument to a call that takes a reference"
        }
        Notice::PatternBinding => "this version doesn’t show patterns that bind a name",
        Notice::PatternFields => {
            "this version doesn’t show patterns with fields, such as `Some(_)`"
        }
        Notice::MutableBlock => "a block gives a mutable reference",
        Notice::BlockAssignment => "an assignment has a block on the right",
        Notice::Repeated => "this file is used more than once",
        Notice::Substitution => "some characters in this file can’t be shown exactly",
        Notice::DropHint => {
            "RustViz can’t check the tail-expression drop-order lint on this edition"
        }
        Notice::Crowded => "too much happens on one line",
        Notice::TooLong if several => "they’re too long",
        Notice::TooLong => "it’s too long",
        Notice::TooManyBranches if several => "they have too many branches",
        Notice::TooManyBranches => "it has too many branches",
        Notice::PageLimit => "the page would be too large",
        Notice::Unchecked if several => "RustViz couldn’t check them",
        Notice::Unchecked => "RustViz couldn’t check it",
        Notice::InternalError => "of an error in RustViz",
    })?;
    for (i, name) in names.iter().enumerate() {
        input.take(if i == 0 { ": `" } else { ", `" })?;
        input.take(name)?;
        input.take("`")?;
    }
    input.take(".")?;
    input.done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::words::examples::{readable, replaceable};
    use crate::steps::words::{Transfer as Behaviour, Whole};
    use std::rc::Rc;

    #[test]
    fn denying_a_permission_or_a_drop_changes_the_answer() {
        let mutable = replaceable(Line::Lost {
            name: "x".into(),
            line: 12,
        });
        let v = Kind::Value(Ground::Whole(Rc::new(Whole {
            transfer: Behaviour::MoveWithDrop,
            name: "Vec<i32>".into(),
            definitions: vec![],
            invariant: vec![],
        })));
        let unit = Kind::Value(Ground::Unit);
        for (claim, before, after) in [
            (
                mutable.clone(),
                "until you assign it a new value",
                "until the function ends",
            ),
            (mutable, "can’t", "can"),
            (
                Claim::Heading("r".into(), Kind::Mutable(Ground::I32)),
                "*r is an i32, so reading it makes a copy",
                "You can copy an i32 through r",
            ),
            (Claim::Fixed("x".into()), "isn’t mut", "is mut"),
            (Claim::Heading("v".into(), v.clone()), "moved", "copied"),
            (
                readable(Line::Full("v".into(), v.clone())),
                "Vec<i32>",
                "Box<i32>",
            ),
            (Claim::Parameter("v".into(), v.clone()), "moves", "copies"),
            (
                Claim::Replaced("v".into(), v.clone()),
                "is dropped",
                "is kept",
            ),
            (
                Claim::Leaves("v".into(), v.clone(), Exit::Moved(3)),
                "L3",
                "L2",
            ),
            (Claim::TemporaryEnd(v, 2), "₂", "₃"),
            (
                Claim::Assigned("x".into(), unit.clone()),
                "a unit value",
                "a bool",
            ),
            (Claim::Return(unit), "is returned", "is dropped"),
            (
                replaceable(Line::Invalid {
                    carried: false,
                    via: None,
                    through: false,
                    name: "r".into(),
                    owner: "x".into(),
                    cause: Change::End,
                    line: 2,
                    hidden: None,
                }),
                "can’t",
                "can",
            ),
            (
                readable(Line::Reference(
                    "r".into(),
                    Referent::External(Ground::String, "p".into()),
                )),
                "a String",
                "a unit value",
            ),
            (
                Claim::Copy("x".into(), To::Named("y".into())),
                "x is copied into y",
                "y is copied into x",
            ),
            (
                Claim::FixedReference("pen".into()),
                "The mut in &mut is for writing through pen",
                "You can still change what it points to",
            ),
            (
                replaceable(Line::Borrowed {
                    elements: vec![],
                    via: None,
                    restrictions: vec![Restriction::by(
                        Borrowing {
                            through: true,
                            kind: BorrowKind::Mutable,
                        },
                        vec!["q".into()],
                    )],
                    owner: "pen".into(),
                    several: false,
                    until: vec![8],
                    hidden: None,
                }),
                "you can’t move it",
                "you can move it",
            ),
            (
                readable(Line::Borrowed {
                    elements: vec![],
                    via: None,
                    restrictions: vec![Restriction::by(
                        Borrowing::SHARED,
                        vec!["r".into(), "r2".into(), "r3".into()],
                    )],
                    owner: "x".into(),
                    several: true,
                    until: vec![4],
                    hidden: None,
                }),
                "r, r2",
                "r2, r",
            ),
        ] {
            let text = claim.say();
            check(&claim, &text).unwrap();
            assert!(text.contains(before));
            assert!(
                check(&claim, &text.replace(before, after)).is_err(),
                "{text}"
            );
            assert!(check(&claim, &format!("{text} More.")).is_err());
        }
    }
}
