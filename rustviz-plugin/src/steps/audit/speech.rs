//! Read the text a student sees against one obligation. Consume each
//! phrase in order, including every article, negative, date and final
//! stop. Only the fact vocabulary is common with the writer.
use super::*;
use crate::steps::answer::Permissions;
use crate::steps::words::{
    Alternative, Assembly, BorrowDate, BorrowKind, BorrowedPlace, Borrowing, BranchName, CallInput,
    CallInputs, Change, Continuation, Coverage, Delivery, EndCause, Exit, FieldLimit, Ground,
    Hidden, Join, KeptBy, Line, Movement, Need, NextValue, Pointee, Product, ReadFor, Receipt,
    Referent, Remaining, Restriction, ResultForm, Supply, Survival, To, WriteFrom,
};

#[derive(Clone, Copy)]
enum FieldsClause {
    Kept,
    AtExit,
    BeforeWrite,
}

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
        Product::EmptyVector(t) | Product::Plain(t) | Product::Variant(t, _) => t,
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
    for head in ["Option<", "Vec<", "Box<", "Result<"] {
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

    fn product(&mut self, p: &Product) -> Result<()> {
        match p {
            Product::EmptyVector(t) => {
                self.take("an empty ")?;
                self.take(spelled(t))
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

    fn remaining(&mut self, owner: &str, rest: &Remaining) -> Result<()> {
        let Some((_, head)) = rest.0.first() else {
            bail!("no continuing borrow")
        };
        let mut distinct = BTreeSet::new();
        let mut group = Vec::new();
        let mut terms = rest.0.iter().peekable();
        while let Some((place, support)) = terms.next() {
            let name = match place {
                BorrowedPlace::Named(name) => name.clone(),
                BorrowedPlace::Binding => owner.to_owned(),
                BorrowedPlace::Referent => format!("what {owner} points to"),
            };
            ensure!(
                head.arrivals == support.arrivals
                    && !name.is_empty()
                    && distinct.insert(name.clone()),
                "repeated or unnamed restriction"
            );
            group.push(name);
            if terms.peek().is_some_and(|(_, c)| c == support) {
                continue;
            }
            self.list(&group)?;
            self.take(if partial(*support)? {
                " may still be borrowed"
            } else if group.len() > 1 {
                " are still borrowed"
            } else {
                " is still borrowed"
            })?;
            if terms.peek().is_some() {
                self.take(", and ")?;
            }
            group.clear();
        }
        Ok(())
    }

    fn release(
        &mut self,
        owner: &str,
        access: Borrowing,
        why: &EndCause,
        issued: &[usize],
        still: &Option<Remaining>,
        arguments: &Option<CallInputs>,
    ) -> Result<()> {
        if arguments.is_some() {
            ensure!(
                matches!(why, EndCause::Call(_) | EndCause::Unused(_))
                    && access.kind == BorrowKind::Shared,
                "unrelated argument"
            );
        }
        if access.kind == BorrowKind::Reserved {
            ensure!(
                issued.is_empty()
                    && still.as_ref().is_none_or(|r| r
                        .0
                        .iter()
                        .all(|(p, _)| matches!(p, BorrowedPlace::Named(_)))),
                "outstanding activation"
            );
            let EndCause::Call(name) = why else {
                bail!("reservation without call")
            };
            self.take(name)?;
            self.take(" borrows ")?;
            self.target(owner, access.through)?;
            if let Some(rest) = still {
                self.take(" mutably until it returns. After that, ")?;
                return self.remaining(owner, rest);
            }
            self.take(" mutably for the call. That borrow ends when ")?;
            self.take(name)?;
            return self.take(" returns");
        }
        match why {
            EndCause::AfterCopy => self.take("Rust has copied the element, so ")?,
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
                self.take(if access.kind == BorrowKind::Mutable {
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
            EndCause::Lifetime | EndCause::Test => {}
        }
        self.end(
            owner,
            access,
            still,
            issued,
            arguments,
            matches!(why, EndCause::Lifetime | EndCause::Test),
        )
    }

    fn end(
        &mut self,
        owner: &str,
        access: Borrowing,
        still: &Option<Remaining>,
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
            self.remaining(owner, place)?;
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
        } else {
            self.take(owner)
        }
    }

    fn restriction(&mut self, x: &str, r: &Restriction) -> Result<()> {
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
                    matches!(k.by, KeptBy::Name(_)),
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
        if through || allowed.through().is_some() {
            ensure!(
                allowed
                    .through()
                    .is_some_and(|p| p.read == !exclusive && !p.write),
                "wrong permission through pointer"
            );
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
        self.enumerate(names, " and")
    }

    fn alternatives(&mut self, names: &[String]) -> Result<()> {
        self.enumerate(names, " or")
    }

    fn enumerate(&mut self, names: &[String], word: &str) -> Result<()> {
        ensure!(!names.is_empty(), "missing holder");
        for (index, name) in names.iter().enumerate() {
            if index > 0 {
                if names.len() > 2 {
                    self.take(",")?;
                }
                if index + 1 == names.len() {
                    self.take(word)?;
                }
                self.take(" ")?;
            }
            self.take(name)?;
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
            Referent::Projected { base, field, input } => {
                self.take(field)?;
                self.take(" of what ")?;
                self.take(base)?;
                self.take(if *input {
                    " pointed to on entry"
                } else {
                    " returns a reference to"
                })?;
            }
            Referent::Literal => self.take("a string literal")?,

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
    fn projected(&mut self, p: &Pointee, field: &str) -> Result<()> {
        self.take(field)?;
        if let Some(owner) = &p.owner {
            self.take(format!(" ({owner})"))?;
        }
        Ok(())
    }
    fn copied(&mut self, p: &Pointee, transfer: Option<&To>) -> Result<()> {
        if let Some(field) = &p.field {
            self.projected(p, field)?;
        } else if let Some(x) = &p.owner {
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
        if p.field.is_none() && p.owner.is_some() {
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
        if let Some(field) = &p.field {
            self.projected(p, field)?;
        } else if let Some(x) = &p.owner {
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
        position: Option<&str>,
        product: &Product,
        assembly: &Assembly,
    ) -> Result<()> {
        match from {
            Supply::Through(p) => self.copied(p, None)?,
            Supply::Move(x) => self.take(format!("{x} moves"))?,
            Supply::Copy(x) => self.take(format!("{x} is copied"))?,
            Supply::Call(f, t) => self.take(format!("The result of {f} {}", verb(t)))?,
            Supply::Calculation => self.take("The result of this calculation goes")?,
            Supply::Block => self.take("The result of this block goes")?,
            Supply::Unit => self.take("The unit value () goes")?,
            Supply::Built(n, t) => self.take(format!("◇{n} is complete. It {}", verb(t)))?,
        }
        self.take(" into ")?;
        match assembly {
            Assembly::Binding(name) => self.take(name)?,
            Assembly::Number(n) => {
                self.take(format!("◇{n}, a new "))?;
                self.take(spelled(base(product)))?;
            }
        }
        self.take(" (")?;
        if let Some(position) = position {
            self.take(position)?;
            if let (Assembly::Binding(_), Product::Variant(_, v)) = (assembly, product) {
                self.take(format!(" of {v}"))?;
            }
        } else {
            let Product::Variant(_, variant) = product else {
                bail!("missing field")
            };
            self.take(variant)?;
        }
        self.take(")")
    }

    fn bills(&mut self, b: &crate::steps::words::Disposals) -> Result<()> {
        ensure!(!b.lists.is_empty(), "no destruction");
        let possible = b.empty != 0;
        let n = b.lists.len();
        let repeat = n > 1 && !b.lists.iter().all(|(row, _)| row.len() == 1);
        if possible {
            if n == 2 {
                self.take("Either ")?;
            }
        } else {
            self.take("Rust ")?;
            if !repeat {
                self.take("drops ")?;
            }
            if n == 2 {
                self.take("either ")?;
            }
        }
        for (i, (row, ways)) in b.lists.iter().enumerate() {
            ensure!(!row.is_empty() && *ways != 0, "empty private charge");
            if i != 0 {
                if n > 2 {
                    self.take(",")?;
                }
                if i + 1 == n {
                    self.take(" or")?;
                }
                self.take(" ")?;
            }
            if repeat && !possible {
                self.take("drops ")?;
            }
            for (j, member) in row.iter().enumerate() {
                if j != 0 {
                    self.take(" and then ")?;
                }
                if i == 0
                    && j == 0
                    && possible
                    && n != 2
                    && member.starts_with("the whole value of ")
                {
                    self.take("T")?;
                    self.take(&member[1..])?;
                } else {
                    self.take(member)?;
                }
            }
            if repeat && possible {
                self.take(" may be dropped here")?;
            }
        }
        if !possible {
            self.take(" here")?;
        } else if !repeat {
            self.take(" may be dropped here")?;
        }
        Ok(())
    }

    fn fields(&mut self, fields: &crate::steps::words::Fields, clause: FieldsClause) -> Result<()> {
        let drop = !matches!(clause, FieldsClause::Kept);
        let old = matches!(clause, FieldsClause::BeforeWrite);
        let mut rest = fields.names.as_slice();
        let all = fields.arrivals;
        ensure!(!rest.is_empty() && all != 0, "empty account of fields");
        for (_, support) in rest {
            ensure!(*support != 0 && *support & !all == 0, "unearned field");
        }
        if let [(a, x), (b, y)] = rest {
            if drop && *x == (all ^ y) {
                self.take("Either ")?;
                if old {
                    self.take("the old value of ")?;
                }
                self.take(a)?;
                self.take(" or ")?;
                if old {
                    self.take("the old value of ")?;
                }
                self.take(b)?;
                return self.take(" is dropped here");
            }
        }
        while !rest.is_empty() {
            let on = rest[0].1;
            let count = rest.iter().take_while(|(_, bits)| *bits == on).count();
            let names = rest[..count]
                .iter()
                .map(|p| p.0.clone())
                .collect::<Vec<_>>();
            if drop && on == all {
                self.drop_fields(&names, "here", old)?;
            } else {
                self.field_names(&names, old)?;
                if drop {
                    self.take(" may be dropped here")?;
                } else {
                    self.take(if on != all {
                        " may have"
                    } else if count == 1 {
                        " has"
                    } else {
                        " have"
                    })?;
                    self.take(if count == 1 { " a value" } else { " values" })?;
                }
            }
            rest = &rest[count..];
            if !rest.is_empty() {
                self.take(". ")?;
            }
        }
        Ok(())
    }

    fn field_names(&mut self, fields: &[String], old: bool) -> Result<()> {
        ensure!(!fields.is_empty(), "missing field");
        if old {
            self.take("The old value")?;
            if fields.len() > 1 {
                self.take("s")?;
            }
            self.take(" of ")?;
        }
        self.list(fields)
    }
    fn drop_fields(&mut self, fields: &[String], when: &str, old: bool) -> Result<()> {
        self.field_names(fields, old)?;
        self.take(if fields.len() == 1 {
            " is dropped "
        } else {
            " are dropped "
        })?;
        self.take(when)?;
        if fields.len() > 1 {
            self.take(", in that order")?;
        }
        Ok(())
    }

    fn delivered(&mut self, n: usize, t: &Kind, to: &Delivery) -> Result<()> {
        match to {
            Delivery::Through(p) if drops(t) => {
                self.replacement(p.field.as_deref().or(p.owner.as_deref()))?
            }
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
            Delivery::ReplaceParts(x, names) => {
                ensure!(drops(t), "partial replacement without glue");
                self.take(format!(" moves into {x}. "))?;
                return self.drop_fields(names, "first", true);
            }
            Delivery::Replace(x) => return self.take(format!(" moves into {x}")),
            Delivery::Inspected => return self.take(" is complete. Its value is read here"),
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
            Change::Move(_) => self.take(" moved")?,
            Change::Assignment(_) => self.take(if possible {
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
            Change::Borrow(_) | Change::Activation { .. } | Change::Reservation(_) => {
                self.take(if possible {
                    " been borrowed mutably"
                } else if plural {
                    " were borrowed mutably"
                } else {
                    " was borrowed mutably"
                })?;
                if let Change::Activation {
                    call: Some(name), ..
                } = cause
                {
                    self.take(" once ")?;
                    self.take(name)?;
                    self.take("’s arguments were ready,")?;
                }
            }
            Change::SharedBorrow(_)
            | Change::Formatting(_)
            | Change::Read(_)
            | Change::Update(_) => {
                self.take(if possible {
                    " been"
                } else if plural {
                    " were"
                } else {
                    " was"
                })?;
                self.take(match cause {
                    Change::SharedBorrow(_) => " borrowed immutably",
                    Change::Formatting(_) => " borrowed immutably by the call that ended",
                    Change::Read(_) => " read",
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
            Exit::Cases(b) => {
                if b.lists.is_empty() {
                    return Ok(());
                }
                ensure!(drops(t), "unexpected variant drop");
                self.take(". ")?;
                self.bills(b)
            }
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
            Exit::Fields { list, drop } => {
                ensure!(takes(t) && (!drop || drops(t)), "unearned field drop");
                if *drop || !list.names.is_empty() {
                    self.take(". ")?;
                    self.fields(
                        list,
                        if *drop {
                            FieldsClause::AtExit
                        } else {
                            FieldsClause::Kept
                        },
                    )?;
                }
                if !drop {
                    self.take(". No remaining field needs a drop")?;
                }
                Ok(())
            }
            Exit::Parts { left, drops: due } => {
                ensure!(takes(t), "incomplete Copy value");
                self.take(". ")?;
                if !due.is_empty() {
                    ensure!(
                        drops(t) && due.iter().all(|k| left.contains(k)),
                        "wrong field destruction"
                    );
                    return self.drop_fields(due, "here", false);
                }
                if left.is_empty() {
                    return self.take("All its fields have moved");
                }
                self.list(left)?;
                self.take(if left.len() == 1 {
                    " needs no drop"
                } else {
                    " need no drop"
                })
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
        if let Receipt::Element(name) = to {
            ensure!(
                brackets && call.ends_with(']') && matches!(form, ResultForm::Original),
                "unexpected element reference"
            );
            self.take("Rust copies the value of ")?;
            self.take(call)?;
            self.take(" into ")?;
            return self.take(name);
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
                    Receipt::Element(_) | Receipt::Unused => {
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
                    Receipt::Unused | Receipt::Element(_) => bail!("unexpected conversion"),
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
                    Receipt::Element(_) => unreachable!(),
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
                    Receipt::Binding(_) | Receipt::Element(_) => unreachable!(),
                }
            }
        }
        if !owners.is_empty() || !alternatives.is_empty() {
            match to {
                Receipt::Unused | Receipt::Element(_) => return Ok(()),
                Receipt::Caller => {
                    ensure!(
                        owners.len() == 1 && alternatives.is_empty(),
                        "expected one returned loan"
                    );
                    self.take(". Using it")?;
                }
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
            BorrowDate::Return => bail!("unexpected return date"),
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

    fn continuing(
        &mut self,
        c: &Continuation,
        owner: &str,
        access: Borrowing,
        call: &str,
        slice: bool,
        argument: Option<CallInput>,
        joined: bool,
        still: &Option<Remaining>,
    ) -> Result<()> {
        if matches!(c.to, Receipt::Caller) || c.until == BorrowDate::Return {
            ensure!(
                matches!(c.to, Receipt::Caller)
                    && c.until == BorrowDate::Return
                    && access.through
                    && access.kind == BorrowKind::Shared
                    && !joined
                    && still.is_none()
                    && !c.slice_result,
                "wrong receiver for returned loan"
            );
        }
        if call.ends_with(']') {
            ensure!(
                !joined
                    && argument.is_none()
                    && !slice
                    && (!c.slice_result
                        || matches!(c.to, Receipt::Binding(_) | Receipt::Argument(_)))
                    && still.is_none()
                    && access.kind == BorrowKind::Shared
                    && call.strip_prefix(owner).is_some_and(|s| s.starts_with('[')),
                "unexpected loan for index"
            );
            match &c.to {
                Receipt::Binding(x) if !c.slice_result => self.take(format!("{x} borrows "))?,
                Receipt::Binding(_)
                | Receipt::Element(_)
                | Receipt::Argument(_)
                | Receipt::Unused
                | Receipt::Caller => self.take("Rust borrows ")?,
            }
            self.target(owner, access.through)?;
            self.take(" immutably")?;
            if let Receipt::Element(x) = &c.to {
                let BorrowDate::End(n) = c.until else {
                    bail!("delayed element copy")
                };
                self.take(" until it copies ")?;
                self.take(call)?;
                return self.take(format!(" into {x} on L{n}"));
            }
            if matches!(c.to, Receipt::Unused) {
                return self.take(format!(" for {call}. The reference isn’t used"));
            }
            if c.slice_result {
                let (Receipt::Binding(x) | Receipt::Argument(x)) = &c.to else {
                    bail!("missing recipient of the slice")
                };
                self.take(format!(" to take a slice of {call} for {x}"))?;
            } else {
                self.take(" through ")?;
                self.take(call)?;
                if let Receipt::Argument(f) = &c.to {
                    self.take(format!(" for {f}"))?;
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
            Receipt::Binding(x) | Receipt::Argument(x) => {
                ensure!(!joined && still.is_none(), "borrow still required");
                self.subject(owner, access.through)?;
                if access.kind == BorrowKind::Mutable {
                    ensure!(
                        !slice && !c.slice_result && matches!(c.to, Receipt::Binding(_)),
                        "unexpected mutable result use"
                    );
                    self.take(format!(
                        " is borrowed mutably by {call}. Its result goes to "
                    ))?;
                    self.take(x)?;
                    return self.borrow_date(c.until);
                }
                self.take(" is borrowed immutably")?;
                if slice {
                    self.take(" as a string slice")?;
                }
                self.take(format!(" by {call}"))?;
                self.position(argument)?;
                self.take(". ")?;
                if c.slice_result {
                    self.take("Rust takes a slice through the returned reference. That slice")?;
                } else {
                    self.take("Its result")?;
                }
                self.take(if matches!(&c.to, Receipt::Binding(_)) {
                    " goes to "
                } else {
                    " is passed to "
                })?;
                self.take(x)?;
                if let BorrowDate::Reassigned { assignment } = c.until {
                    ensure!(access.through, "replacement of a direct owner");
                    return self.take(format!(". From the assignment on L{assignment}, this borrow no longer restricts {owner}"));
                }
                self.borrow_date(c.until)?;
                self.take(". While it’s borrowed, you can only read ")?;
                self.target(owner, access.through)?;
                self.take(" or borrow it immutably")
            }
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

    fn record(&mut self, r: &crate::steps::words::RecordLine, allowed: Permissions) -> Result<()> {
        let mut start = true;
        let mut sentence = |input: &mut Self, prefix: &str| {
            if !start {
                input.take(". ")?;
            }
            start = false;
            input.take(prefix)
        };
        if let Some((a, b)) = &r.hidden {
            sentence(self, "Here ")?;
            self.take(format!("{a} means {b}"))?;
        }
        for (place, when) in &r.missing {
            sentence(self, place)?;
            self.take(format!(" moved on L{when}"))?;
        }
        if !r.missing.is_empty() || !r.readable.is_empty() {
            sentence(self, "You can’t use ")?;
            if allowed.through().is_some() {
                self.take("*")?;
            }
            self.take(&r.name)?;
            self.take(" as a whole")?;
        }
        if !r.readable.is_empty() {
            sentence(self, "You can still read ")?;
            self.list(&r.readable)?;
        }
        for l in &r.loans {
            sentence(self, "")?;
            if l.access.kind == BorrowKind::Reserved {
                self.list(&l.holders)?;
                self.take(" has reserved a mutable borrow of ")?;
                self.target(&l.place, l.access.through)?;
            } else {
                if l.access.through {
                    self.take("What ")?;
                    self.take(&l.place)?;
                    self.take(" points to")?;
                } else {
                    self.take(&l.place)?;
                }
                self.take(if l.access.kind == BorrowKind::Shared && l.indirect {
                    " is still borrowed immutably through "
                } else if l.access.kind == BorrowKind::Shared {
                    " is borrowed immutably by "
                } else if l.indirect || l.holders.len() > 1 {
                    " is still borrowed mutably through "
                } else {
                    " is borrowed mutably by "
                })?;
                self.list(&l.holders)?;
            }
            self.take(format!(". This borrow ends on L{}", l.until))?;
        }
        if r.hidden.is_none() && r.missing.is_empty() && r.readable.is_empty() {
            let caller = r.loans.iter().find(|l| {
                l.place == r.name && !l.access.through && l.access.kind == BorrowKind::Reserved
            });
            if let Some(loan) = caller.filter(|_| allowed.read()) {
                ensure!(loan.holders.len() == 1, "reservation without one caller");
                sentence(self, "Until ")?;
                self.take(&loan.holders[0])?;
                self.take(" begins, you can only read ")?;
                self.take(&r.name)?;
                self.take(" or borrow it immutably")?;
            } else if let Some(through) = allowed.through().filter(|t| t.read) {
                ensure!(!through.write, "false exclusive restriction");
                sentence(self, "You can read through ")?;
                self.take(&r.name)?;
                self.take(", but you can’t assign to *")?;
                self.take(&r.name)?;
                self.take(" here")?;
            } else if allowed.read() {
                sentence(self, "You can read ")?;
                self.take(&r.name)?;
                self.take(", but you can’t borrow it mutably here")?;
            } else {
                sentence(self, "You can’t use ")?;
                self.take(&r.name)?;
                self.take(" here")?;
            }
        }
        if !r.movable.is_empty() {
            sentence(self, "You can also move ")?;
            self.list(&r.movable)?;
        }
        if !r.refill.is_empty() {
            sentence(self, "You can assign to ")?;
            self.list(&r.refill)?;
        }
        if allowed.offers_assignment() {
            sentence(self, "You can give ")?;
            self.take(&r.name)?;
            self.take(" a new value")?;
        }
        ensure!(!start, "empty place explanation");
        Ok(())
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
            Record(r) => self.record(r, allowed)?,
            MissingRoot {
                field,
                owner,
                moved,
                hidden,
            } => {
                self.take(owner)?;
                if let Some(row) = moved {
                    self.take(format!(" moved on L{row}"))?;
                } else {
                    self.take(" has no value yet")?;
                }
                self.take(", so you can’t use ")?;
                self.take(field)?;
                if let Some((old, here)) = hidden {
                    self.take(format!(". Here {old} means {here}"))?;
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
                    !mutable || !matches!(referent, Referent::Literal),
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
                    _ => bail!("unexpected reference supplier"),
                }
                if mutable {
                    self.take(format!(". You can read or write through {x}"))?;
                }
            }
            Borrowed {
                restrictions,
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
                self.take(" ends")?;
                self.dates(until)?;
                if hidden.is_none() {
                    self.permission(owner, restrictions, allowed)?;
                }
            }
            Invalid {
                via,
                name,
                owner,
                through,
                cause,
                line,
                hidden,
            } => {
                if let (
                    false,
                    Change::Activation {
                        call: Some(method),
                        field: None,
                    },
                ) = (*through, cause)
                {
                    self.take(method)?;
                    self.take(" borrowed ")?;
                    self.take(owner)?;
                    self.take(" mutably once its arguments were ready, on L")?;
                    self.take(line.to_string())?;
                } else {
                    if let Some(field) = cause.field() {
                        self.take(crate::steps::audit::part(owner, field))?;
                    } else {
                        self.subject(owner, *through)?;
                    }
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
                    // The input can be a field and the conflict on the
                    // enclosing place, or vice versa. Statements checks
                    // membership against the issue that was crossed.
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
            Receiving { ty, pattern } => {
                self.take(if *pattern {
                    "This pattern"
                } else {
                    "This assignment"
                })?;
                self.take(format!(" gives {x} "))?;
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
            Partial => self.take(format!("{x} is partially moved")),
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
            Reserved { through, call } => {
                self.take(format!("{call} reserves a mutable borrow of "))?;
                self.target(x, *through)?;
                self.take(format!(". That borrow ends when {call} returns"))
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
                    Stretch::Partial => self.take(format!("{name} may be partially moved"))?,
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
                    Stretch::Reserved { through, call } => {
                        self.take(format!("{call} may have reserved a mutable borrow of "))?;
                        self.target(name, *through)?;
                    }
                    Stretch::Conflict(facts) => {
                        self.conflicts(facts, false)?;
                        self.take(format!(", so {name} may no longer be usable"))?;
                    }
                    Stretch::Receiving { ty, pattern } => {
                        self.take("On some paths this ")?;
                        self.take(if *pattern { "pattern" } else { "assignment" })?;
                        self.take(format!(" gives {name} "))?;
                        self.noun(ty, false, true)?;
                    }
                    _ => bail!("column changed roles"),
                }
            }
            Function(f) => return self.take(f),
            IndirectRead(p, ReadFor::Discriminant) => {
                ensure!(p.field.is_none(), "projected tag");
                if let Some(owner) = &p.owner {
                    ensure!(p.alternatives.is_empty(), "ambiguous tag subject");
                    self.take(owner)?;
                    self.take(" is read through ")?;
                    self.take(&p.pointer)?;
                } else {
                    self.take("What ")?;
                    self.take(&p.pointer)?;
                    self.take(" points to")?;
                    self.targets(p)?;
                    self.take(" is read")?;
                }
                self.take(" here")?;
            }
            IndirectRead(p, purpose) => {
                let (dest, rest) = match purpose {
                    ReadFor::Discriminant => unreachable!(),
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
                    self.replacement(p.field.as_deref().or(p.owner.as_deref()))?;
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
            BorrowForAssignment(x, access) => {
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
            ProtectedField(x, t, owner) => {
                ensure!(takes(t), "protected field actually copies");
                self.take(format!("{x}: {}", spelled(t)))?;
                self.take(". You can’t move it out because the type of ")?;
                self.take(owner)?;
                self.take(" implements Drop")?;
            }
            ReferencedField(x, t, owner) => {
                ensure!(takes(t), "reference field actually copies");
                self.take(format!("{x}: {}", spelled(t)))?;
                self.take(". You can’t move it out through ")?;
                self.take(owner)?;
            }
            SubjectHeading(x, t) => {
                ensure!(drops(t), "untested temporary");
                self.take(x)?;
                self.take(" is a temporary of type ")?;
                self.take(spelled(t))?;
            }
            SubjectCall(f, t, read) => {
                ensure!(!reference(t), "reference as owned result");
                self.take(f)?;
                self.take(" returns ")?;
                self.noun(t, false, false)?;
                if *read {
                    self.take(". The result is read here")?;
                }
            }
            Heading(x, t) => {
                self.take(format!("{x}: {}, which can be ", spelled(t)))?;
                self.take(if takes(t) { "moved" } else { "copied" })?;
                match t {
                    Kind::Value(_) | Kind::Shared(Ground::Str) | Kind::Mutable(Ground::Str) => {}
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
            SharedField(owner, place) => {
                self.take(owner)?;
                self.take(" is an immutable reference, so you can’t assign to ")?;
                self.take(place)?;
                self.take(" or borrow it mutably")?;
            }
            FixedField(owner, place) => {
                self.take(owner)?;
                self.take(" isn’t mut, so you can’t assign to ")?;
                self.take(place)?;
                self.take(" or borrow it mutably")?;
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
            Then => self.take("The if block")?,
            Else => self.take("The else branch")?,
            Skip => self.take("Skip the block")?,
            Arm(index) => {
                ensure!(*index > 0, "zero arm number");
                self.take(format!("Arm {index}"))?;
            }
            BothBounds(index) => {
                if let Some(i) = index {
                    ensure!(*i > 0, "missing range arm");
                    self.take(format!("Arm {i}"))?;
                } else {
                    self.take("The if block")?;
                }
                self.take(". Rust checks both bounds, lower first")?;
            }
            JointTest(index, members) => {
                ensure!(
                    members.len() >= 2
                        && members.contains(index)
                        && members[0] > 0
                        && members.windows(2).all(|p| p[0] < p[1]),
                    "wrong test group"
                );
                self.take(format!("Arm {index}. Rust tests arms "))?;
                self.list(&members.iter().map(|i| i.to_string()).collect::<Vec<_>>())?;
                self.take(" together")?;
            }
            Provides { branch, call, ty } => {
                self.take(match branch {
                    BranchName::IfBlock => "The if block supplies ",
                    BranchName::ElseBranch => "The else branch supplies ",
                    BranchName::MatchArm => "This arm supplies ",
                })?;
                if *ty == Kind::STR && call.is_some() {
                    self.take("a string literal of type &str")?;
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
            FieldColumn { name, keyword } => {
                ensure!(
                    matches!(*keyword, "if" | "match"),
                    "wrong choice for a field"
                );
                self.take(format!(
                    "The {keyword} expression finishes before Rust assigns to {name}"
                ))?;
                self.take(". Its result has a column of its own")?;
            }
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
            OutOfBlock { source, name, loan } => {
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
            ReturnBorrow(x) => {
                self.take("Rust reborrows what ")?;
                self.take(x)?;
                self.take(" points to and gives the caller this mutable reference")?;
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
            Remainder(owner, items) => {
                if items.is_empty() {
                    self.take("No fields remain in ")?;
                } else {
                    self.list(items)?;
                    self.take(if items.len() == 1 {
                        " stays in "
                    } else {
                        " stay in "
                    })?;
                }
                self.take(owner)?;
            }
            AfterAssignment(items) => {
                ensure!(!items.is_empty(), "field assignment left no destination");
                self.take("After the assignment, only ")?;
                self.list(items)?;
                self.take(if items.len() == 1 {
                    " has a value"
                } else {
                    " have values"
                })?;
            }
            Restored(owner) => self.take(format!(
                "After the assignment, {owner} has all its fields again"
            ))?,
            ReplacedParts(items) => self.drop_fields(items, "here", true)?,
            Balance(list) => self.fields(list, FieldsClause::Kept)?,
            OldParts(list) => self.fields(list, FieldsClause::BeforeWrite)?,
            OldCases(list) => self.bills(list)?,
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
                self.leaves(None, t, &Exit::Dropped)?;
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
                field,
                readers,
                closes,
                call,
                owner,
                access,
                joined,
                still,
                weakened,
            } => {
                if field.is_some() {
                    ensure!(
                        !access.through
                            && (*joined || still.is_none())
                            && (!closes || (!joined && access.kind != BorrowKind::Reserved))
                            && (!weakened || access.kind == BorrowKind::Mutable)
                            && still.as_ref().is_none_or(|r| r
                                .0
                                .iter()
                                .all(|(p, _)| matches!(p, BorrowedPlace::Named(_)))),
                        "unproved field duration or subject"
                    );
                }
                use crate::steps::words::Readers;
                ensure!(*joined || still.is_none(), "missing possible restriction");
                if let Some(n) = argument {
                    ensure!(
                        !matches!(n, CallInput::Number(0))
                            && !closes
                            && !weakened
                            && access.kind == BorrowKind::Shared,
                        "not a direct shared argument"
                    );
                }
                ensure!(
                    !as_slice || access.kind == BorrowKind::Shared,
                    "invalid slice operand"
                );
                if let Some(c) = result {
                    ensure!(
                        (!access.through || access.kind == BorrowKind::Shared)
                            && access.kind != BorrowKind::Reserved
                            && !closes
                            && !weakened
                            && readers.is_none(),
                        "unexpected result loan"
                    );
                    self.continuing(
                        c,
                        field.as_deref().unwrap_or(owner),
                        *access,
                        call,
                        *as_slice,
                        *argument,
                        *joined,
                        still,
                    )?;
                    return self.take(".");
                }
                if readers.is_some() {
                    ensure!(
                        access.kind == BorrowKind::Reserved
                            && !*closes
                            && !*weakened
                            && !*joined
                            && still.is_none(),
                        "coexistence requires a distinct reservation"
                    );
                }
                let target = field.as_deref().unwrap_or(owner);
                self.take(call)?;
                if *weakened {
                    self.take(" receives an immutable reference. ")?;
                    self.subject(target, access.through)?;
                    self.take(" is borrowed mutably")?;
                    if !closes {
                        self.take(format!(" until {call} returns"))?;
                    }
                } else if *closes {
                    self.take(" ")?;
                    self.borrowing(target, *access)?;
                } else if matches!(access.kind, BorrowKind::Reserved) && !joined {
                    self.take(" reserves a mutable borrow of ")?;
                    self.target(target, access.through)?;
                    ensure!(still.is_none(), "reservation after return");
                    if let Some(Readers::Varying { terms }) = readers {
                        let mut names = BTreeSet::new();
                        ensure!(!terms.is_empty(), "empty reservation terms");
                        for (cover, what, who) in terms {
                            ensure!(
                                names.insert((what, who)) && terms[0].0.arrivals == cover.arrivals,
                                "inconsistent reservation claims"
                            );
                            self.take(if partial(*cover)? {
                                ". Rust may still need"
                            } else {
                                ". Rust still needs"
                            })?;
                            self.take(format!(" an immutable borrow of {what} for {who}"))?;
                        }
                        self.take(format!(
                            ". Each such borrow ends before {call} uses its mutable borrow"
                        ))?;
                    } else if let Some(Readers::Across { groups }) = readers {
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
                            self.target(target, access.through)?;
                            self.take(" for ")?;
                            self.list(names)?;
                        }
                        for (i, group) in possible.iter().enumerate() {
                            if i == 0 && certain.is_some() {
                                self.take(", and may also need it for ")?;
                            } else {
                                self.take(". Rust may still need ")?;
                                self.target(target, access.through)?;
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
                    } else if let Some(
                        Readers::Present {
                            holders,
                            lifetime,
                            loans,
                        }
                        | Readers::Places {
                            holders,
                            loans,
                            lifetime,
                            ..
                        },
                    ) = readers
                    {
                        if let Some(Readers::Places { targets, .. }) = readers {
                            ensure!(
                                targets.len() == holders.len() && !targets.is_empty(),
                                "wrong targets"
                            );
                            for (holder, object) in holders.iter().zip(targets) {
                                self.take(". ")?;
                                self.take(holder)?;
                                if object.indirect {
                                    self.take(" keeps the immutable borrow of ")?;
                                    self.take(&object.place)?;
                                    self.take(" alive")?;
                                } else {
                                    self.take(" borrows ")?;
                                    self.take(&object.place)?;
                                    self.take(" immutably")?;
                                }
                            }
                            self.take(". That’s allowed because ")?;
                        } else if *lifetime {
                            self.take(". Rust still needs ")?;
                            self.target(target, access.through)?;
                            self.take(" for ")?;
                            self.list(holders)?;
                            self.take(", but ")?;
                        } else {
                            self.take(". That’s allowed while ")?;
                            self.list(holders)?;
                            self.take(if holders.len() == 1 {
                                " borrows "
                            } else {
                                " borrow "
                            })?;
                            self.target(target, access.through)?;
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
                } else {
                    self.take(" ")?;
                    self.borrowing(target, *access)?;
                    if *as_slice {
                        self.take(" as a string slice")?;
                    }
                    self.position(*argument)?;
                    self.take(" until it returns")?;
                    if let Some(place) = still {
                        self.take(". After that, ")?;
                        self.remaining(owner, place)?;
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
            } => self.release(owner, *access, why, issued, still, arguments)?,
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
            } => self.contribution(from, position.as_deref(), product, assembly)?,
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
        Notice::MutableSupplier => {
            "a call returns a reference tied to a borrow through a mutable reference"
        }
        Notice::DropCall if several => "each calls `drop`",
        Notice::DropCall => "it calls `drop`",
        Notice::VectorElements if several => "each uses `vec!` with elements",
        Notice::VectorElements => "it uses `vec!` with elements",
        Notice::EarlyReturn => "this version shows `return` only at the end of the function",
        Notice::Loop => "this version doesn’t show loops",
        Notice::Generic => "this version doesn’t show functions with type or const parameters",
        Notice::Destructure => "a `let` statement uses a destructuring pattern",
        Notice::And => "this version doesn’t show `&&`",
        Notice::Or => "this version doesn’t show `||`",
        Notice::IfWildcard => "this version doesn’t show `if let _`",
        Notice::Guard => "a `match` arm has a guard",
        Notice::PatternOr => "a pattern uses `|`",
        Notice::PatternRange => {
            "a range pattern has a bound other than an integer or character literal"
        }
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
        Notice::FormatArgument => {
            "this version shows only variables, fields and some calls as formatting arguments"
        }
        Notice::VectorRepeat => "this version doesn’t show `vec![value; count]`",
        Notice::Unreachable => "this version doesn’t show `unreachable!`",
        Notice::StringComparison => "this version doesn’t show comparisons of strings",
        Notice::NotPosition => "this version shows `!` only when it reverses the whole `if` test",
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
        Notice::PatternBinding => "this version doesn’t show a name bound this way",
        Notice::PatternFields => "this version doesn’t show a test on a field in a pattern",
        Notice::MutableBlock => "a block gives a mutable reference",
        Notice::BlockAssignment => "an assignment has a block on the right",
        Notice::ReassignedReference => {
            "an argument reassigns a reference used earlier in the same call"
        }
        Notice::Field(FieldLimit::Pattern) => "a pattern names a struct or a variant",
        Notice::Field(FieldLimit::Update) => "an update takes fields from another value",
        Notice::Field(FieldLimit::Reference) => "a struct has a reference field",
        Notice::Field(FieldLimit::Through) => {
            "a field needs a dereference other than through one reference variable"
        }
        Notice::Field(FieldLimit::Temporary) => "a field belongs to a temporary",
        Notice::Field(FieldLimit::Packed) => "a field belongs to a packed struct",
        Notice::Field(FieldLimit::Base) => {
            "a field access doesn’t start from a local variable by name"
        }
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
    use crate::steps::words::examples::{readable, replaceable, restricted_pointer};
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
                restricted_pointer(
                    Line::Borrowed {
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
                    },
                    false,
                    true,
                ),
                "you can’t move it",
                "you can move it",
            ),
            (
                restricted_pointer(
                    Line::Borrowed {
                        restrictions: vec![Restriction::by(
                            Borrowing::SHARED,
                            vec!["println!".into()],
                        )],
                        owner: "pen".into(),
                        several: false,
                        until: vec![8],
                        hidden: None,
                    },
                    true,
                    false,
                ),
                "can’t write through it",
                "can write through it",
            ),
            (
                readable(Line::Borrowed {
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
