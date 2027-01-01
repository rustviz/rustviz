//! Read the text a student sees against one obligation. Consume each
//! phrase in order, including every article, negative, date and final
//! stop. Only the fact vocabulary is common with the writer.
use super::*;
use crate::steps::answer::Permissions;
use crate::steps::words::{
    Assembly, BorrowKind, BorrowedPlace, Borrowing, Change, Delivery, Exit, Ground, Hidden, Line,
    Pointee, Product, ReadFor, Referent, ReleaseDate, Repetition, Restriction, Supply, To,
    WriteFrom,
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
    for head in ["Option<", "Vec<", "Box<"] {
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
            To::Named(x) => self.take(format!(" into {x}")),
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

    fn end(&mut self, owner: &str, access: Borrowing, still: Option<BorrowedPlace>) -> Result<()> {
        self.take("this ")?;
        self.take(match access.kind {
            BorrowKind::Shared => "immutable",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutable",
        })?;
        self.take(" borrow of ")?;
        self.target(owner, access.through)?;
        self.take(" ends here")?;
        if let Some(place) = still {
            self.take(", but ")?;
            self.target(owner, place == BorrowedPlace::Referent)?;
            self.take(" is still borrowed")?;
        }
        Ok(())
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

    fn demands(
        &mut self,
        x: &str,
        limit: &Restriction,
        readers: &[String],
        hidden: bool,
    ) -> Result<()> {
        if !readers.is_empty() {
            if limit.carried {
                self.kept(readers, x, limit.through)?;
                self.take(" immutably")?;
                if let Some(name) = &limit.element_lifetime {
                    self.take(" because Rust uses one lifetime for the elements of ")?;
                    self.take(name)?;
                }
            } else {
                self.subject(x, limit.through)?;
                self.take(" is borrowed immutably by ")?;
                self.list(readers)?;
            }
        }
        if let Some((y, mode)) = &limit.mutable {
            if !readers.is_empty() {
                ensure!(
                    *mode == BorrowKind::Reserved,
                    "simultaneous exclusive and shared"
                );
                self.take(". ")?;
            }
            match mode {
                BorrowKind::Shared => bail!("mutable restriction without a mutable loan"),
                BorrowKind::Reserved => {
                    ensure!(y.len() == 1, "reservation without a unique call");
                    self.list(y)?;
                    self.take(" has reserved a mutable borrow of ")?;
                    self.target(x, limit.through)?;
                }
                BorrowKind::Mutable => {
                    if limit.carried {
                        self.kept(y, x, limit.through)?;
                        self.take(" mutably")?;
                    } else {
                        self.subject(x, limit.through)?;
                        self.take(if y.len() == 1 && !limit.indirect {
                            " is borrowed mutably by "
                        } else {
                            " is still borrowed mutably through "
                        })?;
                        self.list(y)?;
                    }
                    if !limit.through && !hidden {
                        self.take(format!(", so you can’t use {x} here"))?;
                    }
                }
            }
        } else {
            ensure!(!readers.is_empty(), "missing restriction");
        }
        Ok(())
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

    fn permission(&mut self, x: &str, limit: &Restriction, allowed: Permissions) -> Result<()> {
        let exclusive = matches!(limit.mutable, Some((_, BorrowKind::Mutable)));
        if !limit.through {
            if let Some((call, BorrowKind::Reserved)) = &limit.mutable {
                self.take(". Until ")?;
                self.list(call)?;
                self.take(format!(
                    " begins, you can only read {x} or borrow it immutably"
                ))?;
            } else if limit.mutable.is_none() {
                self.take(format!(
                    ". While it’s borrowed, you can only read {x} or borrow it immutably"
                ))?;
            }
        } else {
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

    // The address and its owner are two different obligations.
    // Only an incoming referent has no name on this page.
    fn copied(&mut self, p: &Pointee, transfer: Option<&To>) -> Result<()> {
        if let Some(x) = &p.owner {
            self.take(x)?;
        } else {
            self.take("What ")?;
            self.take(&p.pointer)?;
            self.take(" points to")?;
        }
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

    fn stored(&mut self, p: &Pointee, t: &Kind) -> Result<()> {
        self.take(" into ")?;
        if let Some(x) = &p.owner {
            self.take(x)?;
            self.take(" through ")?;
            self.take(&p.pointer)?;
        } else {
            self.target(&p.pointer, true)?;
        }
        if drops(t) {
            self.take(". The old value")?;
            if let Some(x) = &p.owner {
                self.take(" of ")?;
                self.take(x)?;
            }
            self.take(" is dropped first")?;
        }
        Ok(())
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
            Supply::Call(f, t) => self.take(format!("The result of {f} {}", verb(t)))?,
            Supply::Calculation => self.take("The result of this calculation goes")?,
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
        self.take(")")
    }

    fn delivered(&mut self, n: usize, t: &Kind, to: &Delivery) -> Result<()> {
        self.take(format!("◇{n}"))?;
        match to {
            Delivery::Through(p) => {
                self.take(" ")?;
                self.take(verb(t))?;
                return self.stored(p, t);
            }
            Delivery::Replace(x) => {
                ensure!(drops(t), "replacement without glue");
                return self.take(format!(
                    " moves into {x}. The old value of {x} is dropped first"
                ));
            }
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

    fn leaves(&mut self, t: &Kind, why: &Exit) -> Result<()> {
        self.take(" goes out of scope")?;
        match why {
            Exit::Plain => Ok(()),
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

    fn line(&mut self, claim: &Line, allowed: Permissions) -> Result<()> {
        use Line::*;
        match claim {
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
            Reference(x, referent) | MutableReference(x, referent) => {
                let mutable = matches!(claim, MutableReference(..));
                self.take(x)?;
                self.take(if mutable {
                    " is a mutable reference to "
                } else {
                    " is an immutable reference to "
                })?;
                match referent {
                    Referent::Local(owner) => self.take(owner)?,
                    Referent::External(t) => self.object(t, false, false)?,
                    Referent::Literal => self.take("a string literal")?,
                }
                if mutable {
                    self.take(format!(". You can read or write through {x}"))?;
                }
            }
            Borrowed {
                restriction,
                owner,
                holders,
                several,
                until,
                hidden,
            } => {
                if let Some((spelling, by)) = hidden {
                    self.take(format!(
                        "{owner} has a value, but here {spelling} means {by}. "
                    ))?;
                }
                self.demands(owner, restriction, holders, hidden.is_some())?;
                self.take(if *several {
                    ". The last of these borrows"
                } else {
                    ". This borrow"
                })?;
                self.take(format!(" ends on L{until}"))?;
                if hidden.is_none() {
                    self.permission(owner, restriction, allowed)?;
                }
            }
            Invalid {
                carried: true,
                name,
                owner,
                through,
                cause,
                line,
                hidden,
            } => {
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
                name,
                owner,
                through,
                cause,
                line,
                hidden,
            } => {
                self.subject(owner, *through)?;
                self.take(match cause {
                    Change::Move => " moved",
                    Change::Assignment => " was reassigned",
                    Change::End => " went out of scope",
                    Change::Borrow | Change::Activation(_) | Change::Reservation => {
                        " was borrowed mutably"
                    }
                    Change::SharedBorrow => " was borrowed immutably",
                    Change::Read => " was read",
                    Change::Update => " was updated",
                })?;
                if let Change::Activation(Some(call)) = cause {
                    self.take(" once ")?;
                    self.take(call)?;
                    self.take("’s arguments were ready,")?;
                }
                self.take(format!(" on L{line}, so you can’t use {name}"))?;
                self.offer(" until you assign it a new value", allowed)?;
                if let Some((spelling, by)) = hidden {
                    self.take(format!(", and here {spelling} means {by}"))?;
                }
            }
        }
        Ok(())
    }

    fn sentence(&mut self, claim: &Claim) -> Result<()> {
        use Claim::*;
        match claim {
            AtBreak(line, allowed) => self.line(line, *allowed)?,
            Function(f) => return self.take(f),
            IndirectCopy(p, purpose) => {
                let (dest, rest) = match purpose {
                    ReadFor::Transfer(to) => (Some(to), ""),
                    ReadFor::Calculation => (None, " for this calculation"),
                    ReadFor::Unused => (None, " and the copy isn’t kept"),
                    ReadFor::Assignment => (None, " before the assignment"),
                };
                self.copied(p, dest)?;
                self.take(rest)?;
            }
            IndirectWrite(p, t, from) => {
                match from {
                    WriteFrom::Binding(x) => {
                        self.take(x)?;
                        self.take(if takes(t) { " moves" } else { " is copied" })?;
                    }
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
                }
                self.stored(p, t)?;
            }
            SavedCopy { pointer, owner } => {
                self.take(format!("The copy read through {pointer} goes into {owner}"))?;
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
            ShareContents { call, pointer } => {
                self.take(call)?;
                self.take(" borrows the contents through ")?;
                self.take(pointer)?;
                self.take(" immutably")?;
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
                self.leaves(t, why)?;
            }
            TemporaryEnd(t, n) => {
                self.take(format!("The temporary {}{}", spelled(t), suffix(*n)))?;
                self.leaves(
                    t,
                    if super::contract::drops(t) {
                        &Exit::Dropped
                    } else {
                        &Exit::Plain
                    },
                )?;
            }
            Borrow {
                name,
                owner,
                access,
                weakened,
            } => {
                if *weakened {
                    self.subject(owner, access.through)?;
                    self.take(" is borrowed mutably, and ")?;
                    self.take(name)?;
                    self.take(" is an immutable reference to it")?;
                } else {
                    self.take(name)?;
                    self.take(" ")?;
                    self.borrowing(owner, *access)?;
                }
            }
            CallBorrow {
                readers,
                separate_end,
                call,
                owner,
                access,
                joined,
                still,
                weakened,
            } => {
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
                    self.take(" reserves a mutable borrow of ")?;
                    self.target(owner, access.through)?;
                    if let Some(group) = readers {
                        self.take(". That’s allowed while ")?;
                        if group.carried {
                            self.kept(&group.holders, owner, access.through)?;
                        } else {
                            self.list(&group.holders)?;
                            self.take(if group.holders.len() == 1 {
                                " borrows "
                            } else {
                                " borrow "
                            })?;
                            self.target(owner, access.through)?;
                        }
                        self.take(", because ")?;
                        ensure!(
                            group.loans > 0
                                && (group.carried || group.loans <= group.holders.len()),
                            "loan count"
                        );
                        match group.loans {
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
                    self.borrowing(owner, *access)?;
                    self.take(" until it returns")?;
                    if let Some(place) = still {
                        self.take(". After that, ")?;
                        self.target(owner, *place == BorrowedPlace::Referent)?;
                        self.take(" is still borrowed")?;
                    }
                }
            }
            Returned {
                call,
                owner,
                access,
                still,
            } => match access.kind {
                BorrowKind::Reserved => {
                    self.take(call)?;
                    self.take(" borrows ")?;
                    self.target(owner, access.through)?;
                    self.take(" mutably for the call. That borrow ends when ")?;
                    self.take(call)?;
                    self.take(" returns")?;
                }
                BorrowKind::Shared | BorrowKind::Mutable => {
                    self.take(format!("{call} has returned, so "))?;
                    self.end(owner, *access, *still)?;
                }
            },
            Survives {
                owner,
                held,
                waiting,
            } => {
                self.take(owner.as_deref().unwrap_or("What it pointed to"))?;
                self.take(" stays borrowed")?;
                if !held.is_empty() {
                    self.take(", because ")?;
                    self.list(held)?;
                    self.take(if held.len() == 1 { " is" } else { " are" })?;
                    self.take(" still used")?;
                }
                for call in waiting {
                    self.take(". ")?;
                    self.take(call)?;
                    self.take(" still needs the reference")?;
                }
            }
            Read(x) => self.take(format!("{x} is read here"))?,
            AssemblyEnd {
                number,
                owner,
                access,
                still,
            } => {
                self.take(format!("◇{number} is complete, so "))?;
                self.end(owner, *access, *still)?;
            }
            Release {
                last,
                date,
                owner,
                still,
                access,
            } => {
                self.take(format!("{last} isn’t used "))?;
                match date {
                    ReleaseDate::LastUse(n) => self.take(format!("after L{n}, so "))?,
                    ReleaseDate::NextWrite(n) => {
                        self.take(format!("again before it gets a new value on L{n}, so "))?
                    }
                }
                self.end(owner, *access, *still)?;
            }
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
    input.take("Not drawn, because ")?;
    input.take(match reason {
        Notice::Outside => "RustViz doesn't cover everything used here yet",
        Notice::Impl if several => "each is inside an `impl`",
        Notice::Impl => "it’s inside an `impl`",
        Notice::DropCall if several => "each calls `drop`",
        Notice::DropCall => "it calls `drop`",
        Notice::If if several => "each has an `if`",
        Notice::If => "it has an `if`",
        Notice::Match if several => "each has a `match`",
        Notice::Match => "it has a `match`",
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
        Notice::PageLimit => "the page would be too large",
        Notice::Unchecked if several => "RustViz couldn’t check them",
        Notice::Unchecked => "RustViz couldn’t check it",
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
                    Referent::External(Ground::String),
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
                    restriction: Restriction {
                        element_lifetime: None,
                        through: true,
                        mutable: Some((vec!["q".into()], BorrowKind::Mutable)),
                        indirect: false,
                        carried: false,
                    },
                    owner: "pen".into(),
                    holders: vec![],
                    several: false,
                    until: 8,
                    hidden: None,
                }),
                "you can’t move it",
                "you can move it",
            ),
            (
                readable(Line::Borrowed {
                    restriction: Restriction::default(),
                    owner: "x".into(),
                    holders: vec!["r".into(), "r2".into(), "r3".into()],
                    several: true,
                    until: 4,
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
