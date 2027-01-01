//! Read the text a student sees against one obligation. Consume each
//! phrase in order, including every article, negative, date and final
//! stop. Only the fact vocabulary is common with the writer.
use super::*;
use crate::steps::words::{
    Assembly, BorrowKind, Change, Delivery, Exit, Ground, Hidden, Product, Referent, Restriction,
    Supply, To,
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

    fn end(&mut self, owner: &str, through: bool, still: bool) -> Result<()> {
        self.take("this immutable borrow of ")?;
        self.target(owner, through)?;
        self.take(" ends here")?;
        if still {
            self.take(", but ")?;
            self.target(owner, through)?;
            self.take(" is still borrowed")?;
        }
        Ok(())
    }

    fn demands(
        &mut self,
        x: &str,
        limit: &Restriction,
        readers: &[String],
        hidden: bool,
    ) -> Result<()> {
        if !readers.is_empty() {
            if limit.through {
                self.take("The value behind ")?;
            }
            self.take(x)?;
            self.take(" is borrowed immutably by ")?;
            self.list(readers)?;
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
                    self.take(y)?;
                    self.take(" has reserved a mutable borrow of ")?;
                    self.target(x, limit.through)?;
                }
                BorrowKind::Mutable => {
                    if limit.through {
                        self.take("The value behind ")?;
                    }
                    self.take(x)?;
                    self.take(" is borrowed mutably by ")?;
                    self.take(y)?;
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

    fn permission(&mut self, x: &str, limit: &Restriction) -> Result<()> {
        let exclusive = matches!(limit.mutable, Some((_, BorrowKind::Mutable)));
        if !limit.through {
            if limit.mutable.is_none() {
                self.take(format!(
                    ". While it’s borrowed, you can only read {x} or borrow it immutably"
                ))?;
            } else if !exclusive {
                self.take(format!(
                    ". You can still read {x}, but you can’t change or move it here"
                ))?;
            }
        } else if exclusive {
            if limit.replace {
                self.take(format!(". You can reassign {x}, but you can’t move it"))?;
            } else {
                self.take(format!(". You can’t move {x}"))?;
            }
            self.take(" or read or write through it here")?;
        } else {
            if limit.replace {
                self.take(format!(". You can reassign {x} and read through it"))?;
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

    fn contribution(
        &mut self,
        from: &Supply,
        position: &str,
        product: &Product,
        assembly: &Assembly,
    ) -> Result<()> {
        match from {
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
        self.take(format!(" ({position}"))?;
        if let (Assembly::Binding(_), Product::Variant(_, v)) = (assembly, product) {
            self.take(format!(" of {v}"))?;
        }
        self.take(")")
    }

    fn delivered(&mut self, n: usize, t: &Kind, to: &Delivery) -> Result<()> {
        self.take(format!("◇{n}"))?;
        match to {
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

    fn sentence(&mut self, claim: &Claim) -> Result<()> {
        use Claim::*;
        match claim {
            Function(f) => return self.take(f),
            Heading(x, t) => {
                self.take(format!("{x}: {}, which can be ", spelled(t)))?;
                self.take(if takes(t) { "moved" } else { "copied" })?;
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
            Mention { name, reference } => {
                self.take(format!("This pattern doesn’t read {name}"))?;
                if *reference {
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
            MaybeEmpty(name) => self.take(format!(
                "{name} may be uninitialized, so you can’t use {name}"
            ))?,
            Unavailable {
                name,
                lines,
                possible,
                empty,
                mutable,
            } => {
                self.take(name)?;
                if *empty {
                    self.take(" may be uninitialized or")?;
                }
                if *possible || *empty {
                    self.take(" may have")?;
                }
                self.take(" moved")?;
                self.dates(lines)?;
                self.take(format!(", so you can’t use {name}"))?;
                if *mutable {
                    self.take(" until you assign it a new value")?;
                }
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
                    " have a value here, so the result of the `{keyword}` has a column of its own"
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
            Full(x, t) => {
                self.take(format!("{x} {} ", possession(t)))?;
                self.noun(t, false, true)?;
            }
            Lost {
                name,
                line,
                mutable,
            } => {
                self.take(format!("{name} moved on L{line}, so you can’t use {name}"))?;
                if *mutable {
                    self.take(" until you assign it a new value")?;
                }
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
                self.leaves(t, &Exit::Dropped)?;
            }
            Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                self.take(name)?;
                match value {
                    Hidden::Full => self.take(" still has its value, but")?,
                    Hidden::Empty => self.take(" has no value, and")?,
                    Hidden::Moved(line) => self.take(format!(" moved on L{line}, and"))?,
                }
                self.take(format!(" here {spelling} means {by}"))?;
            }
            Borrow { name, owner } => self.take(format!("{name} borrows {owner} immutably"))?,
            CallBorrow {
                call,
                owner,
                access,
                readers,
                joined,
                still,
            } => {
                self.take(call)?;
                if matches!(access.kind, BorrowKind::Reserved) && !joined {
                    self.take(" reserves a mutable borrow of ")?;
                    self.target(owner, access.through)?;
                    ensure!(!still, "reservation after return");
                    if readers.is_empty() {
                        self.take(". The reservation still allows reads")?;
                    } else {
                        ensure!(!access.through, "named reader of a pointee");
                        self.take(". That’s allowed while ")?;
                        self.list(readers)?;
                        self.take(if readers.len() == 1 {
                            " borrows "
                        } else {
                            " borrow "
                        })?;
                        self.take(format!("{owner}, because {call} only uses {owner} after "))?;
                        if let [reader] = readers.as_slice() {
                            self.take(format!("{reader}’s last use"))?;
                        } else {
                            self.take("their last uses")?;
                        }
                    }
                } else {
                    ensure!(readers.is_empty(), "readers outside reservation");
                    self.take(if access.through {
                        " reborrows "
                    } else {
                        " borrows "
                    })?;
                    self.target(owner, access.through)?;
                    self.take(match access.kind {
                        BorrowKind::Mutable | BorrowKind::Reserved => " mutably",
                        BorrowKind::Shared => " immutably",
                    })?;
                    self.take(" until it returns")?;
                    if *still {
                        self.take(". After that, ")?;
                        self.target(owner, access.through)?;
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
                    ensure!(!still, "outstanding activation");
                    self.take(format!("{call} borrows "))?;
                    self.target(owner, access.through)?;
                    self.take(" mutably for the call. That borrow ends when ")?;
                    self.take(format!("{call} returns"))?;
                }
                BorrowKind::Mutable => {
                    ensure!(!still, "outstanding mutable loan");
                    self.take(format!("{call} has returned, so this mutable borrow of "))?;
                    self.target(owner, access.through)?;
                    self.take(" ends here")?;
                }
                BorrowKind::Shared => {
                    self.take(format!("{call} has returned, so "))?;
                    self.end(owner, access.through, *still)?;
                }
            },
            OneReturn(call) => self.take(format!(
                "{call} has returned. One immutable borrow ends here"
            ))?,
            SelectedEnd(owner) => self.take(format!(
                "The immutable borrow of {owner} ends here on this way"
            ))?,
            EitherOwner {
                name,
                first,
                second,
            } => self.take(format!(
                "{name} is an immutable reference to {first} or {second}"
            ))?,
            MaybeBorrowed {
                owner,
                holder,
                moved,
                mutable,
            } => {
                self.take(owner)?;
                if let Some(line) = moved {
                    self.take(format!(" may have moved on L{line}, so you can’t use {owner} here. On the other way {owner} is"))?;
                } else {
                    self.take(" may be")?;
                }
                self.take(format!(" borrowed immutably by {holder}"))?;
                if *mutable {
                    self.take(", so you can’t ")?;
                    if moved.is_some() {
                        self.take(format!("assign to {owner} either"))?;
                    } else {
                        self.take("borrow it mutably here")?;
                    }
                }
            }
            Away {
                names,
                owner,
                still,
            } => {
                self.take("On this way ")?;
                self.list(names)?;
                self.take(if names.len() == 1 {
                    " isn’t"
                } else {
                    " aren’t"
                })?;
                self.take(" used any more, so ")?;
                if *still {
                    self.end(owner, false, true)?;
                } else {
                    self.take(format!("the immutable borrow of {owner} ends here"))?;
                }
            }
            InvalidOnWays {
                name,
                owner,
                causes,
                possible,
            } => {
                ensure!(!causes.is_empty(), "missing cause of loss");
                self.take(owner)?;
                if *possible {
                    self.take(" may have")?;
                }
                for (index, (cause, lines)) in causes.iter().enumerate() {
                    if index > 0 {
                        self.take(" or")?;
                    }
                    self.take(match cause {
                        Change::Move => " moved",
                        Change::Assignment if *possible => " been reassigned",
                        Change::Assignment => " was reassigned",
                        Change::End if *possible => " gone out of scope",
                        Change::End => " went out of scope",
                        Change::Borrow if *possible => " been borrowed mutably",
                        Change::Borrow => " was borrowed mutably",
                    })?;
                    self.dates(lines)?;
                }
                self.take(format!(", so you can’t use {name} here"))?;
            }
            Release {
                last,
                line,
                owner,
                still,
                on_way,
            } => {
                if *on_way {
                    self.take("On this way ")?;
                }
                self.take(format!("{last} isn’t used after L{line}, so "))?;
                self.end(owner, false, *still)?;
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
                        "{owner} still has its value, but here {spelling} means {by}. "
                    ))?;
                }
                self.demands(owner, restriction, holders, hidden.is_some())?;
                if hidden.is_none() {
                    self.take(if *several {
                        ". The last of these borrows"
                    } else {
                        ". This borrow"
                    })?;
                    self.take(" ends")?;
                    self.dates(until)?;
                    self.permission(owner, restriction)?;
                }
            }
            Invalid {
                name,
                owner,
                cause,
                line,
                hidden,
            } => {
                self.take(owner)?;
                self.take(match cause {
                    Change::Move => " moved",
                    Change::Assignment => " was reassigned",
                    Change::End => " went out of scope",
                    Change::Borrow => " was borrowed mutably",
                })?;
                self.take(format!(" on L{line}, so you can’t use {name}"))?;
                if let Some((spelling, by)) = hidden {
                    self.take(format!(", and here {spelling} means {by}"))?;
                }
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
    if matches!(claim, Claim::Shadow { .. }) {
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
        Notice::Outside => "this version only shows simple moves, copies and borrows",
        Notice::Impl if several => "each is inside an `impl`",
        Notice::Impl => "it’s inside an `impl`",
        Notice::If if several => "each has an `if`",
        Notice::If => "it has an `if`",
        Notice::Match if several => "each has a `match`",
        Notice::Match => "it has a `match`",
        Notice::IfArgument => "an `if` stands inside an argument",
        Notice::MatchArgument => "a `match` stands inside an argument",
        Notice::IfWithReference => "an `if` supplies an argument to a call that takes a reference",
        Notice::MatchWithReference => {
            "a `match` supplies an argument to a call that takes a reference"
        }
        Notice::SecondReference => "a reference can get its value from two places",
        Notice::PatternBinding => "this version doesn’t show patterns that bind a name",
        Notice::PatternFields => {
            "this version doesn’t show patterns with fields, such as `Some(_)`"
        }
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
    use crate::steps::words::{Transfer as Behaviour, Whole};
    use std::rc::Rc;

    #[test]
    fn denying_a_permission_or_a_drop_changes_the_answer() {
        let mutable = Claim::Lost {
            name: "x".into(),
            line: 12,
            mutable: true,
        };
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
            (Claim::Fixed("x".into()), "isn’t mut", "is mut"),
            (Claim::Heading("v".into(), v.clone()), "moved", "copied"),
            (Claim::Full("v".into(), v.clone()), "Vec<i32>", "Box<i32>"),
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
                Claim::Invalid {
                    name: "r".into(),
                    owner: "x".into(),
                    cause: Change::End,
                    line: 2,
                    hidden: None,
                },
                "can’t",
                "can",
            ),
            (
                Claim::Reference("r".into(), Referent::External(Ground::String)),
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
                Claim::Borrowed {
                    restriction: Restriction {
                        through: true,
                        replace: true,
                        mutable: Some(("q".into(), BorrowKind::Mutable)),
                    },
                    owner: "pen".into(),
                    holders: vec![],
                    several: false,
                    until: vec![8],
                    hidden: None,
                },
                "you can’t move it",
                "you can move it",
            ),
            (
                Claim::Borrowed {
                    restriction: Restriction::default(),
                    owner: "x".into(),
                    holders: vec!["r".into(), "r2".into(), "r3".into()],
                    several: true,
                    until: vec![4],
                    hidden: None,
                },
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
