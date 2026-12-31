//! The vocabulary of the moves lesson. Each sentence gets its subject
//! and the reason it is true. This crate cannot ask for a compiler
//! fact, search the other marks, or infer a cause from positioning.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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
}

impl Ground {
    pub fn spelling(self) -> &'static str {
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
        }
    }

    fn noun(self) -> &'static str {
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
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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

    pub fn is_reference(self) -> bool {
        matches!(self, Self::Shared(_))
    }

    pub fn spelling(self) -> String {
        match self {
            Self::Value(t) => t.spelling().into(),
            Self::Shared(t) => format!("&{}", t.spelling()),
        }
    }

    fn noun(self) -> String {
        match self {
            Self::Value(t) => t.noun().into(),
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Claim {
    Borrow {
        name: String,
        owner: String,
    },
    CallBorrow {
        call: String,
        owner: String,
        still: bool,
    },
    Returned {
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
    Owns(String),
    Holds(String, Kind),
    Lost {
        name: String,
        line: usize,
        refilled: bool,
    },
    Assigned(String, Kind),
    Move(String, To),
    Copy(String, To),
    UnusedCopy(String),
    Result(String, To),
    Return(Kind),
    Replaced(String),
    Leaves(String, Exit),
    Function(String),
    TemporaryEnd(usize),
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
            Heading(x, ty) => {
                let action = if *ty == Kind::STRING {
                    "moved"
                } else {
                    "copied"
                };
                format!("{x}: {}, which can be {action}.", ty.spelling())
            }
            Fixed(x) => format!("{x} isn’t mut, so you can’t reassign it or borrow it mutably."),
            Parameter(x, ty) => {
                let action = if *ty == Kind::STRING {
                    "moves"
                } else {
                    "copies"
                };
                format!("The caller {action} {} into {x}.", ty.noun())
            }
            Borrow { name, owner } => format!("{name} borrows {owner} immutably."),
            CallBorrow { call, owner, still } => {
                let mut text = format!("{call} borrows {owner} immutably until it returns.");
                if *still {
                    text.push_str(&format!(" After that, {owner} is still borrowed."));
                }
                text
            }
            Returned { call, owner, still } => {
                format!("{call} has returned, so {}", end_of_borrow(owner, *still))
            }
            Reference(name, referent) => {
                let object = match referent {
                    Referent::Local(x) => x,
                    Referent::External(ty) => ty.noun(),
                    Referent::Literal => "a string literal",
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
                let names = match holders.as_slice() {
                    [first] => first.clone(),
                    [a, b] => format!("{a} and {b}"),
                    [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
                    [] => unreachable!("a live loan has a holder"),
                };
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
                let mut sentence = format!("{owner} {change} on L{line}, so you can’t use {name}");
                if let Some((spelling, by)) = hidden {
                    sentence.push_str(&format!(", and here {spelling} means {by}"));
                }
                sentence.push('.');
                sentence
            }
            Empty(x) => format!("{x} has no value yet."),
            Owns(x) => format!("{x} owns a String."),
            Holds(x, ty) => format!("{x} holds {}.", ty.noun()),
            Lost {
                name,
                line,
                refilled,
            } => {
                let end = if *refilled {
                    " until it is assigned a new value"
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
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
            Result(f, To::Caller) => format!("The String from {f} moves to the caller."),
            Result(f, to) => format!("{f} moves a String {}.", to.phrase()),
            Return(ty) => {
                let mut noun = ty.noun();
                noun[..1].make_ascii_uppercase();
                format!("{noun} is returned to the caller.")
            }
            Replaced(x) => format!("The String that {x} owned is dropped here."),
            Leaves(x, why) => {
                let end = format!("{x} goes out of scope.");
                match why {
                    Exit::Plain => end,
                    Exit::Dropped => format!("{end} The String it owns is dropped here."),
                    Exit::Moved(n) => {
                        format!("{end} Its String moved on L{n}, so it owns nothing to drop.")
                    }
                }
            }
            Function(f) => f.clone(),
            TemporaryEnd(n) => format!(
                "The temporary String{} goes out of scope. The String it owns is dropped here.",
                suffix(*n)
            ),
        }
    }
}

pub fn temporary(kind: Kind, n: usize) -> String {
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
        assert_eq!(Heading(r(), kind).say(), "r: &String, which can be copied.");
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
                call: "see".into(),
                still: false,
                owner: x()
            }
            .say(),
            "see borrows x immutably until it returns."
        );
        assert_eq!(
            Returned {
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
                Holds(x(), Kind::Value(Ground::I32)),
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
                Holds(x(), Kind::Value(Ground::Bool)),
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
                Holds(x(), Kind::UNIT),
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
                Owns(x()),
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
                    Heading(x(), ty).say(),
                    Parameter(x(), ty).say(),
                    state.say(),
                    Assigned(x(), ty).say(),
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
                    refilled: false,
                },
                "x moved on L3, so you can’t use x.",
            ),
            (
                Lost {
                    name: x(),
                    line: 3,
                    refilled: true,
                },
                "x moved on L3, so you can’t use x until it is assigned a new value.",
            ),
            (Copy(x(), into_y()), "x is copied into y."),
            (Copy(x(), To::Caller), "x is copied to the caller."),
            (UnusedCopy(x()), "x is copied, but the copy isn’t used."),
            (Move(x(), into_y()), "x moves into y."),
            (Move(x(), To::Caller), "x moves to the caller."),
            (
                Result("choose".into(), into_y()),
                "choose moves a String into y.",
            ),
            (
                Result("choose".into(), To::Caller),
                "The String from choose moves to the caller.",
            ),
            (Replaced(x()), "The String that x owned is dropped here."),
            (Leaves(x(), Exit::Plain), "x goes out of scope."),
            (
                Leaves(x(), Exit::Dropped),
                "x goes out of scope. The String it owns is dropped here.",
            ),
            (
                Leaves(x(), Exit::Moved(3)),
                "x goes out of scope. Its String moved on L3, so it owns nothing to drop.",
            ),
            (Function("m::take".into()), "m::take"),
            (
                TemporaryEnd(1),
                "The temporary String goes out of scope. The String it owns is dropped here.",
            ),
            (
                TemporaryEnd(2),
                "The temporary String₂ goes out of scope. The String it owns is dropped here.",
            ),
        ] {
            assert_eq!(claim.say(), expected, "{claim:?}");
        }
        assert_eq!(temporary(Kind::STRING, 1), "the temporary String");
        assert_eq!(temporary(Kind::STRING, 2), "the temporary String₂");
        assert_eq!(temporary(Kind::STRING, 10), "the temporary String₁₀");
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
