//! The vocabulary of the moves lesson. Each sentence gets its subject
//! and the reason it is true. This crate cannot ask for a compiler
//! fact, search the other marks, or infer a cause from positioning.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Kind {
    I32,
    Bool,
    Unit,
    String,
}

impl Kind {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::I32 => "i32",
            Self::Bool => "bool",
            Self::Unit => "()",
            Self::String => "String",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::I32 => "an i32",
            Self::Bool => "a bool",
            Self::Unit => "a unit value",
            Self::String => "a String",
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
pub enum Claim {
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

impl Claim {
    pub fn say(&self) -> String {
        use Claim::*;
        match self {
            Heading(x, ty) => {
                let action = if *ty == Kind::String {
                    "moved"
                } else {
                    "copied"
                };
                format!("{x}: {}, which can be {action}.", ty.spelling())
            }
            Fixed(x) => format!("{x} isn’t mut, so you can’t reassign it or borrow it mutably."),
            Parameter(x, ty) => {
                let action = if *ty == Kind::String {
                    "moves"
                } else {
                    "copies"
                };
                format!("The caller {action} {} into {x}.", ty.noun())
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
            Assigned(x, ty) => format!("{x} is assigned {}.", ty.noun()),
            Move(x, to) => format!("{x} moves {}.", to.phrase()),
            UnusedCopy(x) => format!("{x} is copied, but the copy isn’t used."),
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
            Result(f, to) => format!("{f} moves a String {}.", to.phrase()),
            Return(ty) => {
                let mut noun = ty.noun().to_owned();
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
            Self::Outside => "this version only shows simple moves and copies",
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
    fn a_receipt_never_promises_the_identity_of_a_returned_string() {
        let dest = To::Named("answer".into());
        assert_eq!(
            Claim::Move("text".into(), dest.clone()).say(),
            "text moves into answer."
        );
        assert_eq!(
            Claim::Result("choose".into(), dest).say(),
            "choose moves a String into answer."
        );
        assert_eq!(
            Claim::Return(Kind::I32).say(),
            "An i32 is returned to the caller."
        );
    }

    #[test]
    fn notices_name_only_the_affected_functions() {
        let names = ["a".into(), "m::b".into()];
        assert_eq!(
            Notice::TooLong.say(&names[..1]),
            "Not drawn, because it’s too long: `a`."
        );
        assert_eq!(
            Notice::TooLong.say(&names),
            "Not drawn, because they’re too long: `a`, `m::b`."
        );
    }
}
