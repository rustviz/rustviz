//! The vocabulary of the moves lesson. Each sentence gets its subject
//! and the reason it is true. This crate cannot ask for a compiler
//! fact, search the other marks, or infer a cause from positioning.
use serde::Serialize;
use std::rc::Rc;

/// A by-value read and the possibility of a later destruction are
/// separate questions. Only a checked Drop event licenses a triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Transfer {
    Copy,
    Move,
    MoveWithDrop,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Whole {
    pub name: String,
    /// Local definition indices in type order. Two visible names
    /// alone are never evidence of the same compiler type.
    pub definitions: Vec<u32>,
    pub transfer: Transfer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Ground {
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
    F32,
    F64,
    Char,
    Bool,
    Unit,
    String,
    Str,
    Whole(Rc<Whole>),
}

fn whole_noun(name: &str) -> String {
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {name}")
}

impl Ground {
    pub fn spelling(&self) -> &str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::I128 => "i128",
            Self::Isize => "isize",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::U128 => "u128",
            Self::Usize => "usize",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Char => "char",
            Self::Bool => "bool",
            Self::Unit => "()",
            Self::String => "String",
            Self::Str => "str",
            Self::Whole(w) => &w.name,
        }
    }

    fn noun(&self) -> String {
        match self {
            Self::I8 => "an i8",
            Self::I16 => "an i16",
            Self::I32 => "an i32",
            Self::I64 => "an i64",
            Self::I128 => "an i128",
            Self::Isize => "an isize",
            Self::U8 => "a u8",
            Self::U16 => "a u16",
            Self::U32 => "a u32",
            Self::U64 => "a u64",
            Self::U128 => "a u128",
            Self::Usize => "a usize",
            Self::F32 => "an f32",
            Self::F64 => "an f64",
            Self::Char => "a char",
            Self::Bool => "a bool",
            Self::Unit => "a unit value",
            Self::String => "a String",
            Self::Str => "a string slice",
            Self::Whole(w) => return whole_noun(&w.name),
        }
        .into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Kind {
    Shared(Ground),
    // Keep the representation of all earlier value types.
    #[serde(untagged)]
    Value(Ground),
}

impl Kind {
    pub const STRING: Self = Self::Value(Ground::String);
    pub const UNIT: Self = Self::Value(Ground::Unit);
    pub const STR: Self = Self::Shared(Ground::Str);

    fn transfer(&self) -> Transfer {
        match self {
            Self::Value(Ground::String) => Transfer::MoveWithDrop,
            Self::Value(Ground::Whole(w)) => w.transfer,
            _ => Transfer::Copy,
        }
    }

    pub fn moves(&self) -> bool {
        self.transfer() != Transfer::Copy
    }

    pub fn needs_drop(&self) -> bool {
        self.transfer() == Transfer::MoveWithDrop
    }

    /// Unlike a scalar, this result has a mark even when forwarded
    /// directly to another call or left unkept.
    pub fn marked_result(&self) -> bool {
        matches!(self, Self::Value(Ground::String | Ground::Whole(_)))
    }

    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Shared(_))
    }

    pub fn spelling(&self) -> String {
        match self {
            Self::Value(t) => t.spelling().into(),
            Self::Shared(t) => format!("&{}", t.spelling()),
        }
    }

    fn possession(&self) -> &'static str {
        if self.needs_drop() {
            "owns"
        } else {
            "holds"
        }
    }

    // A gap has a linked binding and a heading spelling out the
    // whole type. Abbreviate a long repeated name only there.
    fn at_gap(&self) -> String {
        if let Self::Value(Ground::Whole(w)) = self {
            let name = &w.name;
            if name.chars().count() > 32 {
                if let Some((head, _)) = name.split_once('<') {
                    if matches!(head, "Vec" | "Box" | "Option") {
                        return whole_noun(&format!("{head}<…>"));
                    }
                }
                if name.starts_with('(') {
                    return whole_noun("(…)");
                }
                let prefix: String = name.chars().take(16).collect();
                let suffix: String = name.chars().skip(name.chars().count() - 10).collect();
                return whole_noun(&format!("{prefix}…{suffix}"));
            }
        }
        self.noun()
    }

    fn noun(&self) -> String {
        match self {
            Self::Value(t) => t.noun(),
            Self::Shared(t) => format!("an immutable reference to {}", t.noun()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum To {
    Named(String),
    Caller,
}

impl To {
    fn phrase(&self) -> String {
        match self {
            To::Named(name) => format!("into {name}"),
            To::Caller => "to the caller".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Exit {
    Plain,
    Dropped,
    Moved(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Hidden {
    Full,
    Empty,
    Moved(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Referent {
    Result(String),
    ResultSlice(String),
    LocalSlice(String),
    Local(String),
    External(Ground),
    Literal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Change {
    Move,
    Assignment,
    End,
}

/// A variant is part of the result, including when the written
/// constructor is an alias. Never guess it from a token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Product {
    pub ty: Kind,
    pub variant: Option<String>,
}

impl Product {
    fn noun(&self) -> String {
        let mut noun = self.ty.noun();
        if let Some(name) = &self.variant {
            noun.push_str(&format!(" ({name})"));
        }
        noun
    }

    fn name(&self) -> String {
        let mut name = self.ty.spelling();
        if let Some(variant) = &self.variant {
            name.push_str(&format!("::{variant}"));
        }
        name
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Supply {
    Move(String),
    Copy(String),
    Call(String),
    Calculation,
    Literal,
    Unit,
    Built(usize, Product),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Assembly {
    Binding(String),
    Number(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Delivery {
    Named(String),
    BeforeDrop(String),
    AfterDrop(String),
    Call(String),
    Caller,
    Unused,
}

/// Where a successful reference result goes. This is independent
/// of the input lifetimes required by the result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Receipt {
    Binding(String),
    Argument(String),
    Caller,
    Unused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ResultForm {
    Original,
    Into(String),
    Converted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Continuation {
    /// The caller converts a returned &String before delivering it.
    pub slice_result: bool,
    pub to: Receipt,
    pub until: usize,
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Claim {
    Contribute {
        from: Supply,
        position: String,
        product: Product,
        assembly: Assembly,
    },
    Fresh(String, Product),
    Made(usize, Product),
    Receives(String, usize),
    Finish {
        number: usize,
        product: Product,
        to: Delivery,
    },
    Borrow {
        slice: bool,
        name: String,
        owner: String,
    },
    ReferenceResult {
        call: String,
        to: Receipt,
        owners: Vec<String>,
        form: ResultForm,
    },
    CallBorrow {
        /// The caller passes a string slice of the borrowed owner.
        as_slice: bool,
        result: Option<Continuation>,
        call: String,
        owner: String,
        still: bool,
    },
    Returned {
        unused: bool,
        call: String,
        owner: String,
        still: bool,
    },
    Reference(String, Referent),
    Borrowed {
        owner: String,
        holders: Vec<String>,
        several: bool,
        until: usize,
        hidden: Option<(String, String)>,
    },
    Release {
        still: bool,
        last: String,
        line: usize,
        owner: String,
    },
    Invalid {
        via: Option<(String, Vec<String>)>,
        name: String,
        owner: String,
        cause: Change,
        line: usize,
        hidden: Option<(String, String)>,
    },
    Shadow {
        name: String,
        value: Hidden,
        spelling: String,
        by: String,
    },
    Heading(String, Kind),
    Fixed(String),
    Parameter(String, Kind),
    Empty(String),
    Full(String, Kind),
    Lost {
        name: String,
        line: usize,
        mutable: bool,
    },
    Assigned(String, Kind),
    Move(String, To),
    Copy(String, To),
    SliceRead(String, To),
    UnusedCopy(String),
    UnusedMove(String),
    UnusedResult(String, Kind),
    Result(String, Kind, To),
    Return(Kind),
    Replaced(String, Kind),
    Leaves(String, Kind, Exit),
    Function(String),
    TemporaryEnd(Kind, usize),
}

fn list(items: &[String]) -> String {
    match items {
        [only] => only.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        [] => unreachable!("a list needs an item"),
    }
}

fn end_of_borrow(owner: &str, still: bool) -> String {
    let mut end = format!("this immutable borrow of {owner} ends here");
    if still {
        end.push_str(&format!(", but {owner} is still borrowed"));
    }
    end.push('.');
    end
}

impl Claim {
    pub fn say(&self) -> String {
        use Claim::*;
        match self {
            Contribute {
                from,
                position,
                product,
                assembly,
            } => {
                let field = format!("{position} of {}", product.name());
                let (target, part) = match assembly {
                    Assembly::Binding(name) => (
                        format!("into {field} for {name}"),
                        format!("{field} for {name}"),
                    ),
                    Assembly::Number(n) => {
                        (format!("to ◇{n} for {field}"), format!("{field} at ◇{n}"))
                    }
                };
                match from {
                    Supply::Move(x) => format!("{x} moves {target}."),
                    Supply::Copy(x) => format!("{x} is copied {target}."),
                    Supply::Call(f) => format!("{f} supplies {part}."),
                    Supply::Calculation => format!("This calculation supplies {part}."),
                    Supply::Literal => format!("This literal supplies {part}."),
                    Supply::Unit => format!("This expression supplies () as {part}."),
                    Supply::Built(n, p) => format!("◇{n} makes {}. It supplies {part}.", p.noun()),
                }
            }
            Fresh(x, p) => format!("{x} now {} {}.", p.ty.possession(), p.noun()),
            Made(n, p) => format!("◇{n} makes {}.", p.noun()),
            Receives(x, n) => format!("{x} receives the result of ◇{n}."),
            Finish {
                number,
                product,
                to,
            } => {
                let noun = product.noun();
                let mark = format!("◇{number}");
                match to {
                    Delivery::Named(x) => format!("{mark} makes {noun} for {x}."),
                    Delivery::BeforeDrop(x) => format!("{mark} makes {noun} before the old value of {x} drops. Then {x} receives it."),
                    Delivery::AfterDrop(x) => format!("After the old value of {x} drops, {mark} makes {noun} for {x}."),
                    Delivery::Call(f) => format!("{mark} makes {noun} and passes it to {f}."),
                    Delivery::Caller => format!("{mark} makes {noun} for the caller."),
                    Delivery::Unused => format!("{mark} makes {noun}. Its value isn’t kept."),
                }
            }
            Heading(x, ty) => {
                let action = if ty.moves() { "moved" } else { "copied" };
                format!("{x}: {}, which can be {action}.", ty.spelling())
            }
            Fixed(x) => format!("{x} isn’t mut, so you can’t reassign it or borrow it mutably."),
            Parameter(x, ty) => {
                let action = if ty.moves() { "moves" } else { "copies" };
                format!("The caller {action} {} into {x}.", ty.noun())
            }
            Borrow {
                name,
                owner,
                slice: true,
            } => format!("{name} borrows {owner} immutably as a string slice."),
            Borrow {
                name,
                owner,
                slice: false,
            } => format!("{name} borrows {owner} immutably."),
            CallBorrow {
                as_slice,
                call,
                owner,
                still,
                result,
            } => {
                let how = if *as_slice { " as a string slice" } else { "" };
                if let Some(Continuation {
                    to,
                    until,
                    joined,
                    slice_result,
                }) = result
                {
                    let sent = match to {
                        Receipt::Binding(name) => format!("goes to {name}"),
                        Receipt::Argument(outer) => format!("is passed to {outer}"),
                        Receipt::Unused if *joined => {
                            return format!(
                                "{call} borrows {owner} immutably{how}. Its result isn’t used, so {}",
                                end_of_borrow(owner, *still)
                            );
                        }
                        Receipt::Unused => {
                            return format!(
                                "{call} borrows {owner} immutably{how} until it returns."
                            )
                        }
                        Receipt::Caller => unreachable!("a local loan cannot escape"),
                    };
                    let what = if *slice_result {
                        "Rust takes a slice through the returned reference. That slice"
                    } else {
                        "Its result"
                    };
                    return format!("{owner} is borrowed immutably{how} by {call}. {what} {sent}, so this borrow ends on L{until}. While it’s borrowed, you can only read {owner} or borrow it immutably.");
                }
                let mut text = format!("{call} borrows {owner} immutably{how} until it returns.");
                if *still {
                    text.push_str(&format!(" After that, {owner} is still borrowed."));
                }
                text
            }
            Returned {
                call,
                owner,
                still,
                unused,
            } => {
                if *unused {
                    format!(
                        "The result of {call} isn’t used, so {}",
                        end_of_borrow(owner, *still)
                    )
                } else {
                    format!("{call} has returned, so {}", end_of_borrow(owner, *still))
                }
            }
            ReferenceResult {
                call,
                to,
                owners,
                form,
            } => {
                if let (Receipt::Binding(name), ResultForm::Into(owner)) = (to, form) {
                    return format!("{name} is assigned an immutable reference into {owner}.");
                }
                let mut text = if matches!(form, ResultForm::Converted) {
                    let destination = match to {
                        Receipt::Binding(name) => {
                            format!("{name} is assigned a slice of that String.")
                        }
                        Receipt::Argument(outer) => {
                            format!("A slice of that String is passed to {outer}.")
                        }
                        Receipt::Caller => "The caller receives a slice of that String.".to_owned(),
                        Receipt::Unused => unreachable!("unused conversion"),
                    };
                    format!("{call} returns an immutable reference to a String. {destination}")
                } else {
                    match to {
                        Receipt::Binding(name) => {
                            format!(
                                "{name} is assigned the immutable reference that {call} returns."
                            )
                        }
                        Receipt::Argument(outer) => {
                            format!(
                                "The immutable reference that {call} returns is passed to {outer}."
                            )
                        }
                        Receipt::Caller => {
                            format!(
                                "The immutable reference that {call} returns goes to the caller."
                            )
                        }
                        Receipt::Unused => {
                            format!("The immutable reference that {call} returns isn’t used.")
                        }
                    }
                };
                if !owners.is_empty() {
                    match to {
                        Receipt::Binding(name) => text.push_str(&format!(
                            " By {call}’s signature, using {name} keeps {} borrowed.",
                            list(owners)
                        )),
                        Receipt::Argument(_) => {
                            text.push_str(&format!(" Using it keeps {} borrowed.", list(owners)))
                        }
                        Receipt::Caller | Receipt::Unused => {}
                    }
                }
                text
            }
            Reference(name, Referent::Result(call)) => {
                format!("{name} holds the immutable reference returned by {call}.")
            }
            Reference(name, Referent::ResultSlice(call)) => {
                format!("{name} holds a slice of the String that {call}’s result refers to.")
            }
            Reference(name, Referent::LocalSlice(owner)) => {
                format!("{name} is an immutable reference into {owner}.")
            }
            Reference(name, referent) => {
                let object = match referent {
                    Referent::Local(x) => x.clone(),
                    Referent::External(ty) => ty.noun(),
                    Referent::Literal => "a string literal".into(),
                    Referent::Result(_) | Referent::ResultSlice(_) | Referent::LocalSlice(_) => {
                        unreachable!()
                    }
                };
                format!("{name} is an immutable reference to {object}.")
            }
            Borrowed {
                owner,
                holders,
                several,
                until,
                hidden,
            } => {
                let names = list(holders);
                let loan = format!("{owner} is borrowed immutably by {names}.");
                if let Some((spelling, by)) = hidden {
                    format!("{owner} still has its value, but here {spelling} means {by}. {loan}")
                } else {
                    let end = if *several {
                        "The last of these borrows"
                    } else {
                        "This borrow"
                    };
                    format!("{loan} {end} ends on L{until}. While it’s borrowed, you can only read {owner} or borrow it immutably.")
                }
            }
            Release {
                last,
                owner,
                line,
                still,
            } => format!(
                "{last} isn’t used after L{line}, so {}",
                end_of_borrow(owner, *still)
            ),
            Invalid {
                via,
                name,
                owner,
                cause,
                line,
                hidden,
            } => {
                let change = match cause {
                    Change::Move => "moved",
                    Change::Assignment => "was reassigned",
                    Change::End => "went out of scope",
                };
                let detail = via.as_ref().map_or_else(String::new, |(call, owners)| {
                    format!(
                        " By {call}’s signature, using {name} would keep {} borrowed.",
                        list(owners)
                    )
                });
                let mut sentence = format!("{owner} {change} on L{line}, so you can’t use {name}");
                if let Some((spelling, by)) = hidden {
                    sentence.push_str(&format!(", and here {spelling} means {by}"));
                }
                sentence.push('.');
                sentence.push_str(&detail);
                sentence
            }
            Empty(x) => format!("{x} has no value yet."),
            Full(x, ty) => format!("{x} {} {}.", ty.possession(), ty.at_gap()),
            Lost {
                name,
                line,
                mutable,
            } => {
                let end = if *mutable {
                    " until you assign it a new value"
                } else {
                    ""
                };
                format!("{name} moved on L{line}, so you can’t use {name}{end}.")
            }
            Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                let before = match value {
                    Hidden::Full => "still has its value, but".to_owned(),
                    Hidden::Empty => "has no value, and".to_owned(),
                    Hidden::Moved(line) => format!("moved on L{line}, and"),
                };
                format!("{name} {before} here {spelling} means {by}.")
            }
            Assigned(x, Kind::STR) => {
                format!("{x} is assigned an immutable reference to a string literal.")
            }
            Assigned(x, ty) => format!("{x} is assigned {}.", ty.noun()),
            Move(x, to) => format!("{x} moves {}.", to.phrase()),
            UnusedCopy(x) => format!("{x} is copied, but the copy isn’t used."),
            SliceRead(x, to) => format!(
                "A slice of the String that {x} refers to goes {}.",
                to.phrase()
            ),
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
            UnusedMove(x) => format!("{x} moves here. Its value isn’t kept."),
            UnusedResult(f, ty) => {
                format!("The {} from {f} isn’t kept.", ty.spelling())
            }
            Result(f, Kind::STRING, To::Caller) => {
                format!("The String from {f} moves to the caller.")
            }
            Result(f, ty, to) if ty.moves() => format!("{f} moves {} {}.", ty.noun(), to.phrase()),
            Result(f, ty, To::Named(x)) => format!("{f} supplies {} to {x}.", ty.noun()),
            Result(f, ty, To::Caller) => format!("{f} returns {} to the caller.", ty.noun()),
            Return(ty) => {
                let mut noun = ty.noun();
                noun[..1].make_ascii_uppercase();
                format!("{noun} is returned to the caller.")
            }
            Replaced(x, Kind::STRING) => format!("The String that {x} owned is dropped here."),
            Replaced(x, _) => format!("The old value of {x} is dropped here."),
            Leaves(x, ty, why) => {
                let end = format!("{x} goes out of scope.");
                match why {
                    Exit::Plain => end,
                    Exit::Dropped if *ty == Kind::STRING => {
                        format!("{end} The String it owns is dropped here.")
                    }
                    Exit::Dropped => format!("{end} Its value is dropped here."),
                    Exit::Moved(n) if *ty == Kind::STRING => {
                        format!("{end} Its String moved on L{n}, so it owns nothing to drop.")
                    }
                    Exit::Moved(n) => format!("{end} Its value moved on L{n}."),
                }
            }
            Function(f) => f.clone(),
            TemporaryEnd(Kind::STRING, n) => format!(
                "The temporary String{} goes out of scope. The String it owns is dropped here.",
                suffix(*n)
            ),
            TemporaryEnd(ty, n) => format!(
                "The temporary {}{} goes out of scope. Its value is dropped here.",
                ty.spelling(),
                suffix(*n)
            ),
        }
    }
}

pub fn temporary(kind: &Kind, n: usize) -> String {
    format!("the temporary {}{}", kind.spelling(), suffix(n))
}

fn suffix(n: usize) -> String {
    if n <= 1 {
        return String::new();
    }
    number(n)
}

pub fn number(n: usize) -> String {
    n.to_string()
        .bytes()
        .map(|b| char::from_u32(0x2080 + u32::from(b - b'0')).unwrap())
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Notice {
    Outside,
    Crowded,
    TooLong,
    Unchecked,
}

impl Notice {
    pub fn say(self, names: &[String]) -> String {
        let one = names.len() == 1;
        let reason = match self {
            Self::Outside => "this version only shows simple moves, copies and immutable borrows",
            Self::Crowded => "too much happens on one line",
            Self::TooLong if one => "it’s too long",
            Self::TooLong => "they’re too long",
            Self::Unchecked if one => "RustViz couldn’t check it",
            Self::Unchecked => "RustViz couldn’t check them",
        };
        let list = names
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("Not drawn, because {reason}: {list}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_references() {
        use Claim::*;
        let r = || "r".to_owned();
        let x = || "x".to_owned();
        let kind = Kind::Shared(Ground::String);
        assert_eq!(
            Heading(r(), kind.clone()).say(),
            "r: &String, which can be copied."
        );
        assert_eq!(
            Parameter(r(), kind).say(),
            "The caller copies an immutable reference to a String into r."
        );
        assert_eq!(
            Reference(r(), Referent::External(Ground::String)).say(),
            "r is an immutable reference to a String."
        );
        assert_eq!(
            Assigned(r(), Kind::STR).say(),
            "r is assigned an immutable reference to a string literal."
        );
        assert_eq!(
            Reference(r(), Referent::Literal).say(),
            "r is an immutable reference to a string literal."
        );
        assert_eq!(
            Borrow {
                slice: false,
                name: r(),
                owner: x()
            }
            .say(),
            "r borrows x immutably."
        );
        assert_eq!(
            Reference(r(), Referent::Local(x())).say(),
            "r is an immutable reference to x."
        );
        assert_eq!(
            CallBorrow {
                as_slice: false,
                result: None,
                call: "see".into(),
                still: false,
                owner: x()
            }
            .say(),
            "see borrows x immutably until it returns."
        );
        assert_eq!(
            Returned {
                unused: false,
                call: "see".into(),
                still: false,
                owner: x()
            }
            .say(),
            "see has returned, so this immutable borrow of x ends here."
        );
        let active = |holders, several| {
            Borrowed {
                owner: x(),
                holders,
                until: 7,
                several,
                hidden: None,
            }
            .say()
        };
        assert_eq!(
            active(vec![r()],false),
            "x is borrowed immutably by r. This borrow ends on L7. While it’s borrowed, you can only read x or borrow it immutably."
        );
        assert_eq!(active(vec![r(),"q".into()],true),"x is borrowed immutably by r and q. The last of these borrows ends on L7. While it’s borrowed, you can only read x or borrow it immutably.");
        assert_eq!(active(vec![r(),"q".into(),"s".into()],false),"x is borrowed immutably by r, q, and s. This borrow ends on L7. While it’s borrowed, you can only read x or borrow it immutably.");
        assert_eq!(
            Borrowed {
                owner: "x₁".into(),
                holders: vec![r()],
                until: 7,
                several: false,
                hidden: Some((x(), "x₂".into()))
            }
            .say(),
            "x₁ still has its value, but here x means x₂. x₁ is borrowed immutably by r."
        );
        assert_eq!(
            Release {
                last: r(),
                still: true,
                owner: x(),
                line: 7
            }
            .say(),
            "r isn’t used after L7, so this immutable borrow of x ends here, but x is still borrowed."
        );
        let expired = |cause| {
            Invalid {
                via: None,
                name: r(),
                owner: x(),
                cause,
                line: 9,
                hidden: None,
            }
            .say()
        };
        assert_eq!(expired(Change::Move), "x moved on L9, so you can’t use r.");
        assert_eq!(
            expired(Change::Assignment),
            "x was reassigned on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::End),
            "x went out of scope on L9, so you can’t use r."
        );
        assert_eq!(
            Invalid {
                via: None,
                name: "r₁".into(),
                owner: x(),
                line: 9,
                cause: Change::Move,
                hidden: Some((r(), "r₂".into()))
            }
            .say(),
            "x moved on L9, so you can’t use r₁, and here r means r₂."
        );
    }

    // Both the writer and the reader use say(). Keep the approved words
    // here as literals, including the article and the destination.
    #[test]
    fn sentences_of_the_moves_lesson() {
        use Claim::*;
        let x = || "x".into();
        for (ty, state, expected) in [
            (
                Kind::Value(Ground::I32),
                Full(x(), Kind::Value(Ground::I32)),
                [
                    "x: i32, which can be copied.",
                    "The caller copies an i32 into x.",
                    "x holds an i32.",
                    "x is assigned an i32.",
                    "An i32 is returned to the caller.",
                ],
            ),
            (
                Kind::Value(Ground::Bool),
                Full(x(), Kind::Value(Ground::Bool)),
                [
                    "x: bool, which can be copied.",
                    "The caller copies a bool into x.",
                    "x holds a bool.",
                    "x is assigned a bool.",
                    "A bool is returned to the caller.",
                ],
            ),
            (
                Kind::UNIT,
                Full(x(), Kind::UNIT),
                [
                    "x: (), which can be copied.",
                    "The caller copies a unit value into x.",
                    "x holds a unit value.",
                    "x is assigned a unit value.",
                    "A unit value is returned to the caller.",
                ],
            ),
            (
                Kind::STRING,
                Full(x(), Kind::STRING),
                [
                    "x: String, which can be moved.",
                    "The caller moves a String into x.",
                    "x owns a String.",
                    "x is assigned a String.",
                    "A String is returned to the caller.",
                ],
            ),
        ] {
            assert_eq!(
                [
                    Heading(x(), ty.clone()).say(),
                    Parameter(x(), ty.clone()).say(),
                    state.say(),
                    Assigned(x(), ty.clone()).say(),
                    Return(ty).say(),
                ],
                expected
            );
        }

        let into_y = || To::Named("y".into());
        for (claim, expected) in [
            (
                Fixed(x()),
                "x isn’t mut, so you can’t reassign it or borrow it mutably.",
            ),
            (Empty(x()), "x has no value yet."),
            (
                Lost {
                    name: x(),
                    line: 3,
                    mutable: false,
                },
                "x moved on L3, so you can’t use x.",
            ),
            (
                Lost {
                    name: x(),
                    line: 3,
                    mutable: true,
                },
                "x moved on L3, so you can’t use x until you assign it a new value.",
            ),
            (Copy(x(), into_y()), "x is copied into y."),
            (Copy(x(), To::Caller), "x is copied to the caller."),
            (UnusedCopy(x()), "x is copied, but the copy isn’t used."),
            (Move(x(), into_y()), "x moves into y."),
            (Move(x(), To::Caller), "x moves to the caller."),
            (
                Result("choose".into(), Kind::STRING, into_y()),
                "choose moves a String into y.",
            ),
            (
                Result("choose".into(), Kind::STRING, To::Caller),
                "The String from choose moves to the caller.",
            ),
            (
                Replaced(x(), Kind::STRING),
                "The String that x owned is dropped here.",
            ),
            (
                Leaves(x(), Kind::STRING, Exit::Plain),
                "x goes out of scope.",
            ),
            (
                Leaves(x(), Kind::STRING, Exit::Dropped),
                "x goes out of scope. The String it owns is dropped here.",
            ),
            (
                Leaves(x(), Kind::STRING, Exit::Moved(3)),
                "x goes out of scope. Its String moved on L3, so it owns nothing to drop.",
            ),
            (Function("m::take".into()), "m::take"),
            (
                TemporaryEnd(Kind::STRING, 1),
                "The temporary String goes out of scope. The String it owns is dropped here.",
            ),
            (
                TemporaryEnd(Kind::STRING, 2),
                "The temporary String₂ goes out of scope. The String it owns is dropped here.",
            ),
        ] {
            assert_eq!(claim.say(), expected, "{claim:?}");
        }
        assert_eq!(temporary(&Kind::STRING, 1), "the temporary String");
        assert_eq!(temporary(&Kind::STRING, 2), "the temporary String₂");
        assert_eq!(temporary(&Kind::STRING, 10), "the temporary String₁₀");
    }

    #[test]
    fn whole_value_words_distinguish_move_and_drop() {
        use Claim::*;
        let whole = |name: &str, transfer| {
            Kind::Value(Ground::Whole(Rc::new(Whole {
                name: name.into(),
                definitions: vec![],
                transfer,
            })))
        };
        let t = whole("Ticket", Transfer::Move);
        let p = whole("Option<Parcel>", Transfer::MoveWithDrop);
        let pair = whole("(i32, bool)", Transfer::Copy);
        let x = || "x".to_owned();
        assert!(t.moves() && !t.needs_drop());
        assert!(p.moves() && p.needs_drop());
        assert!(!pair.moves() && !pair.needs_drop());
        for (claim, text) in [
            (Heading(x(), t.clone()), "x: Ticket, which can be moved."),
            (
                Parameter(x(), pair.clone()),
                "The caller copies a (i32, bool) into x.",
            ),
            (Full(x(), t.clone()), "x holds a Ticket."),
            (Full(x(), p.clone()), "x owns an Option<Parcel>."),
            (
                Full(x(), whole("(String, Parcel)", Transfer::MoveWithDrop)),
                "x owns a (String, Parcel).",
            ),
            (
                Full(
                    x(),
                    whole(
                        "Option<Vec<Box<(String, String, String)>>>",
                        Transfer::MoveWithDrop,
                    ),
                ),
                "x owns an Option<…>.",
            ),
            (
                Full(x(), whole("Either", Transfer::Move)),
                "x holds an Either.",
            ),
            (Full(x(), whole("Item", Transfer::Copy)), "x holds an Item."),
            (Full(x(), whole("Unit", Transfer::Move)), "x holds a Unit."),
            (
                Parameter(x(), t.clone()),
                "The caller moves a Ticket into x.",
            ),
            (UnusedMove(x()), "x moves here. Its value isn’t kept."),
            (
                UnusedResult("pass".into(), t.clone()),
                "The Ticket from pass isn’t kept.",
            ),
            (
                Leaves(x(), t, Exit::Moved(4)),
                "x goes out of scope. Its value moved on L4.",
            ),
            (
                Result("pair".into(), pair, To::Named(x())),
                "pair supplies a (i32, bool) to x.",
            ),
            (
                Replaced(x(), p.clone()),
                "The old value of x is dropped here.",
            ),
            (
                Leaves(x(), p.clone(), Exit::Dropped),
                "x goes out of scope. Its value is dropped here.",
            ),
            (
                TemporaryEnd(p, 2),
                "The temporary Option<Parcel>₂ goes out of scope. Its value is dropped here.",
            ),
        ] {
            assert_eq!(claim.say(), text);
        }
    }

    #[test]
    fn a_contribution_names_the_product_and_the_field() {
        use Claim::*;
        let some = Product {
            ty: Kind::Value(Ground::Whole(Rc::new(Whole {
                name: "Option<String>".into(),
                definitions: vec![],
                transfer: Transfer::MoveWithDrop,
            }))),
            variant: Some("Some".into()),
        };
        let part = |from, assembly| Contribute {
            from,
            position: "field 0".into(),
            product: some.clone(),
            assembly,
        };
        let finish = |to| Finish {
            number: 3,
            product: some.clone(),
            to,
        };
        for (claim, text) in [
            (part(Supply::Move("s".into()), Assembly::Binding("x".into())), "s moves into field 0 of Option<String>::Some for x."),
            (part(Supply::Move("s".into()), Assembly::Number(3)), "s moves to ◇3 for field 0 of Option<String>::Some."),
            (part(Supply::Call("get".into()), Assembly::Number(3)), "get supplies field 0 of Option<String>::Some at ◇3."),
            (Fresh("x".into(), some.clone()), "x now owns an Option<String> (Some)."),
            (Made(3, some.clone()), "◇3 makes an Option<String> (Some)."),
            (Receives("x".into(), 3), "x receives the result of ◇3."),
            (finish(Delivery::BeforeDrop("x".into())), "◇3 makes an Option<String> (Some) before the old value of x drops. Then x receives it."),
            (finish(Delivery::Caller), "◇3 makes an Option<String> (Some) for the caller."),
        ] {
            assert_eq!(claim.say(), text);
        }
    }

    #[test]
    fn primitive_names_and_articles() {
        for (ty, text, phrase) in [
            (Kind::Value(Ground::I8), "i8", "an i8"),
            (Kind::Value(Ground::I16), "i16", "an i16"),
            (Kind::Value(Ground::I32), "i32", "an i32"),
            (Kind::Value(Ground::I64), "i64", "an i64"),
            (Kind::Value(Ground::I128), "i128", "an i128"),
            (Kind::Value(Ground::Isize), "isize", "an isize"),
            (Kind::Value(Ground::U8), "u8", "a u8"),
            (Kind::Value(Ground::U16), "u16", "a u16"),
            (Kind::Value(Ground::U32), "u32", "a u32"),
            (Kind::Value(Ground::U64), "u64", "a u64"),
            (Kind::Value(Ground::U128), "u128", "a u128"),
            (Kind::Value(Ground::Usize), "usize", "a usize"),
            (Kind::Value(Ground::F32), "f32", "an f32"),
            (Kind::Value(Ground::F64), "f64", "an f64"),
            (Kind::Value(Ground::Char), "char", "a char"),
        ] {
            assert_eq!(ty.spelling(), text);
            assert_eq!(ty.noun(), phrase);
        }
    }

    #[test]
    fn notices_name_only_the_affected_functions() {
        let names = ["a".into(), "m::b".into()];
        for (notice, one, both) in [
            (
                Notice::Outside,
                "Not drawn, because this version only shows simple moves, copies and immutable borrows: `a`.",
                "Not drawn, because this version only shows simple moves, copies and immutable borrows: `a`, `m::b`.",
            ),
            (
                Notice::Crowded,
                "Not drawn, because too much happens on one line: `a`.",
                "Not drawn, because too much happens on one line: `a`, `m::b`.",
            ),
            (
                Notice::TooLong,
                "Not drawn, because it’s too long: `a`.",
                "Not drawn, because they’re too long: `a`, `m::b`.",
            ),
            (
                Notice::Unchecked,
                "Not drawn, because RustViz couldn’t check it: `a`.",
                "Not drawn, because RustViz couldn’t check them: `a`, `m::b`.",
            ),
        ] {
            assert_eq!(notice.say(&names[..1]), one);
            assert_eq!(notice.say(&names), both);
        }
    }
}
