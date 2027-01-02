//! Read the text a student sees against one obligation. Consume each
//! phrase in order, including every article, negative, date and final
//! stop. Only the fact vocabulary is common with the writer.
use super::*;
use crate::steps::answer::Permissions;
use crate::steps::words::{
    Alternative, Assembly, BorrowDate, BorrowKind, BorrowedPlace, Borrowing, Change, Continuation,
    Delivery, Exit, Ground, Hidden, Join, Line, NextValue, Pointee, Product, ReadFor, Receipt,
    Referent, Remaining, Repetition, Restriction, ResultForm, Supply, To, WriteFrom,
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

mod across;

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

    fn end(&mut self, owner: &str, access: Borrowing, still: Option<Remaining>) -> Result<()> {
        self.take("this ")?;
        self.borrow_end(owner, access, still)
    }

    fn borrow_end(
        &mut self,
        owner: &str,
        access: Borrowing,
        still: Option<Remaining>,
    ) -> Result<()> {
        self.take(match access.kind {
            BorrowKind::Shared => "immutable",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutable",
        })?;
        self.take(" borrow of ")?;
        self.target(owner, access.through)?;
        self.take(" ends here")?;
        if let Some(place) = still {
            self.take(", but ")?;
            self.target(owner, place.place == BorrowedPlace::Referent)?;
            self.take(if place.possible {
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
            } else if limit.lifetime {
                self.take("Rust still needs the immutable borrow of ")?;
                self.target(x, limit.through)?;
                self.take(" for ")?;
                self.list(readers)?;
            } else {
                self.subject(x, limit.through)?;
                self.take(" is borrowed immutably by ")?;
                if readers
                    .windows(2)
                    .any(|p| p[0].contains(" (from ") != p[1].contains(" (from "))
                {
                    self.take(&readers[0])?;
                    for (i, name) in readers.iter().enumerate().skip(1) {
                        self.take(if i + 1 == readers.len() {
                            ", and by "
                        } else {
                            ", by "
                        })?;
                        self.take(name)?;
                    }
                } else {
                    self.list(readers)?;
                }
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
                    } else if limit.lifetime {
                        self.take("Rust still needs the mutable borrow of ")?;
                        self.target(x, limit.through)?;
                        self.take(" for ")?;
                        self.list(y)?;
                    } else if let Some(call) = &limit.signature {
                        ensure!(
                            limit.indirect && !limit.through && y.len() == 1,
                            "invalid result obligation"
                        );
                        self.take(format!("By {call}’s signature, using "))?;
                        self.list(y)?;
                        self.take(format!(" keeps {x} borrowed mutably"))?;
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
            self.through_permission(x, exclusive, allowed)?;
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
            match r {
                Referent::External(_, parameter) => {
                    self.take("what ")?;
                    self.take(parameter)?;
                    self.take(" pointed to on entry")?;
                }
                Referent::Literal => self.take("a string literal")?,
                Referent::Element(list) => {
                    self.take("what the reference copied from ")?;
                    self.take(list)?;
                    self.take(" points to")?;
                }
                Referent::Received(name) => {
                    self.take("what ")?;
                    self.take(name)?;
                    self.take(" first pointed to")?;
                }
                Referent::Result(name) | Referent::Reborrow(name) | Referent::ResultSlice(name) => {
                    if matches!(r, Referent::ResultSlice(_)) {
                        self.take("a slice of ")?;
                    }
                    self.take("what ")?;
                    self.take(name)?;
                    self.take(" returned a reference to")?;
                }
                Referent::LocalSlice(name) => {
                    self.take("a slice of ")?;
                    self.take(name)?;
                }
                Referent::Local(n) => self.take(n)?,
            }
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
        if let Supply::Reference { owners, .. } = from {
            if !owners.is_empty() {
                self.take(". Using it keeps ")?;
                self.list(owners)?;
                self.take(" borrowed")?;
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

    fn change(&mut self, cause: &Change, possible: bool, lines: &[usize]) -> Result<()> {
        match cause {
            Change::Move => self.take(" moved")?,
            Change::Assignment => self.take(if possible {
                " been reassigned"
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
                } else {
                    " was borrowed mutably"
                })?;
                if let Change::Activation(Some(name)) = cause {
                    self.take(" once ")?;
                    self.take(name)?;
                    self.take("’s arguments were ready,")?;
                }
            }
            Change::SharedBorrow | Change::Read | Change::Update => {
                self.take(if possible { " been" } else { " was" })?;
                self.take(match cause {
                    Change::SharedBorrow => " borrowed immutably",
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

    fn leaves(&mut self, t: &Kind, why: &Exit) -> Result<()> {
        self.take(" goes out of scope")?;
        match why {
            Exit::Plain => Ok(()),
            Exit::MaybeDropped { still } => {
                self.take(". ")?;
                self.possible_drop("it", t, *still)?;
                self.take(" here")
            }
            Exit::Departed { lines, possible } => {
                ensure!(takes(t), "move on a Copy type");
                self.take(if string(t) {
                    ". Its String"
                } else {
                    ". Its value"
                })?;
                if *possible {
                    self.take(" may have")?;
                }
                self.take(" moved")?;
                self.dates(lines)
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
            self.take(copy.expression.as_deref().unwrap_or("Rust"))?;
            self.take(if copy.reference {
                " copies a reference out of "
            } else {
                " copies an element out of "
            })?;
            self.take(&copy.owner)?;
            if let Some(name) = &copy.name {
                self.take(" into ")?;
                self.take(name)?;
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
                Receipt::Caller | Receipt::Part => bail!("local owners on an escaping result"),
                Receipt::Binding(x) if brackets => self.take(format!(". Using {x}"))?,
                Receipt::Binding(x) => self.take(format!(". By {call}’s signature, using {x}"))?,
                Receipt::Argument(_) => self.take(". Using it")?,
            }
            if !owners.is_empty() {
                self.take(" keeps ")?;
                self.list(owners)?;
                self.take(" borrowed")?;
            }
            if !alternatives.is_empty() {
                let groups = alternatives
                    .iter()
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>();
                ensure!(
                    !groups.is_empty() && alternatives.len() > 1,
                    "missing alternative owner"
                );
                let required = groups.len() == alternatives.len();
                if !owners.is_empty() {
                    self.take(if required {
                        " and also keeps "
                    } else {
                        " and may also keep "
                    })?;
                } else {
                    self.take(if required { " keeps " } else { " may keep " })?;
                }
                for (i, g) in groups.iter().enumerate() {
                    if i > 0 {
                        if groups.len() > 2 {
                            self.take(",")?;
                        }
                        if i + 1 == groups.len() {
                            self.take(" or")?;
                        }
                        self.take(" ")?;
                    }
                    self.list(g)?;
                }
                self.take(" borrowed")?;
            }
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
        self.take(" would keep ")?;
        self.list(&why.owners)?;
        self.take(" borrowed")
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
            Join::Unavailable {
                name,
                lines,
                possible,
                empty,
            } => {
                self.take(name)?;
                if *empty {
                    self.take(" may have no value yet or")?;
                }
                if *possible || *empty {
                    self.take(" may have")?;
                }
                self.take(" moved")?;
                self.dates(lines)?;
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
        };
        self.take(line.to_string())
    }

    fn continuing(
        &mut self,
        c: &Continuation,
        owner: &str,
        access: Borrowing,
        call: &str,
        slice: bool,
        joined: bool,
        still: Option<Remaining>,
    ) -> Result<()> {
        match &c.to {
            Receipt::Element(copy) => {
                ensure!(
                    copy.owner == owner
                        && !joined
                        && !slice
                        && !c.slice_result
                        && access.direct_shared()
                        && matches!(c.until, BorrowDate::End(_)),
                    "unexpected borrow for element"
                );
                self.take(owner)?;
                self.take(" is borrowed immutably for ")?;
                self.take(copy.expression.as_deref().unwrap_or("this access"))?;
                self.take(". This borrow ends once the element is copied")
            }
            Receipt::Part => {
                ensure!(!joined && still.is_none(), "contribution already ended");
                self.take(owner)?;
                if access.kind == BorrowKind::Mutable {
                    ensure!(!slice && !c.slice_result, "mutable slice");
                    self.take(format!(
                        " is borrowed mutably by {call}. Its result becomes part of the new value"
                    ))?;
                    return self.borrow_date(c.until);
                }
                self.take(" is borrowed immutably")?;
                if slice {
                    self.take(" as a string slice")?;
                }
                self.take(format!(" by {call}. "))?;
                if c.slice_result {
                    self.take("Rust takes a slice through the returned reference. That slice")?;
                } else {
                    self.take("Its result")?;
                }
                self.take(" becomes part of the new value")?;
                self.borrow_date(c.until)?;
                self.take(format!(
                    ". While it’s borrowed, you can only read {owner} or borrow it immutably"
                ))
            }
            Receipt::Binding(x) | Receipt::Argument(x) => {
                ensure!(!joined && still.is_none(), "borrow still required");
                self.take(owner)?;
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
                self.take(format!(" by {call}. "))?;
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
                self.borrow_date(c.until)?;
                self.take(". While it’s borrowed, you can only read ")?;
                self.take(owner)?;
                self.take(" or borrow it immutably")
            }
            Receipt::Unused => {
                self.take(call)?;
                self.take(" ")?;
                self.borrowing(owner, access)?;
                if slice {
                    self.take(" as a string slice")?;
                }
                if joined {
                    self.take(". Its result isn’t used, so ")?;
                    self.end(owner, access, still)
                } else {
                    ensure!(still.is_none(), "extra return on a reservation");
                    self.take(" until it returns")
                }
            }
            Receipt::Caller => bail!("loan passed to caller"),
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
            Reference(x, Referent::Element(list)) => {
                self.take(x)?;
                self.take(" holds an immutable reference copied out of ")?;
                self.take(list)?;
            }
            Reference(x, Referent::Result(f)) => {
                self.take(x)?;
                self.take(" holds the immutable reference returned by ")?;
                self.take(f)?;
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
                self.take(" ends")?;
                self.dates(until)?;
                for item in &restriction.elements {
                    ensure!(
                        item.owners.len() >= 2
                            && item.owners.contains(owner)
                            && item.names.iter().all(|name| holders.contains(name)),
                        "missing element holder or owner"
                    );
                    self.take(". ")?;
                    self.list(&item.owners)?;
                    self.take(" stay borrowed while ")?;
                    self.alternatives(&item.names)?;
                    self.take(" is used")?;
                }
                if hidden.is_none() {
                    self.permission(owner, restriction, allowed)?;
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
                    self.change(cause, false, &[*line])?;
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
                    ensure!(!through, "indirect result conflict");
                    self.would_keep(why, name, old)?;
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
                    WriteFrom::Binding(x) => {
                        if drop {
                            self.take("the value from ")?;
                        }
                        self.take(x)?;
                        self.take(if takes(t) { " moves" } else { " is copied" })?;
                    }
                    WriteFrom::Call(f) if drop => self.take(format!("the result of {f} moves"))?,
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
                }
                self.stored(p)?;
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
            Provides(t) | SuppliesArgument { ty: t, .. } => {
                ensure!(!reference(t), "expected a value");
                self.take("This arm supplies ")?;
                self.noun(t, false, false)?;
                if let SuppliesArgument { call, .. } = claim {
                    self.take(format!(" to {call}"))?;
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
            IndexThrough(name) => {
                self.take("Rust borrows through ")?;
                self.take(name)?;
                self.take(" immutably to call Index::index")?;
            }
            Bound { name, end } => {
                self.take(format!("Rust copies {name} as the "))?;
                self.take(if *end { "end" } else { "start" })?;
                self.take(" of the range passed to Index::index")?;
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
                readers,
                separate_end,
                call,
                owner,
                access,
                joined,
                still,
                weakened,
            } => {
                use crate::steps::words::Readers;
                ensure!(*joined || still.is_none(), "missing possible restriction");
                ensure!(
                    !as_slice || access.kind == BorrowKind::Shared || *weakened,
                    "invalid slice operand"
                );
                if let Some(c) = result {
                    ensure!(
                        !access.through
                            && access.kind != BorrowKind::Reserved
                            && !separate_end
                            && !weakened
                            && readers.is_none(),
                        "unexpected result loan"
                    );
                    self.continuing(c, owner, *access, call, *as_slice, *joined, *still)?;
                    return self.take(".");
                }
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
                    ensure!(still.is_none(), "reservation after return");
                    if let Some(Readers::Possible(names)) = readers {
                        self.take(". Rust may still need ")?;
                        self.target(owner, access.through)?;
                        self.take(" for ")?;
                        self.alternatives(names)?;
                        self.take(". Any such borrow ends before ")?;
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
                        ensure!(
                            !holders.is_empty()
                                && *loans > 0
                                && (*lifetime || *carried || *loans <= holders.len()),
                            "loan count"
                        );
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
                    self.borrowing(owner, *access)?;
                    if *as_slice {
                        self.take(" as a string slice")?;
                    }
                    self.take(" until it returns")?;
                    if let Some(place) = still {
                        self.take(". After that, ")?;
                        self.target(owner, place.place == BorrowedPlace::Referent)?;
                        self.take(if place.possible {
                            " may still be borrowed"
                        } else {
                            " is still borrowed"
                        })?;
                    }
                }
            }
            AfterCopy { owner, still } => {
                self.take("The element has been copied, so ")?;
                self.end(owner, Borrowing::SHARED, *still)?;
            }
            Returned {
                call,
                owner,
                access,
                still,
                unused: true,
            } => {
                ensure!(access.direct_shared(), "wrong discarded result");
                self.take("The result of ")?;
                self.take(call)?;
                self.take(" isn’t used, so ")?;
                self.end(owner, *access, *still)?;
            }
            Returned {
                unused: false,
                call,
                owner,
                access,
                still,
            } => match access.kind {
                BorrowKind::Reserved => {
                    ensure!(still.is_none(), "outstanding activation");
                    self.take(call)?;
                    self.take(" borrows ")?;
                    self.target(owner, access.through)?;
                    self.take(" mutably for the call. That borrow ends when ")?;
                    self.take(call)?;
                    self.take(" returns")?;
                }
                BorrowKind::Shared | BorrowKind::Mutable => {
                    self.take(call)?;
                    self.take(" has returned, so ")?;
                    self.end(owner, *access, *still)?;
                }
            },
            OneReturn(call) => self.take(format!(
                "{call} has returned. One immutable borrow ends here"
            ))?,
            SelectedEnd(owner) => {
                self.take(format!("This immutable borrow of {owner} ends here"))?
            }
            Ends {
                reset,
                access,
                owner,
                still,
            } => {
                if *reset {
                    ensure!(access.through && still.is_none(), "unrelated reassignment");
                    self.take(owner)?;
                    self.take(" is reassigned. This ")?;
                    self.take(match access.kind {
                        BorrowKind::Mutable | BorrowKind::Reserved => "mutable",
                        BorrowKind::Shared => "immutable",
                    })?;
                    self.take(" borrow no longer restricts ")?;
                    self.take(owner)?;
                } else {
                    self.take("This ")?;
                    self.borrow_end(owner, *access, *still)?;
                }
            }
            Away {
                next,
                here,
                access,
                names,
                owner,
                still,
            } => {
                self.last_use(names, *here, *next, None)?;
                self.end(owner, *access, *still)?;
            }
            Survives {
                possible,
                owners,
                lifetime,
                held,
                waiting,
            } => {
                if matches!(owners.as_slice(), [None]) {
                    self.take("What it pointed to")?;
                } else {
                    let mut alternatives = Vec::new();
                    for name in owners {
                        alternatives.push(match name {
                            Some(n) => n.clone(),
                            None => "a value borrowed from the caller".to_owned(),
                        });
                    }
                    self.alternatives(&alternatives)?;
                }
                self.take(if *possible {
                    " may stay borrowed"
                } else {
                    " stays borrowed"
                })?;
                if !held.is_empty() {
                    if *possible || *lifetime {
                        self.take(" for ")?;
                        self.list(held)?;
                    } else {
                        self.take(", because ")?;
                        self.list(held)?;
                        self.take(if held.len() == 1 { " is" } else { " are" })?;
                        self.take(" still used")?;
                    }
                }
                for call in waiting {
                    self.take(". ")?;
                    self.take(call)?;
                    self.take(if *possible {
                        " may still need"
                    } else {
                        " still needs"
                    })?;
                    self.take(" the reference")?;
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
                next,
                last,
                line,
                owner,
                still,
                here,
                access,
            } => {
                self.last_use(std::slice::from_ref(last), *here, *next, Some(*line))?;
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
                    restriction: Restriction {
                        elements: vec![],
                        element_lifetime: None,
                        through: true,
                        mutable: Some((vec!["q".into()], BorrowKind::Mutable)),
                        indirect: false,
                        carried: false,
                        signature: None,
                        lifetime: false,
                    },
                    owner: "pen".into(),
                    holders: vec![],
                    several: false,
                    until: vec![8],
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
