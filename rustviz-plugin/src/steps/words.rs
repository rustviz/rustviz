//! The vocabulary of the moves lesson. Each sentence gets its subject
//! and the reason it is true. This crate cannot ask for a compiler
//! fact, search the other marks, or infer a cause from positioning.
use super::answer::Permissions;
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
    /// One entry per reference position of the public type. A lifetime
    /// below a mutable reference is invariant in the enclosing type.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub invariant: Vec<bool>,
}

/// The unsized place behind a slice pointer. There is deliberately
/// no transfer mode for moving the place by value.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Slice {
    pub name: String,
    pub definitions: Vec<u32>,
    pub invariant: Vec<bool>,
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
    Slice(Rc<Slice>),
}

fn whole_noun(name: &str) -> String {
    // Read a single initial as a letter, otherwise use the start
    // of the first path component. The raw prefix is pronounced R.
    let head = name.split([':', '#', ' ']).next().unwrap_or_default();
    let letter = head.len() == 1 && "FHLMNRSXfhlmnrsx".contains(head);
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) || letter {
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
            Self::Slice(t) => &t.name,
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
            Self::Slice(t) => {
                return format!(
                    "a slice of {} values",
                    t.name
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(&t.name)
                )
            }
        }
        .into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Kind {
    Shared(Ground),
    Mutable(Ground),
    // Keep the representation of all earlier value types.
    #[serde(untagged)]
    Value(Ground),
}

impl Kind {
    // Short forms for writing and drawing. The instruction reader
    // and page check use the variants directly.
    pub const STRING: Self = Self::Value(Ground::String);
    pub const UNIT: Self = Self::Value(Ground::Unit);
    pub const STR: Self = Self::Shared(Ground::Str);

    fn transfer(&self) -> Transfer {
        match self {
            Self::Value(Ground::String) => Transfer::MoveWithDrop,
            Self::Value(Ground::Whole(w)) => w.transfer,
            Self::Mutable(_) => Transfer::Move,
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
        matches!(
            self,
            Self::Value(Ground::String | Ground::Whole(_)) | Self::Mutable(_)
        )
    }

    pub fn literal_address(&self) -> bool {
        matches!(self, Self::Shared(t) if !matches!(t,Ground::String | Ground::Slice(_)))
    }

    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Shared(_) | Self::Mutable(_))
    }

    pub fn inner_lifetimes(&self) -> &[bool] {
        match self {
            Self::Shared(Ground::Whole(w))
            | Self::Mutable(Ground::Whole(w))
            | Self::Value(Ground::Whole(w)) => &w.invariant,
            Self::Shared(Ground::Slice(t)) | Self::Mutable(Ground::Slice(t)) => &t.invariant,
            _ => &[],
        }
    }

    pub fn has_lifetimes(&self) -> bool {
        self.is_reference() || !self.inner_lifetimes().is_empty()
    }

    pub fn is_mutable_reference(&self) -> bool {
        matches!(self, Self::Mutable(_))
    }

    pub fn spelling(&self) -> String {
        match self {
            Self::Value(t) => t.spelling().into(),
            Self::Shared(t) => format!("&{}", t.spelling()),
            Self::Mutable(t) => format!("&mut {}", t.spelling()),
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
            if name.chars().count() > 32 && !name.contains(" (L") {
                if let Some((head, _)) = name.split_once('<') {
                    if matches!(head, "Vec" | "Box" | "Option" | "Result") {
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
            Self::Mutable(t) => format!("a mutable reference to {}", t.noun()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum To {
    Named(String),
    /// A read directly into a call whose returned reference goes unused.
    DiscardingCall(String),
    Caller,
}

impl To {
    fn phrase(&self) -> String {
        match self {
            To::Named(name) if name.ends_with(']') => format!("for {name}"),
            To::Named(name) => format!("into {name}"),
            To::DiscardingCall(name) => format!("into {name}. The reference it returns isn’t used"),
            To::Caller => "to the caller".into(),
        }
    }
}

/// Evidence for one clause, in the coordinates of the complete
/// family. A local premise has one visit of its own. Only
/// pointwise agreement permits keeping such a premise as is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Coverage {
    pub arrivals: u64,
    pub on: u64,
}

impl Coverage {
    pub const LOCAL: Self = Self { arrivals: 1, on: 1 };

    fn possible(self) -> bool {
        self.on != self.arrivals
    }
}

/// A date cites the move itself. A later assignment can repair the
/// loss on just some of the visits containing that move. Both sets
/// refer to the same arrivals, and vacant is a subset of occurred.on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Movement {
    pub lines: Vec<usize>,
    pub occurred: Coverage,
    pub vacant: u64,
}

impl Movement {
    pub fn local(line: usize) -> Self {
        Self {
            lines: vec![line],
            occurred: Coverage::LOCAL,
            vacant: 1,
        }
    }

    fn refill(&self) -> bool {
        !self.occurred.possible() && self.vacant != self.occurred.arrivals
    }

    fn explain(&self, name: &str, empty: bool) -> String {
        let start = if empty {
            "may have no value yet or may have moved"
        } else if self.occurred.possible() {
            "may have moved"
        } else {
            "moved"
        };
        let mut clause = format!("{name} {start} {}", dates(&self.lines));
        if self.refill() {
            clause.push_str(" and may not have a new value");
        }
        clause
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Exit {
    Plain,
    MaybeDropped {
        still: bool,
        moves: Option<Movement>,
    },
    Departed(Movement),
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
pub enum ElementRead {
    Copy,
    Reference,
    Slice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Referent {
    Element(String, ElementRead),
    Reborrow(String),
    Result(String),
    ResultSlice(String),

    LocalSlice(String),
    Local(String),
    /// Keep the parameter's identity when two inputs have the same type.
    External(Ground, String),
    Literal,
    Constant,
}

impl Referent {
    fn alternatives(roots: &[Self]) -> String {
        let mut seen = Vec::new();
        disjunction(
            &roots
                .iter()
                .filter(|r| {
                    if seen.contains(r) {
                        return false;
                    }
                    seen.push(*r);
                    true
                })
                .map(|x| match x {
                    Self::Local(name) => name.clone(),
                    Self::Element(name, ElementRead::Copy) => {
                        format!("what the reference copied from {name} points to")
                    }
                    Self::Element(name, ElementRead::Reference) => {
                        format!("what the reference from {name} points to")
                    }
                    Self::Element(name, ElementRead::Slice) => {
                        format!("a string slice from {name}")
                    }
                    Self::External(_, parameter) => format!("what {parameter} pointed to on entry"),

                    Self::Result(name) if name.ends_with(']') => name.clone(),
                    Self::Result(name) | Self::Reborrow(name) => {
                        format!("what {name}’s result points to")
                    }
                    Self::ResultSlice(name) if name.ends_with(']') => format!("a slice of {name}"),
                    Self::ResultSlice(name) => {
                        format!("a slice of what {name} returned a reference to")
                    }
                    Self::LocalSlice(name) => format!("a slice of {name}"),
                    Self::Literal => "a string literal".to_owned(),
                    Self::Constant => "a constant".to_owned(),
                })
                .collect::<Vec<_>>(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Change {
    Move,
    Assignment,
    End,
    Borrow,
    Reservation,
    /// For a reservation on a previous line, say which call has now begun.
    Activation(Option<String>),
    // The address in the operand can predate a new value of its base.
    Checked(String),
    Read,
    Update,
    SharedBorrow,
    /// A grouped mark dates the end of the formatting call.
    Formatting,
}

/// A written `&mut` excludes readers immediately. A reservation
/// permits them until the arguments have been evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum BorrowKind {
    Shared,
    Mutable,
    Reserved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Borrowing {
    pub kind: BorrowKind,
    /// The loan concerns `*r`, through the reference in r.
    pub through: bool,
}

/// Two loans on the same column can concern different places.
/// In particular, the formatter borrows r while push waits on *r.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BorrowedPlace {
    Binding,
    Referent,
}

/// The place that is still restricted after the return. Whether
/// this happens on every visit is independent of the return itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Remaining {
    pub place: BorrowedPlace,
    pub coverage: Coverage,
}

impl Remaining {
    fn explain(self, owner: &str) -> String {
        let verb = if self.coverage.possible() {
            "may still be"
        } else {
            "is still"
        };
        format!("{} {verb} borrowed", self.place.label(owner))
    }
}

impl BorrowedPlace {
    fn label(self, owner: &str) -> String {
        match self {
            Self::Binding => owner.into(),
            Self::Referent => format!("what {owner} points to"),
        }
    }
}

impl Borrowing {
    pub const SHARED: Self = Self {
        kind: BorrowKind::Shared,
        through: false,
    };

    pub fn direct_shared(&self) -> bool {
        *self == Self::SHARED
    }
    fn adjective(self) -> &'static str {
        match self.kind {
            BorrowKind::Shared => "immutable",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutable",
        }
    }
    fn action(self, owner: &str) -> String {
        let how = match self.kind {
            BorrowKind::Shared => "immutably",
            BorrowKind::Mutable | BorrowKind::Reserved => "mutably",
        };
        if self.through {
            format!("{how} reborrows {}", self.target(owner))
        } else {
            format!("borrows {owner} {how}")
        }
    }
    pub fn place(self) -> BorrowedPlace {
        if self.through {
            BorrowedPlace::Referent
        } else {
            BorrowedPlace::Binding
        }
    }
    pub(super) fn target(self, owner: &str) -> String {
        self.place().label(owner)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ElementLoans {
    pub names: Vec<String>,
    pub owners: Vec<String>,
}

/// Declaration or written call, even if a second call has
/// exactly the same spelling. These keys agree across visits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum KeptBy {
    Construction(usize),
    Name(usize),
    Call(usize),
    Result,
}

/// Increasingly general descriptions. A lifetime requirement
/// need not be accompanied by the corresponding address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Need {
    Address,
    Derived,
    Lifetime,
    Enclosed,
    /// The lifetime on entry. This can subsume a need on
    /// the current value of this very parameter.
    Input,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Keeper {
    pub by: KeptBy,
    pub name: String,
    pub need: Need,
    /// Call supplying the value on every supporting arrival.
    /// A lifetime requirement alone cannot identify a supplier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// All the keepers here require this mode on the same visits.
/// A separate reservation can coexist with immutable borrows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Restriction {
    pub access: Borrowing,
    pub holders: Vec<Keeper>,
    pub coverage: Coverage,
}

/// The explanation is an obligation, even if the input is Copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Repetition {
    Dropped,
    Evaluated,
    Kept,
    Clones { count: u128, source: Option<String> },
    CloneForLength,
    LengthOnly,
    DropIfEmpty,
}

/// Only a construction with checked contents can claim a particular
/// variant or an empty vector. An arbitrary call result has just a type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Product {
    Plain(Kind),
    Variant(Kind, String),
    EmptyVector(Kind),
    List(Kind, usize),
    Repeat {
        vector: Kind,
        element: Kind,
        length: Option<u128>,
        effect: Repetition,
    },
}

fn with_length(vector: &Kind, n: u128) -> String {
    match n {
        0 => format!("an empty {}", vector.spelling()),
        1 => format!("{} with one element", vector.noun()),
        _ => format!("{} with {n} elements", vector.noun()),
    }
}

impl Product {
    pub fn ty(&self) -> &Kind {
        match self {
            Self::Plain(t)
            | Self::Variant(t, _)
            | Self::EmptyVector(t)
            | Self::List(t, _)
            | Self::Repeat { vector: t, .. } => t,
        }
    }

    fn noun(&self) -> String {
        match self {
            Self::Plain(t) => t.noun(),
            Self::Variant(t, v) => format!("{} ({v})", t.noun()),
            Self::EmptyVector(t) => format!("an empty {}", t.spelling()),
            Self::List(t, n) => with_length(t, *n as u128),
            Self::Repeat {
                vector,
                element,
                length,
                effect,
            } => {
                use Repetition::*;
                let mut text = length.map_or_else(|| vector.noun(), |n| with_length(vector, n));
                match effect {
                    Dropped => text.push_str(". vec! drops the supplied value"),
                    Evaluated => text.push_str(". vec! still evaluates the value once"),
                    Kept => text.push_str(". vec! keeps the supplied value"),
                    Clones { count, source } => {
                        let name = source.as_deref().unwrap_or(match element {
                            Kind::Value(Ground::String) => "the supplied String",
                            Kind::Shared(_) => "the supplied reference",
                            _ => "the supplied value",
                        });
                        let copies = match count {
                            1 => "One of them is a clone".into(),
                            2 => "Two of them are clones".into(),
                            count => format!("{count} of them are clones"),
                        };
                        text.push_str(&format!(". {copies} of {name}"));
                    }
                    CloneForLength if *element == Kind::STRING => text.push_str(". At length zero, vec! drops the String. Otherwise it keeps the String and clones it for the other positions"),
                    CloneForLength if element.needs_drop() => text.push_str(". At length zero, vec! drops the supplied value. Otherwise it keeps that value and clones it for the other positions"),
                    CloneForLength => text.push_str(". For a nonempty list, vec! keeps the supplied value and clones it for the other positions"),
                    LengthOnly => (),
                    DropIfEmpty => text.push_str(". At length zero, vec! drops the supplied value"),
                }
                text
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Supply {
    Address {
        owner: String,
        access: Borrowing,
        weakened: bool,
    },
    Through(Pointee),
    Move(String),
    Copy(String),
    Call(String, Kind),
    Reference {
        call: String,
        mutable: bool,
        slice: bool,
        element: Option<CopiedElement>,
        owners: Vec<String>,
        alternatives: Vec<Vec<String>>,
    },
    Calculation,
    Value,
    Block,
    Unit,
    Built(usize, Kind),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Assembly {
    Binding(String),
    Number(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Delivery {
    Through(Pointee),
    Named(String),
    Replace(String),
    Call(String),
    Caller,
    Unused,
}

/// The bracket expression can be omitted for a key containing a block
/// or another test. Its exact tokens remain linked on the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ElementUse {
    Scalar(Option<String>),
    Copy(String),
    Binding(String),
    Argument(String),
    Caller,
    Part,
    Unused,
}

impl ElementUse {
    pub fn reads_reference(&self) -> bool {
        !matches!(self, Self::Scalar(_) | Self::Copy(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CopiedElement {
    pub owner: String,
    pub expression: Option<String>,
    pub use_as: ElementUse,
    pub as_slice: bool,
}

/// Where a successful reference result goes. This is independent
/// of the input lifetimes required by the result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Receipt {
    Binding(String),
    Part,
    Element(CopiedElement),
    Argument(String),
    Caller,
    Unused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ResultForm {
    Original,
    Mutable,
    SharedReborrow,
    Into(String),
    Through(String),
    Converted,
}

/// The input arrow precedes any choice that can change its last use.
/// In that case the separate end marks give the dates on each path.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum BorrowDate {
    End(usize),
    /// The old referent can still be required after this write.
    Reassigned {
        assignment: usize,
    },
    AtChoice {
        line: usize,
    },
    /// The function returns a reference requiring this loan.
    Return,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ResultUse {
    Direct,
    Slice,
    SharedReborrow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Continuation {
    pub delivery: ResultUse,
    pub to: Receipt,
    pub until: BorrowDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pointee {
    pub element: bool,
    pub pointer: String,
    pub owner: Option<String>,
    pub alternatives: Vec<Referent>,
}
impl Pointee {
    fn options(&self) -> String {
        if self.alternatives.is_empty() {
            String::new()
        } else {
            format!(" ({})", Referent::alternatives(&self.alternatives))
        }
    }
    fn copied(&self, dest: &str) -> String {
        let r = &self.pointer;
        if self.element {
            return format!("One element is copied{dest} through {r}{}", self.options());
        }
        match &self.owner {
            Some(x) => format!("{x} is copied{dest} through {r}"),
            None => format!("What {r} points to{} is copied{dest}", self.options()),
        }
    }
    fn receive(&self, verb: &str, drop: bool) -> String {
        let r = &self.pointer;
        let target = match &self.owner {
            Some(x) => format!("{x} through {r}"),
            None => format!("what {r} points to{}", self.options()),
        };
        let transfer = format!("{verb} into {target}.");
        if drop {
            replacement(self.owner.as_deref(), transfer)
        } else {
            transfer
        }
    }
}

// A combined claim orders the destruction and the installation.
// Its supplier may already have moved out of the source binding.
fn replacement(owner: Option<&str>, transfer: String) -> String {
    let place = owner.map_or_else(String::new, |x| format!(" of {x}"));
    format!("The old value{place} is dropped. Then {transfer}")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ReadFor {
    Transfer(To),
    Test,
    Calculation,
    Assignment,
    Unused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum WriteFrom {
    Binding(String),
    Through(Pointee),
    Call(String),
    Literal,
    Calculation,
    Saved(String),
    Choice(&'static str),
    Value(String),
}

/// The names holding shared references and the number of
/// distinct borrows they keep. Copies need not add a borrow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Readers {
    Present {
        holders: Vec<String>,
        /// At least one name imposes a lifetime without holding
        /// that address on this visit.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        lifetime: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        carried: bool,
        loans: usize,
    },
    /// Qualify each distinct set of holders on its own support.
    /// Even when both names are certain, copying can make the
    /// number of distinct loans vary from one arrival to another.
    Across {
        groups: Vec<(Coverage, Vec<String>)>,
    },
}

/// The result an extra use would depend on. A subscript has
/// no written call whose signature the student could consult.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WouldKeep {
    pub signature: Option<String>,
    pub owners: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Vec<String>>,
}

impl WouldKeep {
    fn sentence(&self, name: &str, old: bool) -> String {
        let what = if old { "that value" } else { name };
        let prefix = match &self.signature {
            Some(call) => format!(" By {call}’s signature, using"),
            None => " Using".into(),
        };
        let needs = requirements(&self.owners, &self.alternatives, true);
        format!("{prefix} {what}{needs}.")
    }
}

/// One explanation at an insertion point. The accompanying
/// permissions determine which edits the explanation can offer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Line {
    Joined(Join, Option<(String, String)>),
    Empty(String),
    Reference(String, Referent),
    MutableReference(String, Referent),
    Borrowed {
        owner: String,
        restrictions: Vec<Restriction>,
        #[serde(skip_serializing_if = "Option::is_none")]
        via: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        elements: Vec<ElementLoans>,
        several: bool,
        until: Vec<usize>,
        hidden: Option<(String, String)>,
    },
    Invalid {
        /// A lifetime needed by this value, possibly via later uses.
        carried: bool,
        through: bool,
        via: Option<WouldKeep>,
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
    Full(String, Kind),
    Lost {
        name: String,
        line: usize,
    },
}

/// One fact inside an expression. This vocabulary has neither
/// permissions nor an edit position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Stretch {
    Parameter(Kind),
    Full(Kind),
    Receiving(Kind),
    Waiting {
        name: String,
        keyword: &'static str,
    },
    WaitingToStore {
        pointer: String,
        keyword: &'static str,
    },
    Subject {
        call: String,
        keyword: &'static str,
    },
    Building,
    Empty,
    Moved {
        moves: Movement,
        call: Option<String>,
    },
    Borrow {
        access: Borrowing,
        until: Vec<usize>,
    },
    Reserved {
        continues: bool,
        through: bool,
        call: String,
    },
    Conflict(Conflicts),
    Temporary(usize),
    ForCaller {
        mutable: bool,
    },
    Returning,
}

fn holding(x: &str, ty: &Kind) -> String {
    format!("{x} {} {}.", ty.possession(), ty.at_gap())
}

impl Stretch {
    fn possible(&self, x: &str) -> String {
        match self {
            Self::ForCaller { mutable } => {
                let mode = if *mutable { "mutably" } else { "immutably" };
                format!("On some paths, what {x} points to is borrowed {mode} for the caller.")
            }
            Self::Moved { moves, .. } => format!("{}.", moves.explain(x, false)),
            Self::Empty => format!("{x} may have no value yet."),
            Self::Borrow { access, until } => {
                let kind = if access.kind == BorrowKind::Shared {
                    "an immutable"
                } else {
                    "a mutable"
                };
                format!(
                    "On some paths {kind} borrow of {} ends {}.",
                    access.target(x),
                    dates(until)
                )
            }
            Self::Reserved { through, call, .. } => {
                let what = if *through {
                    format!("what {x} points to")
                } else {
                    x.to_owned()
                };
                format!("{call} may have reserved a mutable borrow of {what}.")
            }
            Self::Conflict(facts) => {
                format!("{}, so {x} may no longer be usable.", facts.explain(true))
            }
            Self::Receiving(ty) => {
                format!("On some paths this assignment gives {x} {}.", ty.at_gap())
            }
            _ => unreachable!("different roles on one column"),
        }
    }

    fn say(&self, x: &str) -> String {
        match self {
            Self::Parameter(ty) => format!("{x} is a parameter of type {}.", ty.spelling()),
            Self::Full(ty) => holding(x, ty),
            Self::Receiving(ty) => format!("This assignment gives {x} {}.", ty.at_gap()),
            Self::Waiting { name, keyword } => {
                format!("The {keyword} result is waiting for the assignment to {name}.")
            }
            Self::WaitingToStore { pointer, keyword } => {
                format!("The {keyword} result is waiting for the write through {pointer}.")
            }
            Self::Subject { call, keyword } => {
                format!("The {keyword} still holds the result of {call}.")
            }
            Self::Building => format!("The value for {x} is still being built."),
            Self::Empty => format!("{x} has no value yet."),
            Self::Moved { moves, call } => {
                let to = call
                    .as_ref()
                    .map_or(String::new(), |f| format!(" into {f}"));
                format!(
                    "{x} moved{to} {}. It has no value here.",
                    dates(&moves.lines)
                )
            }
            Self::Borrow { access, until } => {
                let kind = if access.kind == BorrowKind::Shared {
                    "immutable"
                } else {
                    "mutable"
                };
                format!(
                    "This {kind} borrow of {} ends {}.",
                    access.target(x),
                    dates(until)
                )
            }
            Self::Reserved {
                through,
                call,
                continues,
            } => {
                let what = if *through {
                    format!("what {x} points to")
                } else {
                    x.to_owned()
                };
                if *continues {
                    format!("{call} reserves a mutable borrow of {what}. Reads are still allowed until the call starts.")
                } else {
                    format!("{call} reserves a mutable borrow of {what}. That borrow ends when {call} returns.")
                }
            }
            Self::Conflict(facts) => format!(
                "{}. A borrow needed to use {x} can’t extend this far.",
                facts.explain(true)
            ),
            Self::Temporary(end) => format!("The value in {x} is dropped on L{end}."),
            Self::ForCaller { mutable } => {
                let mode = if *mutable { "mutably" } else { "immutably" };
                format!("What {x} points to is borrowed {mode} for the caller.")
            }
            Self::Returning => format!("{x} goes out of scope as the function returns."),
        }
    }
}

/// Order with respect to the proposed use. Events on disjoint
/// arms have no relative order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Relative {
    Before,
    After,
    Apart,
}

/// One written occurrence. Its support is independent of how
/// many times it serves as the first obstacle, even on one row.
/// Keep the subject, verb and date with that support.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Act {
    pub owner: String,
    pub declaration: usize,
    pub through: bool,
    pub change: Change,
    pub site: usize,
    pub line: usize,
    pub visits: u64,
    pub order: Relative,
}

/// One entry for each arrival on which the reference has lost
/// its use. The statement can be about a larger set of arrivals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Conflicts {
    pub arrivals: u64,
    pub acts: Vec<Act>,
}

impl Conflicts {
    pub fn is_empty(&self) -> bool {
        self.acts.is_empty()
    }
}

/// The arm containing the obstacle at the unique choice
/// separating it from the proposed use. Its entrance can
/// precede further choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Other {
    pub kind: Alternative,
    pub entrances: u64,
}

/// One counterexample suffices for the refusal. Each act in its
/// explanation must supply its own evidence. Only the witnesses
/// connect this particular issue to this particular obstacle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Extension {
    pub arrivals: u64,
    pub witnesses: u64,
    pub issue: Act,
    pub conflict: Option<Act>,
    pub other: Option<Other>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Default)]
pub struct Across {
    pub name: String,
    pub targets: Vec<Referent>,
    pub restrictions: Vec<Restriction>,
    pub until: Vec<usize>,
    pub several: bool,
    pub moves: Option<Movement>,
    pub empty: bool,
    pub obstacles: Conflicts,
    pub extension: Option<Extension>,
    /// An extra use would depend on the same return on every visit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<WouldKeep>,
    // A move on one arm and a restriction on the other account
    // for every arrival, with no third possibility.
    pub opposite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Join {
    Across(Box<Across>),
    MaybeEmpty(String),
    Unavailable {
        name: String,
        moves: Movement,
        empty: bool,
    },
}

/// Why the sentence about a last use is true. A new
/// installation can make the *name* usable again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum NextValue {
    None,
    On(usize),
    Varies,
}

fn final_use(
    here: Option<Alternative>,
    names: &[String],
    row: Option<usize>,
    next: NextValue,
) -> String {
    let subject = conjunction(names);
    let verb = if names.len() == 1 {
        "isn’t"
    } else {
        "aren’t"
    };
    let prefix = qualifier(here);
    match next {
        NextValue::None => {
            let end = row.map_or_else(|| "any more".into(), |n| format!("after L{n}"));
            format!("{prefix}{subject} {verb} used {end}")
        }
        NextValue::On(n) => {
            format!("{prefix}{subject} isn’t used again before it gets a new value on L{n}")
        }
        NextValue::Varies => {
            let which = match (names.len(), here.is_some()) {
                (1, false) => "This value",
                (1, true) => "this value",
                (_, false) => "These values",
                (_, true) => "these values",
            };
            format!("{prefix}{which} of {subject} {verb} used again")
        }
    }
}

/// The body that supplies a selected result, including a literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum BranchName {
    IfBlock,
    ElseBranch,
    MatchArm,
}

/// A competing use can be written farther down in a different arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Alternative {
    Branch,
    Arm,
}

fn qualifier(here: Option<Alternative>) -> &'static str {
    match here {
        None => "",
        Some(Alternative::Arm) => "In this arm, ",
        Some(Alternative::Branch) => "In this branch, ",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Logical {
    And,
    Or,
}

impl Logical {
    pub fn continues(self) -> bool {
        self == Self::And
    }
}

/// The role of an input in the call as written. Argument numbers
/// start at one and count everything inside the parentheses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum CallInput {
    Receiver,
    OnlyArgument,
    Number(usize),
}

/// A format string can refer to the same input repeatedly
/// and can interleave captures with explicit arguments.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum CallInputs {
    Positions(Vec<CallInput>),
    Formatted(Vec<String>),
}

/// A lifetime can keep a borrow until a call returns without
/// the actual address ever being supplied to that call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum EndCause {
    Assembly(usize),
    Call(String),
    Unused(String),
    AfterCopy,
    AfterReading,
    Last {
        names: Vec<String>,
        here: Option<Alternative>,
        line: Option<usize>,
        next: NextValue,
    },
    Reassigned(Option<String>),
    Lifetime,
}

/// On leaving an intermediate pointer, distinguish a statement
/// about its object from an extra reason on fewer arrivals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Survival {
    Certain {
        /// Every group is one possibility. Every name in it stays borrowed.
        owners: Vec<Vec<Option<String>>>,
        used: bool,
    },
    /// The possibility concerns which value, if any, p
    /// pointed to. A named object may be needed either way.
    Possible(String),
    Reason,
}

impl Survival {
    fn explain(&self, held: &[String], waiting: &[String]) -> String {
        let mut parts = Vec::new();
        let subject = match self {
            Self::Certain { owners, .. } => {
                let groups: Vec<Vec<_>> = owners
                    .iter()
                    .map(|group| {
                        group
                            .iter()
                            .map(|name| {
                                name.clone()
                                    .unwrap_or_else(|| "a value borrowed from the caller".into())
                            })
                            .collect()
                    })
                    .collect();
                if groups.iter().any(|g| g.len() > 1) {
                    if let [group] = &groups[..] {
                        format!("{} stay borrowed", conjunction(group))
                    } else {
                        format!("Rust{}", requirements(&[], &groups, false))
                    }
                } else if owners.len() == 1 && owners[0] == [None] {
                    "What it pointed to stays borrowed".to_owned()
                } else {
                    format!(
                        "{} stays borrowed",
                        disjunction(&groups.into_iter().flatten().collect::<Vec<_>>())
                    )
                }
            }
            Self::Possible(p) => format!("{p} may have pointed to a value still borrowed"),
            Self::Reason => "Rust may still need that value".into(),
        };
        if held.is_empty() {
            if *self != Self::Reason {
                parts.push(format!("{subject}."));
            }
        } else if matches!(self, Self::Certain { used: true, .. }) {
            let verb = if held.len() == 1 { "is" } else { "are" };
            parts.push(format!(
                "{subject}, because {} {verb} still used.",
                conjunction(held)
            ));
        } else {
            parts.push(format!("{subject} for {}.", conjunction(held)));
        }
        let verb = if matches!(self, Self::Certain { .. }) {
            "still needs"
        } else {
            "may still need"
        };
        for call in waiting {
            parts.push(format!("{call} {verb} the reference."));
        }
        parts.join(" ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Claim {
    OtherBinding(String),
    Between(String, Stretch),
    Possible(String, Stretch),
    AtBreak(Line, Permissions),
    IndirectCopy(Pointee, ReadFor),
    IndirectWrite(Pointee, Kind, WriteFrom),
    ForAssignment(String, bool),
    BorrowForAssignment(
        String,
        Borrowing,
        #[serde(skip_serializing_if = "std::ops::Not::not")] bool,
    ),
    Received(String, String),
    SavedCopy {
        pointer: String,
        owner: String,
    },
    Contribute {
        from: Supply,
        position: String,
        product: Product,
        assembly: Assembly,
    },
    Fresh(String, Product),
    ResultType(usize, Product),
    Finish {
        number: usize,
        ty: Kind,
        to: Delivery,
    },
    Borrow {
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        through_return: bool,
        slice: bool,
        access: Borrowing,
        weakened: bool,
        name: String,
        owner: String,
    },
    ReferenceResult {
        call: String,
        /// The method is implicit in a subscript.
        brackets: bool,
        to: Receipt,
        /// Owners required on every arrival.
        owners: Vec<String>,
        /// Remaining owner sets, one alternative per distinct
        /// obligation. The empty set makes the rest optional.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        alternatives: Vec<Vec<String>>,
        form: ResultForm,
    },
    CallBorrow {
        /// The caller passes a string slice of the borrowed owner.
        as_slice: bool,
        result: Option<Continuation>,
        argument: Option<CallInput>,
        access: Borrowing,
        readers: Option<Readers>,
        /// A storage end or a later use has its own end mark.
        separate_end: bool,
        weakened: bool,
        joined: bool,
        call: String,
        owner: String,
        still: Option<Remaining>,
    },
    Release {
        /// The same written arguments carry this loan on
        /// every paying visit, even if the issue varies.
        arguments: Option<CallInputs>,
        access: Borrowing,
        owner: String,
        why: EndCause,
        still: Option<Remaining>,
        /// Distinguish several ends of the same kind at this place.
        issued: Vec<usize>,
    },
    /// One named reference, two possible owners.
    OneReturn(String),
    SelectedEnd(String),
    Survives {
        how: Survival,
        held: Vec<String>,
        waiting: Vec<String>,
    },
    Read(String),
    Heading(String, Kind),
    Fixed(String),
    FixedReference(String),
    Scope(String, usize),
    Parameter(String, Kind),
    Empty(String),
    Test(String),
    Mention {
        name: String,
        reference: bool,
        pointer_moves: bool,
    },
    RightSide(Logical),
    SkipSide(Logical),
    Then,
    Else,
    Skip,
    Arm(usize),
    Assigned(String, Kind),
    ConstantReference(String),
    Provides {
        branch: BranchName,
        ty: Kind,
        call: Option<String>,
    },
    TestColumn {
        call: String,
        keyword: &'static str,
    },
    Tested {
        call: String,
        ty: Kind,
        keyword: &'static str,
    },
    TestEnd(String),
    StoreColumn {
        pointer: String,
        keyword: &'static str,
    },
    ResultColumn {
        name: String,
        keyword: &'static str,
        still: bool,
    },
    OldValue(String, Kind),
    AfterDrop(String),

    Install {
        name: String,
        keyword: &'static str,
        moved: bool,
    },
    Move(String, To),
    Copy(String, To),
    IndexKey(String),
    IndexRead(String),
    IndexThrough {
        name: String,
        index: String,
    },
    Bound {
        name: String,
        index: String,
        end: bool,
    },
    SliceRead(String, To),
    ReturnBorrow(String, Borrowing),
    FieldBorrow {
        place: String,
        as_slice: bool,
    },
    SameValue(String, String),
    OutOfBlock {
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        through_return: bool,
        source: String,
        name: String,
        loan: Option<Borrowing>,
    },
    FromBlock {
        name: String,
        line: usize,
    },
    UnusedCopy(String),
    UnusedMove(String),
    UnusedResult(String, Kind),
    Result(String, Kind, To),
    Return(Kind),
    Replaced(String, Kind),
    MaybeReplaced {
        name: String,
        ty: Kind,
        still: bool,
    },
    Leaves(String, Kind, Exit),
    Function(String),
    CallStarts(String),
    TemporaryEnd(Kind, usize),
}

fn conditional_drop(name: &str, ty: &Kind, still: bool, when: &str) -> String {
    let qualifier = if still { " still" } else { "" };
    if *ty == Kind::STRING {
        format!("If {name}{qualifier} owns a String, that String is dropped {when}.")
    } else {
        format!("If {name}{qualifier} has a value, that value is dropped {when}.")
    }
}

fn unavailable(name: &str, allowed: Permissions) -> String {
    let end = if allowed.offers_assignment() {
        " until you assign it a new value"
    } else {
        ""
    };
    format!("so you can’t use {name}{end}")
}

// A restriction on the current address can expire without any
// replacement. Keep the scope of this answer to the proposed use.
fn through_permission(owner: &str, allowed: Permissions) -> String {
    use super::answer::Through;
    match allowed.through().expect("permission through a pointer") {
        Through { write: true, .. } => format!("You can read or write through {owner}."),
        Through { read: true, .. } if allowed.offers_assignment() =>
            format!("You can reassign {owner} or read through it, but you can’t write through it or move it here."),
        Through { read: true, .. } =>
            format!("You can read through {owner}, but you can’t write through it or move it here."),
        _ if allowed.offers_assignment() =>
            format!("You can reassign {owner}, but you can’t move it or read or write through it here."),
        _ => format!("You can’t move {owner} or read or write through it here."),
    }
}

fn subject(owner: &str, through: bool) -> String {
    if through {
        format!("What {owner} points to")
    } else if let Some(rest) = owner.strip_prefix("the temporary ") {
        format!("The temporary {rest}")
    } else {
        owner.to_owned()
    }
}

// Each inner list names owners needed *together* on an arrival.
// An empty list records a visit needing only the common owners.
fn requirements(owners: &[String], alternatives: &[Vec<String>], extra_use: bool) -> String {
    let mut text = String::new();
    let verb = if extra_use { " would keep " } else { " keeps " };
    if !owners.is_empty() {
        text.push_str(verb);
        text.push_str(&conjunction(owners));
        text.push_str(" borrowed");
    }
    if !alternatives.is_empty() {
        let mixed = alternatives.iter().any(|set| set.len() > 1);
        let groups: Vec<_> = alternatives
            .iter()
            .filter(|set| !set.is_empty())
            .map(|set| conjunction(set))
            .collect();
        let optional = groups.len() < alternatives.len();
        text.push_str(match (owners.is_empty(), optional, extra_use) {
            (true, true, false) => " may keep ",
            (true, _, _) => verb,
            (false, true, false) => " and may also keep ",
            (false, true, true) => " and might also keep ",
            (false, false, false) => " and also keeps ",
            (false, false, true) => " and also keep ",
        });
        if mixed && groups.len() > 1 {
            text.push_str("either ");
            text.push_str(&groups.join(", or "));
        } else {
            text.push_str(&disjunction(&groups));
        }
        text.push_str(" borrowed");
        if extra_use && owners.is_empty() && optional {
            text.push_str(" on some paths");
        }
    }
    text
}

fn disjunction(list: &[String]) -> String {
    match list {
        [x] => x.clone(),
        [x, y] => format!("{x} or {y}"),
        [xs @ .., last] => format!("{}, or {last}", xs.join(", ")),
        [] => unreachable!("empty set of alternatives"),
    }
}

fn conjunction(list: &[String]) -> String {
    match list {
        [first] => first.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        [] => unreachable!(),
    }
}

fn end_of_borrow(
    owner: &str,
    access: Borrowing,
    why: &EndCause,
    still: Option<Remaining>,
    issued: &[usize],
    arguments: &Option<CallInputs>,
) -> String {
    let target = access.target(owner);
    let kind = access.adjective();
    let reason = match why {
        EndCause::Call(name) if access.kind == BorrowKind::Reserved => {
            return format!(
            "{name} borrows {target} mutably for the call. That borrow ends when {name} returns."
        )
        }
        EndCause::Unused(name) => format!("The result of {name} isn’t used, so "),
        EndCause::AfterCopy => "Rust has copied the element, so ".to_string(),
        EndCause::AfterReading => "The reference has been read, so ".to_string(),
        EndCause::Assembly(n) => format!("◇{n} is complete, so "),
        EndCause::Call(name) => format!("{name} has returned, so "),
        EndCause::Last {
            names,
            here,
            line,
            next,
        } => format!("{}, so ", final_use(*here, names, *line, *next)),
        EndCause::Lifetime => String::new(),
        EndCause::Reassigned(by) => {
            let which = match by {
                Some(name) => format!("made for {name}"),
                None => dates(issued),
            };
            return format!(
                "{owner} is reassigned, so the {kind} borrow {which} no longer restricts {owner}."
            );
        }
    };
    borrow_end(owner, &target, kind, &reason, issued, still, arguments)
}

fn borrow_end(
    owner: &str,
    target: &str,
    kind: &str,
    reason: &str,
    issued: &[usize],
    still: Option<Remaining>,
    arguments: &Option<CallInputs>,
) -> String {
    let article = match (issued.is_empty() && arguments.is_none(), reason.is_empty()) {
        (true, true) => "This",
        (true, false) => "this",
        (false, true) => "The",
        (false, false) => "the",
    };
    let mut end = format!("{reason}{article} {kind} borrow of {target}");
    if !issued.is_empty() {
        end.push(' ');
        end.push_str(&dates(issued));
    }
    match arguments {
        None => {}
        Some(CallInputs::Positions(positions)) => {
            end.push_str(" used for ");
            let mut rest = positions.as_slice();
            if let [CallInput::Receiver, after @ ..] = rest {
                end.push_str("the receiver");
                rest = after;
                if !rest.is_empty() {
                    end.push_str(" and ");
                }
            }
            if rest == [CallInput::OnlyArgument] {
                end.push_str("the argument");
            } else if !rest.is_empty() {
                end.push_str(if rest.len() == 1 {
                    "argument "
                } else {
                    "arguments "
                });
                let numbers = rest
                    .iter()
                    .map(|p| match p {
                        CallInput::Number(n) => n.to_string(),
                        _ => unreachable!("non-numbered argument in list"),
                    })
                    .collect::<Vec<_>>();
                end.push_str(&conjunction(&numbers));
            }
        }
        Some(CallInputs::Formatted(names)) => {
            end.push_str(" used to format ");
            end.push_str(&conjunction(names));
        }
    }
    end.push_str(" ends here");
    if let Some(place) = still {
        end.push_str(&format!(", but {}", place.explain(owner)));
    }
    end.push('.');
    end
}

fn dates(lines: &[usize]) -> String {
    match lines {
        [a] => format!("on L{a}"),
        [a, b] => format!("on L{a} or L{b}"),
        _ => format!(
            "on L{} or earlier",
            lines.last().expect("at least one date")
        ),
    }
}

impl Readers {
    fn explain(&self, target: &str, call: &str) -> String {
        match self {
            Self::Present {
                holders,
                loans,
                lifetime,
                carried,
            } => {
                let who = conjunction(holders);
                let verb = if holders.len() == 1 {
                    "borrows"
                } else {
                    "borrow"
                };
                let finish = match loans {
                    1 => "this immutable borrow ends".to_owned(),
                    2 => "both immutable borrows end".to_owned(),
                    n => format!("all {n} immutable borrows end"),
                };
                let reason = if *carried {
                    let verb = if holders.len() == 1 { "keeps" } else { "keep" };
                    format!("That’s allowed while {who} {verb} {target} borrowed, because")
                } else if *lifetime {
                    format!("Rust still needs {target} for {who}, but")
                } else {
                    format!("That’s allowed while {who} {verb} {target}, because")
                };
                format!("{reason} {finish} before {call} uses its mutable borrow.")
            }
            Self::Across { groups } => {
                let mut clauses = Vec::new();
                let mut possible = groups
                    .iter()
                    .filter(|(c, _)| c.possible())
                    .map(|(_, names)| names);
                let which = if possible.clone().next().is_some() {
                    "Any such borrow"
                } else {
                    "Each immutable borrow"
                };
                if let Some((_, certain)) = groups.iter().find(|(c, _)| !c.possible()) {
                    let mut text =
                        format!("Rust still needs {target} for {}", conjunction(certain));
                    if let Some(names) = possible.next() {
                        text.push_str(&format!(
                            ", and may also need it for {}",
                            conjunction(names)
                        ));
                    }
                    clauses.push(text);
                }
                for names in possible {
                    clauses.push(format!(
                        "Rust may still need {target} for {}",
                        conjunction(names)
                    ));
                }
                clauses.push(format!(
                    "{which} ends before {call} uses its mutable borrow."
                ));
                clauses.join(". ")
            }
        }
    }
}

impl Change {
    /// The visible clause for an activation without a named call
    /// is identical to that for a direct mutable borrow. Keep the
    /// distinct causes until the final grouping by phrase.
    pub fn phrase_key(&self) -> &Self {
        if matches!(self, Self::Activation(None) | Self::Reservation) {
            &Self::Borrow
        } else {
            self
        }
    }

    fn phrase(&self, possible: bool, subjects: usize, lines: &[usize]) -> String {
        let be = if possible {
            "been"
        } else if subjects == 1 {
            "was"
        } else {
            "were"
        };
        let verb = match self {
            Self::Move => "moved".to_owned(),
            Self::End if possible => "gone out of scope".to_owned(),
            Self::End => "went out of scope".to_owned(),
            Self::Assignment => format!("{be} reassigned"),
            Self::Borrow | Self::Activation(_) | Self::Reservation => {
                format!("{be} borrowed mutably")
            }
            Self::Checked(call) => format!("{be} checked for a mutable borrow when {call} started"),
            Self::Read => format!("{be} read"),
            Self::SharedBorrow => format!("{be} borrowed immutably"),
            Self::Formatting => format!("{be} borrowed immutably by the call that ended"),
            Self::Update => format!("{be} updated"),
        };
        let when = dates(lines);
        match self {
            Self::Activation(Some(call)) => {
                format!("{verb} once {call}’s arguments were ready, {when}")
            }
            _ => format!("{verb} {when}"),
        }
    }
}

impl Restriction {
    fn who(&self) -> String {
        let mut annotated = 0;
        let names = self
            .holders
            .iter()
            .map(|k| {
                if k.need == Need::Input {
                    format!("the lifetime of {}", k.name)
                } else if let Some(call) = k.from.as_ref().filter(|name| !name.ends_with(']')) {
                    annotated += 1;
                    format!("{} (from {call})", k.name)
                } else {
                    k.name.clone()
                }
            })
            .collect::<Vec<_>>();
        // Make it clear which holder got a value from the call.
        if self.access.kind == BorrowKind::Shared
            && self.holders.iter().all(|k| k.need < Need::Lifetime)
            && annotated > 0
            && annotated < names.len()
        {
            let (last, rest) = names.split_last().unwrap();
            format!("{}, and by {last}", rest.join(", by "))
        } else {
            conjunction(&names)
        }
    }

    fn borrowing(&self, owner: &str) -> String {
        let who = self.who();
        let shared = self.access.kind == BorrowKind::Shared;
        if self.access.kind == BorrowKind::Reserved {
            return format!(
                "{who} has reserved a mutable borrow of {}",
                self.access.target(owner)
            );
        }
        if !shared {
            if let [Keeper {
                name,
                from: Some(call),
                ..
            }] = self.holders.as_slice()
            {
                let place = self.access.target(owner);
                let effect = if self.coverage.possible() {
                    "may keep"
                } else {
                    "keeps"
                };
                return if call.ends_with(']') {
                    format!("Using {name} from {call} {effect} {place} borrowed mutably")
                } else {
                    format!("By {call}’s signature, using {name} {effect} {place} borrowed mutably")
                };
            }
        }
        let how = if shared { "immutably" } else { "mutably" };
        let weakest = self.holders.iter().map(|k| k.need).max().unwrap();
        if weakest == Need::Enclosed {
            let verb = match (self.coverage.possible(), self.holders.len()) {
                (true, _) => "may keep",
                (false, 1) => "keeps",
                _ => "keep",
            };
            let target = self.access.target(owner);
            return format!("{who} {verb} {target} borrowed {how}");
        }
        let relation = if weakest >= Need::Lifetime {
            "for"
        } else if !shared && (weakest == Need::Derived || self.holders.len() > 1) {
            "through"
        } else {
            "by"
        };
        let verb = match (self.coverage.possible(), relation == "by") {
            (false, true) => "is",
            (true, true) => "may be",
            (false, false) => "is still",
            (true, false) => "may still be",
        };
        format!(
            "{} {verb} borrowed {how} {relation} {who}",
            subject(owner, self.access.through)
        )
    }

    #[cfg(test)]
    pub(super) fn by(access: Borrowing, names: Vec<String>) -> Self {
        let holders = names
            .into_iter()
            .enumerate()
            .map(|(s, name)| Keeper {
                name,
                by: KeptBy::Name(s),
                need: Need::Address,
                from: None,
            })
            .collect();
        Self {
            access,
            holders,
            coverage: Coverage::LOCAL,
        }
    }
}

fn while_borrowed(owner: &str, limits: &[Restriction]) -> String {
    let when = limits
        .iter()
        .find(|r| r.access.kind == BorrowKind::Reserved)
        .map_or_else(
            || "While it’s borrowed".into(),
            |r| format!("Until {} begins", r.who()),
        );
    format!("{when}, you can only read {owner} or borrow it immutably.")
}

#[path = "words/across.rs"]
mod across;

impl Join {
    fn say(&self, allowed: Permissions, hidden: bool) -> String {
        use Join::*;
        match self {
            Across(facts) => facts.say(allowed, hidden),
            MaybeEmpty(x) if hidden => format!("{x} may have no value yet."),
            MaybeEmpty(x) => format!("{x} may have no value yet, {}.", unavailable(x, allowed)),
            Unavailable { name, moves, empty } => {
                let reason = moves.explain(name, *empty);
                if hidden {
                    format!("{reason}.")
                } else {
                    format!("{reason}, {}.", unavailable(name, allowed))
                }
            }
        }
    }
}

impl Line {
    fn say(&self, allowed: Permissions) -> String {
        use Line::*;
        let mutable = |name: &str, mut text: String| {
            if allowed.through().is_some_and(|t| t.read && t.write) {
                text.push_str(&format!(" You can read or write through {name}."));
            }
            text
        };
        match self {
            Joined(join, hidden) => {
                let mut words = join.say(allowed, hidden.is_some());
                if let Some((spelling, by)) = hidden {
                    words.push_str(&format!(" Here {spelling} means {by}."));
                }
                words
            }
            Empty(x) => Stretch::Empty.say(x),
            MutableReference(name, Referent::Reborrow(call)) => mutable(
                name,
                format!("{name} holds a mutable reborrow of the reference returned by {call}."),
            ),
            Reference(name, Referent::Element(owner, how)) => {
                let what = match how {
                    ElementRead::Copy => "an immutable reference copied out of",
                    ElementRead::Reference => "an immutable reference from",
                    ElementRead::Slice => "a string slice from",
                };
                format!("{name} holds {what} {owner}.")
            }
            Reference(name, Referent::Reborrow(call)) => {
                format!("{name} holds an immutable reborrow of the reference returned by {call}.")
            }
            MutableReference(name, Referent::Result(call)) => mutable(
                name,
                format!("{name} holds the mutable reference returned by {call}."),
            ),
            Reference(name, Referent::Result(call)) if call.ends_with(']') => {
                format!("{name} holds an immutable reference to {call}.")
            }
            Reference(name, Referent::Result(call)) => {
                format!("{name} holds the immutable reference returned by {call}.")
            }
            Reference(name, Referent::ResultSlice(call)) if call.ends_with(']') => {
                format!("{name} holds a slice of the String at {call}.")
            }
            Reference(name, Referent::ResultSlice(call)) => {
                format!("{name} holds a slice of the String that {call}’s result refers to.")
            }
            Reference(name, Referent::LocalSlice(owner)) => {
                format!("{name} is an immutable reference into {owner}.")
            }
            Reference(name, referent) | MutableReference(name, referent) => {
                let object = match referent {
                    Referent::Local(x) => x.clone(),
                    Referent::External(ty, _) => ty.noun(),
                    Referent::Literal => "a string literal".into(),
                    Referent::Constant => "a constant".into(),
                    Referent::Element(..)
                    | Referent::Reborrow(_)
                    | Referent::Result(_)
                    | Referent::ResultSlice(_)
                    | Referent::LocalSlice(_) => {
                        unreachable!()
                    }
                };
                if matches!(self, MutableReference(..)) {
                    mutable(name, format!("{name} is a mutable reference to {object}."))
                } else {
                    format!("{name} is an immutable reference to {object}.")
                }
            }
            Borrowed {
                owner,
                restrictions,
                via,
                elements,
                several,
                until,
                hidden,
            } => {
                let mut text = String::new();
                if let Some((spelling, by)) = hidden {
                    text.push_str(&format!(
                        "{owner} has a value, but here {spelling} means {by}. "
                    ));
                }
                for r in restrictions {
                    text.push_str(&r.borrowing(owner));
                    if let Some(list) = via {
                        text.push_str(&format!(
                            " because Rust uses one lifetime for the elements of {list}"
                        ));
                    }
                    if r.access.kind == BorrowKind::Mutable
                        && !r.access.through
                        && hidden.is_none()
                        && !allowed.read()
                    {
                        text.push_str(&format!(", so you can’t use {owner} here"));
                    }
                    text.push_str(". ");
                }
                let end = if *several {
                    "The last of these borrows"
                } else {
                    "This borrow"
                };
                if until.is_empty() {
                    text.push_str(&format!("{end} stays active through the return."));
                } else {
                    text.push_str(&format!("{end} ends {}.", dates(until)));
                }
                for item in elements {
                    text.push_str(&format!(
                        " {} stay borrowed while {} is used.",
                        conjunction(&item.owners),
                        disjunction(&item.names)
                    ));
                }
                if hidden.is_none() {
                    if restrictions[0].access.through {
                        text.push(' ');
                        text.push_str(&through_permission(owner, allowed));
                    } else if allowed.read() {
                        text.push(' ');
                        text.push_str(&while_borrowed(owner, restrictions));
                    }
                }
                text
            }
            Invalid {
                carried,
                through,
                via,
                name,
                owner,
                cause,
                line,
                hidden,
            } => {
                if *carried {
                    let conflict = match cause {
                        Change::Move => "the move",
                        Change::Assignment => "the assignment",
                        Change::End => "the end of its scope",
                        Change::Borrow => "the mutable borrow",
                        Change::Activation(_) => "the start of the mutable borrow",
                        Change::Checked(_) => "the check for a mutable borrow",
                        Change::Reservation => "the reservation of a mutable borrow",
                        Change::Read => "the read",
                        Change::Formatting => "the call, which ends",
                        Change::SharedBorrow => "the immutable borrow",
                        Change::Update => "the update",
                    };
                    let what = if *through {
                        format!("what {owner} points to")
                    } else {
                        owner.clone()
                    };
                    let mut text=format!("Using {name} here would keep {what} borrowed across {conflict} on L{line}.");
                    if allowed.offers_assignment() {
                        text.push_str(&format!(" You can assign {name} a new value."));
                    }
                    if let Some((spelling, by)) = hidden {
                        text.push_str(&format!(" Here {spelling} means {by}."));
                    }
                    return text;
                }
                let change = match cause {
                    Change::Activation(Some(method)) if !through => {
                        format!("{method} borrowed {owner} mutably once its arguments were ready, on L{line}")
                    }
                    _ => format!(
                        "{} {}",
                        subject(owner, *through),
                        cause.phrase(false, 1, &[*line])
                    ),
                };
                let old = via.is_some() && allowed.offers_assignment();
                let detail = via
                    .as_ref()
                    .map_or_else(String::new, |why| why.sentence(name, old));
                let mut sentence = format!("{change}, so you can’t use {name}");
                if old {
                    sentence.push_str("’s old value");
                } else if allowed.offers_assignment() {
                    sentence.push_str(" until you assign it a new value");
                }
                if let Some((spelling, by)) = hidden {
                    sentence.push_str(&format!(", and here {spelling} means {by}"));
                }
                sentence.push('.');
                sentence.push_str(&detail);
                sentence
            }
            Full(x, ty) => holding(x, ty),
            Lost { name, line } => {
                format!("{name} moved on L{line}, {}.", unavailable(name, allowed))
            }
            Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                let before = match value {
                    Hidden::Full => "has a value, but".to_owned(),
                    Hidden::Empty => "has no value, and".to_owned(),
                    Hidden::Moved(line) => format!("moved on L{line}, and"),
                };
                format!("{name} {before} here {spelling} means {by}.")
            }
        }
    }
}

fn duration(mut text: String, through_return: bool) -> String {
    if through_return {
        text.push_str(" This borrow stays active through the return.");
    }
    text
}

impl Claim {
    pub fn say(&self) -> String {
        use Claim::*;
        match self {
            AtBreak(line, allowed) => line.say(*allowed),
            OtherBinding(x) => format!("Here {x} means another variable."),
            Between(x, fact) => fact.say(x),
            Possible(x, fact) => fact.possible(x),
            IndirectCopy(purpose, use_of_copy) => match use_of_copy {
                ReadFor::Transfer(to) => {
                    format!("{}.", purpose.copied(&format!(" {}", to.phrase())))
                }
                ReadFor::Test => format!("{} for this test.", purpose.copied("")),
                ReadFor::Calculation => format!("{} for this calculation.", purpose.copied("")),
                ReadFor::Assignment => format!("{} before the assignment.", purpose.copied("")),
                ReadFor::Unused => format!("{} and the copy isn’t kept.", purpose.copied("")),
            },
            IndirectWrite(target, ty, from) => {
                let drop = ty.needs_drop();
                let how = match from {
                    WriteFrom::Binding(y) | WriteFrom::Value(y) if drop => {
                        format!("the value from {y} moves")
                    }
                    WriteFrom::Binding(y) if ty.moves() => format!("{y} moves"),
                    WriteFrom::Binding(y) => format!("{y} is copied"),
                    WriteFrom::Call(f) if drop => format!("the result of {f} moves"),
                    WriteFrom::Through(p) => p.copied(""),
                    WriteFrom::Call(f) if ty.moves() => format!("{f} moves {}", ty.noun()),
                    WriteFrom::Call(f) => format!("The result of {f} goes"),
                    WriteFrom::Literal => "This value goes".into(),
                    WriteFrom::Calculation => "The result of this calculation goes".into(),
                    WriteFrom::Saved(q) => format!("The copy read through {q} goes"),
                    WriteFrom::Choice(keyword) => {
                        let article = if drop { "the" } else { "The" };
                        let verb = if ty.moves() { "moves" } else { "goes" };
                        format!("{article} result of the {keyword} expression {verb}")
                    }
                    WriteFrom::Value(q) => format!("The value from {q} goes"),
                };
                target.receive(&how, drop)
            }
            BorrowForAssignment(x, access, through_return) => duration(format!("This assignment {}.", access.action(x)), *through_return),
            ForAssignment(x, true) => format!("{x} moves out for this assignment."),
            ForAssignment(x, false) => format!("{x} is copied for this assignment."),
            Received(from, name) => format!("The value from {from} goes into {name}."),
            SavedCopy { pointer, owner } => {
                format!("The copy read through {pointer} goes into {owner}.")
            }
            Contribute {
                from,
                position,
                product,
                assembly,
            } => {
                let recipient = match assembly {
                    Assembly::Binding(name) => match product {
                        Product::Variant(_, v) => format!("{name} ({position} of {v})"),
                        _ => format!("{name} ({position})"),
                    },
                    Assembly::Number(n) => {
                        format!("◇{n}, a new {} ({position})", product.ty().spelling())
                    }
                };
                let verb = |ty: &Kind| if ty.moves() { "moves" } else { "goes" };
                let action = match from {
                    Supply::Address { owner, access, weakened } => {
                        let target = access.target(owner);
                        if *weakened {
                            format!("{} is borrowed mutably. An immutable reference goes", subject(owner, access.through))
                        } else if access.kind == BorrowKind::Shared {
                            format!("An immutable reference to {target} goes")
                        } else {
                            format!("A mutable reference to {target} goes")
                        }
                    }
                    Supply::Through(p) => p.copied(""),
                    Supply::Move(x) => format!("{x} moves"),
                    Supply::Copy(x) => format!("{x} is copied"),
                    Supply::Call(f, ty) => format!("The result of {f} {}", verb(ty)),
                    Supply::Reference{element:Some(copy),..}=>{
                        let what = if copy.as_slice { "A string slice" } else { "An immutable reference" };
                        format!("{what} from {} goes", copy.expression.as_ref().unwrap_or(&copy.owner))
                    }
                    Supply::Reference{call,mutable,slice,..}=>{
                        let what=if *slice {"A slice through the reference"}else if *mutable {"The mutable reference"}else{"The immutable reference"};
                        format!("{what} from {call} {}",if *mutable {"moves"}else{"goes"})
                    }
                    Supply::Calculation => "The result of this calculation goes".into(),
                    Supply::Value => "This value goes".into(),
                    Supply::Block => "The result of this block goes".into(),
                    Supply::Unit => "The unit value () goes".into(),
                    Supply::Built(n, ty) => format!("◇{n} is complete. It {}", verb(ty)),
                };
                let mut text=if matches!(product, Product::Repeat {..}) {
                    format!("{action} into vec! for {recipient}.")
                } else {
                    format!("{action} into {recipient}.")
                };
                if let Supply::Reference{owners, alternatives, element:None,..}=from {
                    if !owners.is_empty() || !alternatives.is_empty() {
                        text.push_str(" Using it");
                        text.push_str(&requirements(owners, alternatives, false));
                        text.push('.');
                    }
                }
                text
            }
            Fresh(x, p) => format!("{x} now {} {}.", p.ty().possession(), p.noun()),
            ResultType(n, p) => format!("◇{n} is {}.", p.noun()),
            Finish { number, ty, to } => {
                let complete = format!("◇{number} is complete.");
                let verb = if ty.moves() { "moves" } else { "goes" };
                match to {
                    Delivery::Through(p) => {
                        p.receive(&format!("◇{number} {verb}"), ty.needs_drop())
                    }
                    Delivery::Named(x) => format!("{complete} It {verb} into {x}."),
                    Delivery::Replace(x) => {
                        replacement(Some(x), format!("◇{number} moves into {x}."))
                    }
                    Delivery::Call(f) => format!("{complete} It {verb} to {f}."),
                    Delivery::Caller => format!("{complete} It {verb} to the caller."),
                    Delivery::Unused => format!("◇{number} is complete and isn’t kept."),
                }
            }
            Heading(x, ty) => {
                let action = if ty.moves() { "moved" } else { "copied" };
                let mut title = format!("{x}: {}, which can be {action}.", ty.spelling());
                if let Kind::Mutable(t) | Kind::Shared(t) = ty {
                    if !matches!(t, Ground::Str | Ground::Slice(_)) {
                        let value = Kind::Value(t.clone());
                        if value.moves() {
                            title
                                .push_str(&format!(" You can’t move the {} out of *{x}.", t.spelling()))
                        } else {
                            title.push_str(&format!(" *{x} is {}, so reading it makes a copy.", t.noun()))
                        }
                    }
                }
                title
            }
            Scope(x, row) => format!("{x} comes into scope after the ; on L{row}."),
            Fixed(x) => format!("{x} isn’t mut, so you can’t reassign it or borrow it mutably."),
            FixedReference(x) => format!(
                "{x} isn’t mut, so you can’t reassign it. The mut in &mut is for writing through {x}."
            ),
            Parameter(x, ty) if ty.is_mutable_reference() => {
                format!("The caller passes {} as {x}.", ty.noun())
            }
            Parameter(x, ty) => {
                let action = if ty.moves() { "moves" } else { "copies" };
                format!("The caller {action} {} into {x}.", ty.noun())
            }
            Borrow {
                name,
                owner,
                access,
                slice,
                weakened,
                through_return,
            } => {
                let how = if *slice { " as a string slice" } else { "" };
                let text = if *weakened {
                    let from = subject(owner, access.through);
                    format!("{from} is borrowed mutably, and {name} is an immutable reference to it.")
                } else {
                    format!("{name} {}{how}.", access.action(owner))
                };
                duration(text, *through_return)
            }
            CallBorrow {
                as_slice,
                argument,
                readers,
                separate_end,
                weakened,
                call,
                owner,
                result,
                access,
                joined,
                still,
            } => {
                let how = if *as_slice { " as a string slice" } else { "" };
                let position = match argument {
                    None => String::new(),
                    Some(CallInput::Receiver) => " as its receiver".into(),
                    Some(CallInput::OnlyArgument) => " for its argument".into(),
                    Some(CallInput::Number(n)) => format!(" for argument {n}"),
                };
                let reserved = access.kind == BorrowKind::Reserved && !joined;
                let target = access.target(owner);
                let reservation = || {
                    let reason = match readers {
                        None => "The reservation still allows reads.".to_owned(),
                        Some(earlier) => earlier.explain(&target, call),
                    };
                    format!("{call} reserves a mutable borrow of {target}. {reason}")
                };
                if let Some(Continuation {
                    to,
                    until,
                    delivery,
                }) = result
                {
                if let Receipt::Element(copy) = to {
                            let expr = copy.expression.as_deref().unwrap_or("this access");
                            let object = subject(owner, access.through);
                    let end = match until {
                        BorrowDate::Reassigned { assignment } => format!("From the assignment on L{assignment}, this borrow no longer restricts {owner}"),
                        BorrowDate::AtChoice { line } => format!("The borrow is still active at the test on L{line}"),
                        BorrowDate::End(_) if copy.use_as.reads_reference() => "This borrow ends once the reference is read".into(),
                            BorrowDate::End(_) => "This borrow ends once the element is copied".into(),
                        BorrowDate::Return => unreachable!("a copy releases the list"),
                    };
                    return format!("{object} is borrowed immutably for {expr}. {end}.");
                        }
                            if call.ends_with(']') {
                        let target = access.target(owner);
                        let action = match to {
                        Receipt::Binding(name) | Receipt::Argument(name) if *delivery == ResultUse::Slice => {
                            format!("Rust borrows {target} immutably to take a slice of {call} for {name}")
                        }
                            Receipt::Binding(name) => format!("{name} borrows {target} immutably through {call}"),
                            Receipt::Argument(outer) => format!("Rust borrows {target} immutably through {call} for {outer}"),
                            Receipt::Element(_) => unreachable!("handled as a copy"),
                            Receipt::Part => format!("Rust borrows {target} immutably through {call}. The reference becomes part of the new value"),
                            Receipt::Unused => return format!("Rust borrows {target} immutably for {call}. The reference isn’t used."),
                        Receipt::Caller => format!("Rust borrows {target} immutably through {call}"),
                        };
                        return match until {
                            BorrowDate::End(row) => format!("{action}. This borrow ends on L{row}."),
                            BorrowDate::Reassigned { assignment } => format!("{action}. From the assignment on L{assignment}, this borrow no longer restricts {owner}."),
                        BorrowDate::AtChoice { line } => format!("{action}. The borrow is still active at the test on L{line}."),
                        BorrowDate::Return => format!("{action}. This borrow stays active through the return."),
                        };
                    }
                    let sent = match to {
                        Receipt::Element(_) => unreachable!("expected an indexed element"),
                    Receipt::Part => "becomes part of the new value".into(),
                        Receipt::Binding(name) => format!("goes to {name}"),
                        Receipt::Argument(outer) => format!("is passed to {outer}"),
                        Receipt::Unused if reserved => return format!("{} Its mutable borrow lasts for the call. The result isn’t used.", reservation()),
                        Receipt::Caller if reserved => return format!("{} When {call} begins, the mutable borrow starts. It stays active through the return.",reservation()),
                        Receipt::Unused if *joined => {
                            return format!(
                        "{call} {}{how}{position}. {}", access.action(owner),
                        borrow_end(owner, &access.target(owner), access.adjective(), "Its result isn’t used, so ", &[], *still, &None)
                            );
                        }
                        Receipt::Unused => {
                            return format!("{call} {}{how}{position} until it returns.", access.action(owner))
                        }
                    Receipt::Caller => return format!("{call} {}{how}{position}. This borrow stays active through the return.", access.action(owner)),
                    };
                    let what = match delivery {
                        ResultUse::Direct => "Its result",
                        ResultUse::Slice => "Rust takes a slice through the returned reference. That slice",
                        ResultUse::SharedReborrow => "An immutable reborrow of its result",
                    };
                    let date = match until {
                        BorrowDate::End(row) => format!(", so this borrow ends on L{row}"),
                        BorrowDate::Reassigned { assignment } => format!(". From the assignment on L{assignment}, this borrow no longer restricts {owner}"),
                    BorrowDate::AtChoice { line } => format!(". The borrow is still active at the test on L{line}"),
                    BorrowDate::Return => ". This borrow stays active through the return".to_owned(),
                    };
                    if reserved {
                        return format!("{} The mutable borrow starts when {call} begins. {what} {sent}{date}.", reservation());
                    }
                    if access.kind == BorrowKind::Mutable {
                        return format!("{} is borrowed mutably by {call}. {what} {sent}{date}.",subject(owner,access.through));
                    }
                    let what_is_borrowed = subject(owner, access.through);
                    if matches!(until, BorrowDate::Reassigned { .. }) || owner.starts_with("the temporary ") {
                        return format!("{what_is_borrowed} is borrowed immutably{how} by {call}{position}. {what} {sent}{date}.");
                    }
                    let target = access.target(owner);
                    return format!("{what_is_borrowed} is borrowed immutably{how} by {call}{position}. {what} {sent}{date}. While it’s borrowed, you can only read {target} or borrow it immutably.");
                }
                if *weakened {
                    let from = subject(owner, access.through);
                    if *separate_end {
                        return format!("{call} receives an immutable reference. {from} is borrowed mutably.");
                    }
                    return format!("{call} receives an immutable reference. {from} is borrowed mutably until {call} returns.");
                }
                if *separate_end {
                    return format!("{call} {}.", access.action(owner));
                }
                if reserved { return reservation(); }
                let mut text = format!("{call} {}{how}{position} until it returns.", access.action(owner));
                if let Some(place) = still {
                    text.push_str(&format!(" After that, {}.", place.explain(owner)));
                }
                text
            }
            Release { access, owner, why, still, issued, arguments } =>
                end_of_borrow(owner,*access,why,*still,issued,arguments),
            ReferenceResult {
                call,
                brackets,
                to,
                owners,
                alternatives,
                form,
            } => {
                if let (Receipt::Binding(name), ResultForm::Into(owner)) = (to, form) {
                    return format!("{name} is assigned an immutable reference into {owner}.");
                }
                let mut text = if let (Receipt::Binding(name), ResultForm::Through(receiver)) =
                    (to, form)
                {
                    format!("{name} is assigned a slice of the String that {receiver} refers to.")
                } else if *brackets && matches!(form, ResultForm::Converted) {
                    match to {
                        Receipt::Binding(x) => format!("{x} is assigned a slice of the String at {call}."),
                        Receipt::Argument(f) => format!("A slice of the String at {call} is passed to {f}."),
                        Receipt::Caller => format!("The caller receives a slice of the String at {call}."),
                        Receipt::Unused | Receipt::Part | Receipt::Element(_) => unreachable!("unexpected conversion"),
                    }
                } else if matches!(form, ResultForm::Converted) {
                    let destination = match to {
                        Receipt::Binding(name) => {
                            format!("{name} is assigned a slice of that String.")
                        }
                        Receipt::Argument(outer) => {
                            format!("A slice of that String is passed to {outer}.")
                        }
                        Receipt::Caller => "The caller receives a slice of that String.".to_owned(),
                    Receipt::Unused | Receipt::Part | Receipt::Element(_) => unreachable!("unexpected conversion"),
                    };
                    format!("{call} returns an immutable reference to a String. {destination}")
                } else if matches!(form, ResultForm::SharedReborrow) {
                    let destination = match to {
                        Receipt::Argument(outer) => format!("An immutable reborrow is passed to {outer}."),
                        Receipt::Binding(name) => format!("{name} receives an immutable reborrow."),
                        Receipt::Caller => "The caller receives an immutable reborrow.".to_owned(),
                        _ => unreachable!("no recipient of reborrow"),
                    };
                    format!("{call} returns a mutable reference. {destination}")
                } else if matches!(form, ResultForm::Mutable) {
                    match to {
                        Receipt::Binding(name) => format!("{name} is assigned the mutable reference that {call} returns."),
                        Receipt::Unused => format!("The mutable reference that {call} returns isn’t used."),
                        Receipt::Argument(outer) => format!("The mutable reference that {call} returns is passed to {outer}."),
                        Receipt::Caller => format!("The mutable reference that {call} returns goes to the caller."),
                        _ => unreachable!("mutable result position"),
                    }
                } else {
                    match to {
                    Receipt::Part=>unreachable!("a contribution has its own words"),
                        Receipt::Element(copy) => {
                            let who = copy.expression.as_deref().unwrap_or("Rust");
                            let from = copy.expression.as_ref().unwrap_or(&copy.owner);
                            let what = if copy.as_slice { "a string slice" } else { "an immutable reference" };
                            match &copy.use_as {
                                ElementUse::Scalar(name) => {
                                    let dest = name.as_ref().map_or(String::new(), |x| format!(" into {x}"));
                                    format!("Rust copies the value of {call}{dest}.")
                                }
                                ElementUse::Copy(to) => format!("{who} copies a reference out of {} into {to}.", copy.owner),
                                ElementUse::Binding(to) => format!("{to} receives {what} from {from}."),
                                ElementUse::Argument(call) if copy.as_slice => format!("A string slice from {from} is passed to {call}."),
                                ElementUse::Argument(call) => format!("{who} passes an immutable reference from {} to {call}.", copy.owner),
                                ElementUse::Caller => format!("The caller receives {what} from {from}."),
                                ElementUse::Unused => format!("The immutable reference from {from} isn’t used."),
                                ElementUse::Part => format!("{who} supplies {what} from {}.", copy.owner),
                            }
                        }
                Receipt::Binding(name) if *brackets => {
                            if let Some(base) = owners.first().filter(|base| owners.len() == 1 && call.strip_prefix(base.as_str()).is_some_and(|s| s.starts_with('['))) {
                                format!("{name} is assigned a reference into {base}.")
                            } else {
                                format!("{name} is assigned a reference to {call}.")
                            }
                        }
                        Receipt::Argument(outer) if *brackets => format!("An immutable reference to {call} is passed to {outer}."),
                        Receipt::Caller if *brackets => format!("The caller receives an immutable reference to {call}."),
                        Receipt::Unused if *brackets => format!("The immutable reference to {call} isn’t used."),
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
                if !owners.is_empty() || !alternatives.is_empty() {
                    match to {
                        Receipt::Binding(name) if *brackets => text.push_str(&format!(" Using {name}")),
                        Receipt::Binding(name) => text.push_str(&format!(" By {call}’s signature, using {name}")),
                        Receipt::Argument(_) | Receipt::Caller => text.push_str(" Using it"),
                        Receipt::Part | Receipt::Unused | Receipt::Element(_) => return text,
                    }
                    text.push_str(&requirements(owners, alternatives, false));
                    text.push('.');
                }
                text
            }
            OneReturn(call) => format!("{call} has returned. One immutable borrow ends here."),
            SelectedEnd(owner) => format!("This immutable borrow of {owner} ends here."),
            Survives { how, held, waiting } => how.explain(held, waiting),
            Read(x) => format!("{x} is read here."),
            Test(x) => format!("{x} is read here."),
            Mention { name, reference, pointer_moves } => {
                let mut text = format!("This pattern doesn’t read {name}.");
                if *pointer_moves {
                    text.push_str(" Rust still checks the lifetime of the reference.");
                } else if *reference {
                    text.push_str(" The reference still has to be valid here.");
                }
                text
            }
            RightSide(Logical::And) => "The right side of &&.".into(),
            RightSide(Logical::Or) => "The right side of ||.".into(),
            SkipSide(Logical::And) => "The right side of && is skipped.".into(),
            SkipSide(Logical::Or) => "The right side of || is skipped.".into(),
            Then => "The if block.".into(),
            Else => "The else branch.".into(),
            Skip => "Skip the block.".into(),
            Arm(index) => format!("Arm {index}."),
            Empty(x) => Stretch::Empty.say(x),
            ConstantReference(x)=>format!("{x} is assigned an immutable reference to a constant."),
            Assigned(x, Kind::STR) => {
                format!("{x} is assigned an immutable reference to a string literal.")
            }
            Assigned(x, ty) => format!("{x} is assigned {}.", ty.noun()),
            Provides {branch,ty,call}=>{
                let who=match branch {
                    BranchName::IfBlock=>"The if block",
                    BranchName::ElseBranch=>"The else branch",
                    BranchName::MatchArm=>"This arm",
                };
                let value=if *ty==Kind::STR {
                    "a string literal of type &str".to_owned()
                }else if ty.literal_address() {
                    "an immutable reference to a constant".to_owned()
                }else{ty.noun()};
                match call {
                    Some(call) if ty.literal_address() && *ty!=Kind::STR =>
                        format!("{who} supplies {value} for the call to {call}."),
                    Some(call)=>format!("{who} supplies {value} to {call}."),
                    None=>format!("{who} supplies {value}."),
                }
            }
            TestColumn { call, keyword } => {
                format!("The result of {call} is a temporary. The {keyword} tests this value.")
            }
            Tested { call, ty, keyword } => format!(
                "{call} returns {}. The {keyword} checks its variant.",
                ty.noun()
            ),
            TestEnd(call) => format!("The temporary holding the result of {call} is dropped here."),
            StoreColumn { pointer, keyword } => format!(
                "The {keyword} expression finishes before Rust writes through {pointer}. Its result has a column of its own."
            ),
            ResultColumn {
                name,
                keyword,
                still,
            } => {
                let qualifier = if *still { " still" } else { "" };
                format!("{name} can{qualifier} have a value here, so the result of the {keyword} expression has a column of its own.")
            }
            OldValue(name, ty) => {
                let noun = if *ty == Kind::STRING {
                    "String"
                } else {
                    "value"
                };
                format!("The old {noun} of {name} is dropped.")
            }
            AfterDrop(name) => format!("Then the result moves into {name}."),

            Install {
                name,
                keyword,
                moved,
            } => {
                let how = if *moved {
                    "moves into"
                } else {
                    "is assigned to"
                };
                format!("The value of the {keyword} expression {how} {name}.")
            }
            Move(x, to) => format!("{x} moves {}.", to.phrase()),
            UnusedCopy(x) => format!("{x} is copied, but the copy isn’t used."),
            ReturnBorrow(x, access) => {
                let kind = if access.kind == BorrowKind::Shared {"immutable"} else {"mutable"};
                format!("Rust reborrows what {x} points to and gives the caller this {kind} reference.")
            }
            FieldBorrow {
                place,
                as_slice: false,
            } => {
                format!("The caller receives an immutable reference to {place}.")
            }
            FieldBorrow {
                place,
                as_slice: true,
            } => {
                format!("The caller receives a slice of the String in {place}.")
            }
            SliceRead(x, to) => format!(
                "A slice of the String that {x} refers to goes {}.",
                to.phrase()
            ),
            Copy(x, To::Named(call)) if call.ends_with(']') => format!("Rust copies {x} as the index in {call}."),
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
            IndexKey(name) => format!("Rust copies {name} to use as the index."),
            IndexRead(name) => format!("Rust borrows through {name} immutably to read the element."),
            IndexThrough { name, index } => format!("Rust borrows through {name} immutably for {index}."),
            Bound { name, index, end } => {
                let part = if *end { "end" } else { "start" };
                format!("Rust copies {name} as the {part} of the range in {index}.")
            }
            SameValue(q, r) => format!("{q} and {r} point to the same value."),
            OutOfBlock { source, name, loan, through_return } => duration(match loan {
                None => format!("{source} moves out of the block."),
                Some(a) if a.through => format!("Rust borrows through {source} for {name}."),
                Some(_) => format!("Rust borrows {source} mutably for {name}."),
            }, *through_return),
            FromBlock { name, line } => format!("{name} gets the mutable reference from L{line}."),
            UnusedMove(x) => format!("{x} moves here. Its value isn’t kept."),
            UnusedResult(f, ty) => {
                format!("The {} from {f} isn’t kept.", ty.spelling())
            }
            Result(f, Kind::STRING, To::Caller) => {
                format!("The String from {f} moves to the caller.")
            }
            Result(f, ty, to) if ty.moves() => format!("{f} moves {} {}.", ty.noun(), to.phrase()),
            Result(f, ty, To::Caller) => format!("{f} returns {} to the caller.", ty.noun()),
            Result(f, ty, to) => format!("The {} from {f} goes {}.", ty.spelling(), to.phrase()),
            Return(ty) => {
                let mut noun = ty.noun();
                noun[..1].make_ascii_uppercase();
                format!("{noun} is returned to the caller.")
            }
            MaybeReplaced { name, ty, still } => conditional_drop(name, ty, *still, "first"),
            Replaced(x, Kind::STRING) => format!("The String that {x} owned is dropped here."),
            Replaced(x, _) => format!("The old value of {x} is dropped here."),
            Leaves(x, ty, why) => {
                let end = format!("{x} goes out of scope.");
                match why {
                    Exit::Plain => end,
                    Exit::MaybeDropped { moves: Some(m), .. } if m.refill() => {
                        format!("{end} {x} moved {}. If it has a new value, that value is dropped here.", dates(&m.lines))
                    }
                    Exit::MaybeDropped { still, .. } => {
                        format!("{end} {}", conditional_drop("it", ty, *still, "here"))
                    }
                    Exit::Departed(m) if m.refill() => {
                        format!("{end} {}.", m.explain(x, false))
                    }
                    Exit::Departed(m) => {
                        let what = if *ty == Kind::STRING {
                            "String"
                        } else {
                            "value"
                        };
                        let how = if m.occurred.possible() { "may have moved" } else { "moved" };
                        format!("{end} Its {what} {how} {}.", dates(&m.lines))
                    }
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
            CallStarts(f) => format!("The call to {f} starts here."),
            TemporaryEnd(Kind::STRING, n) => format!(
                "The temporary String{} goes out of scope. The String it owns is dropped here.",
                suffix(*n)
            ),
            TemporaryEnd(ty, n) if !ty.needs_drop() =>
                format!("The temporary {}{} goes out of scope.", ty.spelling(), suffix(*n)),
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
    EarlyReturn,
    Loop,
    Generic,
    Destructure,
    LetChain,
    IfWildcard,
    Guard,
    PatternOr,
    PatternRange,
    PatternConstant,
    CoveredArm,
    WildSubject,
    WildValue,
    SingleCase,
    ReceiverChoice,
    IndexChoice,
    IndexedChoice,
    FieldChoice,
    UnitArgument,
    Unreachable,
    IfArgument,
    MatchArgument,
    IfWithReference,
    MatchWithReference,
    TestChoice,
    CalculationChoice,
    AssignmentValue,
    PatternBinding,
    PatternFields,
    BlockAssignment,
    MutableBlock,
    Impl,
    MutableReceiver,
    Receiver,
    MutableSupplier,
    // Reserved by the public inventory. An old omission can be
    // presented to the checker but has no source witness.
    #[cfg_attr(not(test), allow(dead_code))]
    DropCall,
    Repeated,
    Substitution,
    DropHint,
    Crowded,
    TooLong,
    TooManyBranches,
    PageLimit,
    Unchecked,
    InternalError,
}

impl Notice {
    pub fn say(self, names: &[String]) -> String {
        let list = names
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let one = names.len() == 1;
        let reason = match self {
            Self::Outside => "RustViz doesn't cover everything used here yet",
            Self::EarlyReturn => "this version shows `return` only at the end of the function",
            Self::Loop => "this version doesn’t show loops",
            Self::Generic => "this version doesn’t show functions with type or const parameters",
            Self::Destructure => "a `let` statement uses a destructuring pattern",
            Self::LetChain => "a chain of conditions includes a `let`",
            Self::IfWildcard => "this version doesn’t show `if let _`",
            Self::Guard => "a `match` arm has a guard",
            Self::PatternOr => "a pattern uses `|`",
            Self::PatternRange => "a pattern uses a range",
            Self::PatternConstant => "a pattern names a constant",
            Self::CoveredArm => "earlier patterns already cover a `match` arm",
            Self::WildSubject => "this version shows a lone `_` arm only when matching a variable",
            Self::WildValue => {
                "this version shows a lone `_` arm only when the `match` has type `()`"
            }
            Self::SingleCase => {
                "this version doesn’t show a single `match` arm with a pattern other than `_`"
            }
            Self::ReceiverChoice => {
                "the expression before the dot in a method call contains an `if` or `match`"
            }
            Self::IndexChoice => {
                "an `if` or `match` occurs inside the brackets of an index or slice"
            }
            Self::IndexedChoice => "the expression before the brackets contains an `if` or `match`",
            Self::FieldChoice => "a field value contains an `if` or `match`",
            Self::UnitArgument => "an `if` or `match` supplies `()` as an argument",
            Self::Unreachable => "this version doesn’t show `unreachable!`",
            Self::TestChoice => "an `if` or `match` occurs inside another test",
            Self::CalculationChoice => "an `if` or `match` is part of a calculation",
            Self::AssignmentValue => {
                "a `let` uses an assignment containing an `if` or `match` as its value"
            }
            Self::IfArgument => "an `if` stands inside an argument",
            Self::MatchArgument => "a `match` stands inside an argument",
            Self::IfWithReference => {
                "an `if` supplies an argument to a call that takes a reference"
            }
            Self::MatchWithReference => {
                "a `match` supplies an argument to a call that takes a reference"
            }
            Self::PatternBinding => "this version doesn’t show patterns that bind a name",
            Self::PatternFields => {
                "this version doesn’t show patterns with fields, such as `Some(_)`"
            }
            Self::BlockAssignment => "an assignment has a block on the right",
            Self::Impl if one => "it belongs to a trait implementation",
            Self::Impl => "each belongs to a trait implementation",
            Self::MutableReceiver if one => "it takes `self` by mutable reference",
            Self::MutableReceiver => "each takes `self` by mutable reference",
            Self::Receiver => "this version needs a shared receiver like `&self`",
            Self::MutableSupplier => {
                "a call returns a reference tied to a borrow through a mutable reference"
            }
            Self::MutableBlock => "a block gives a mutable reference",
            Self::DropCall if one => "it calls `drop`",
            Self::DropCall => "each calls `drop`",
            Self::Repeated => "this file is used more than once",
            Self::Substitution => "some characters in this file can’t be shown exactly",
            Self::DropHint => {
                "RustViz can’t check the tail-expression drop-order lint on this edition"
            }
            Self::Crowded => "too much happens on one line",
            Self::TooLong if one => "it’s too long",
            Self::TooLong => "they’re too long",
            Self::TooManyBranches if one => "it has too many branches",
            Self::TooManyBranches => "they have too many branches",
            Self::PageLimit => "the page would be too large",
            Self::Unchecked if one => "RustViz couldn’t check it",
            Self::Unchecked => "RustViz couldn’t check them",
            Self::InternalError => {
                return format!("Not drawn because of an error in RustViz: {list}.")
            }
        };
        format!("Not drawn, because {reason}: {list}.")
    }
}

#[cfg(test)]
pub(super) mod examples {
    use super::{Claim, Line};
    pub fn readable(line: Line) -> Claim {
        example(line, true, false)
    }
    pub fn unavailable(line: Line) -> Claim {
        example(line, false, false)
    }
    pub fn replaceable(line: Line) -> Claim {
        example(line, false, true)
    }

    fn example(line: Line, read: bool, assign: bool) -> Claim {
        use super::super::answer::{Answer, State, Through};
        let answer = Answer {
            state: State::Full(0),
            hidden_by: None,
            demands: vec![],
            invalid: None,
            interference: None,
            read,
            exclusive: false,
            take: None,
            assign,
            through: Some(Through { read, write: false }),
        };
        Claim::AtBreak(line, answer.permissions(false))
    }
}

#[cfg(test)]
mod tests {
    use super::examples::{readable, replaceable, unavailable};
    use super::*;

    #[test]
    fn shared_references() {
        use Claim::*;
        let r = || "r".to_owned();
        let x = || "x".to_owned();
        let kind = Kind::Shared(Ground::String);
        assert_eq!(
            Heading(r(), kind.clone()).say(),
            "r: &String, which can be copied. You can’t move the String out of *r."
        );
        assert_eq!(
            Parameter(r(), kind).say(),
            "The caller copies an immutable reference to a String into r."
        );
        assert_eq!(
            readable(Line::Reference(
                r(),
                Referent::External(Ground::String, "p".into())
            ))
            .say(),
            "r is an immutable reference to a String."
        );
        assert_eq!(
            Assigned(r(), Kind::STR).say(),
            "r is assigned an immutable reference to a string literal."
        );
        assert_eq!(
            readable(Line::Reference(r(), Referent::Literal)).say(),
            "r is an immutable reference to a string literal."
        );
        assert_eq!(
            Borrow {
                through_return: false,
                slice: false,
                access: Borrowing::SHARED,
                weakened: false,
                name: r(),
                owner: x()
            }
            .say(),
            "r borrows x immutably."
        );
        assert_eq!(
            readable(Line::Reference(r(), Referent::Local(x()))).say(),
            "r is an immutable reference to x."
        );
        assert_eq!(
            CallBorrow {
                as_slice: false,
                result: None,
                argument: None,
                readers: None,
                separate_end: false,
                weakened: false,
                access: Borrowing::SHARED,
                joined: true,
                call: "see".into(),
                still: None,
                owner: x()
            }
            .say(),
            "see borrows x immutably until it returns."
        );
        let reserve = |readers| {
            CallBorrow {
                as_slice: false,
                result: None,
                argument: None,
                access: Borrowing {
                    kind: BorrowKind::Reserved,
                    through: false,
                },
                call: "push".into(),
                owner: "v".into(),
                joined: false,
                still: None,
                separate_end: false,
                weakened: false,
                readers,
            }
            .say()
        };
        assert_eq!(
            reserve(None),
            "push reserves a mutable borrow of v. The reservation still allows reads."
        );
        assert_eq!(reserve(Some(Readers::Present { lifetime:false, carried:false, holders: vec!["r".into()], loans: 1 })),"push reserves a mutable borrow of v. That’s allowed while r borrows v, because this immutable borrow ends before push uses its mutable borrow.");
        assert_eq!(reserve(Some(Readers::Present { lifetime:false, carried:false, holders: vec!["r".into(),"q".into()], loans: 2 })),"push reserves a mutable borrow of v. That’s allowed while r and q borrow v, because both immutable borrows end before push uses its mutable borrow.");
        assert_eq!(
            Release {
                arguments: None,
                access: Borrowing::SHARED,
                why: EndCause::Call("see".into()),
                issued: vec![],
                still: None,
                owner: x()
            }
            .say(),
            "see has returned, so this immutable borrow of x ends here."
        );
        assert_eq!(
            unavailable(Line::Borrowed {
                via: None,
                elements: vec![],
                restrictions: vec![Restriction::by(
                    Borrowing {
                        through: false,
                        kind: BorrowKind::Mutable
                    },
                    vec![r()]
                )],
                owner: x(),
                until: vec![9],
                several: false,
                hidden: None,
            })
            .say(),
            "x is borrowed mutably by r, so you can’t use x here. This borrow ends on L9."
        );
        let active = |holders, several| {
            readable(Line::Borrowed {
                via: None,
                elements: vec![],
                restrictions: vec![Restriction::by(Borrowing::SHARED, holders)],
                owner: x(),
                until: vec![7],
                several,
                hidden: None,
            })
            .say()
        };
        assert_eq!(
            active(vec![r()],false),
            "x is borrowed immutably by r. This borrow ends on L7. While it’s borrowed, you can only read x or borrow it immutably."
        );
        assert_eq!(active(vec![r(),"q".into()],true),"x is borrowed immutably by r and q. The last of these borrows ends on L7. While it’s borrowed, you can only read x or borrow it immutably.");
        assert_eq!(active(vec![r(),"q".into(),"s".into()],false),"x is borrowed immutably by r, q, and s. This borrow ends on L7. While it’s borrowed, you can only read x or borrow it immutably.");
        assert_eq!(
            unavailable(Line::Borrowed { via: None, elements: vec![],
                restrictions: vec![Restriction::by(Borrowing::SHARED,vec![r()])],
                owner: "x₁".into(),
                until: vec![7],
                several: false,
                hidden: Some((x(), "x₂".into()))
            })
            .say(),
            "x₁ has a value, but here x means x₂. x₁ is borrowed immutably by r. This borrow ends on L7."
        );
        assert_eq!(
            Release {
                arguments: None,
                why:EndCause::Last{next:NextValue::None,here:None,names:vec![r()],line:Some(7)},
                issued:vec![],
                access: Borrowing::SHARED,
                still: Some(Remaining{place:BorrowedPlace::Binding,coverage:Coverage::LOCAL}),
                owner: x(),
            }
            .say(),
            "r isn’t used after L7, so this immutable borrow of x ends here, but x is still borrowed."
        );
        assert_eq!(
            replaceable(Line::Invalid {
                carried: false, through: false,
                via: Some(WouldKeep{signature:Some("pair".into()),owners: vec![x(), "y".into()], alternatives: vec![]}),
                name: r(),
                owner: x(),
                cause: Change::Assignment,
                line: 9,
                hidden: None,
            })
            .say(),
            "x was reassigned on L9, so you can’t use r’s old value. By pair’s signature, using that value would keep x and y borrowed."
        );
        let expired = |cause| {
            unavailable(Line::Invalid {
                carried: false,
                through: false,
                via: None,
                name: r(),
                owner: x(),
                cause,
                line: 9,
                hidden: None,
            })
            .say()
        };
        assert_eq!(expired(Change::Move), "x moved on L9, so you can’t use r.");
        assert_eq!(
            expired(Change::Borrow),
            "x was borrowed mutably on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::Activation(Some("push_str".into()))),
            "push_str borrowed x mutably once its arguments were ready, on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::Assignment),
            "x was reassigned on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::End),
            "x went out of scope on L9, so you can’t use r."
        );
        assert_eq!(
            unavailable(Line::Invalid {
                carried: false,
                through: false,
                via: None,
                name: "r₁".into(),
                owner: x(),
                line: 9,
                cause: Change::Move,
                hidden: Some((r(), "r₂".into()))
            })
            .say(),
            "x moved on L9, so you can’t use r₁, and here r means r₂."
        );
    }

    // The reader has its own grammar. Keep the approved words
    // here as literals, including the article and the destination.
    #[test]
    fn sentences_of_the_moves_lesson() {
        use Claim::*;
        let x = || "x".into();
        for (ty, state, expected) in [
            (
                Kind::Value(Ground::I32),
                readable(Line::Full(x(), Kind::Value(Ground::I32))),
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
                readable(Line::Full(x(), Kind::Value(Ground::Bool))),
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
                readable(Line::Full(x(), Kind::UNIT)),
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
                readable(Line::Full(x(), Kind::STRING)),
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
                unavailable(Line::Lost { name: x(), line: 3 }),
                "x moved on L3, so you can’t use x.",
            ),
            (
                replaceable(Line::Lost { name: x(), line: 3 }),
                "x moved on L3, so you can’t use x until you assign it a new value.",
            ),
            (Copy(x(), into_y()), "x is copied into y."),
            (Copy(x(), To::DiscardingCall("id".into())), "x is copied into id. The reference it returns isn’t used."),
            (Move(x(), To::DiscardingCall("take".into())), "x moves into take. The reference it returns isn’t used."),
            (SliceRead(x(), To::DiscardingCall("pass".into())), "A slice of the String that x refers to goes into pass. The reference it returns isn’t used."),
            (FieldBorrow { place: "self.n".into(), as_slice: false }, "The caller receives an immutable reference to self.n."),
            (FieldBorrow { place: "self.name".into(), as_slice: true }, "The caller receives a slice of the String in self.name."),
            (Copy(x(), To::Caller), "x is copied to the caller."),
            (
                SameValue("q".into(), "r".into()),
                "q and r point to the same value.",
            ),
            (UnusedCopy(x()), "x is copied, but the copy isn’t used."),
            (Move(x(), into_y()), "x moves into y."),
            (Move(x(), To::Caller), "x moves to the caller."),
            (
                Provides {
                    branch:BranchName::MatchArm,
                    call:Some("number".into()),
                    ty:Kind::Value(Ground::I32),
                },
                "This arm supplies an i32 to number.",
            ),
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
                invariant: vec![],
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
            (readable(Line::Full(x(), t.clone())), "x holds a Ticket."),
            (
                readable(Line::Full(x(), p.clone())),
                "x owns an Option<Parcel>.",
            ),
            (
                readable(Line::Full(
                    x(),
                    whole("(String, Parcel)", Transfer::MoveWithDrop),
                )),
                "x owns a (String, Parcel).",
            ),
            (
                readable(Line::Full(
                    x(),
                    whole(
                        "Option<Vec<Box<(String, String, String)>>>",
                        Transfer::MoveWithDrop,
                    ),
                )),
                "x owns an Option<…>.",
            ),
            (
                readable(Line::Full(x(), whole("Either", Transfer::Move))),
                "x holds an Either.",
            ),
            (
                readable(Line::Full(x(), whole("Item", Transfer::Copy))),
                "x holds an Item.",
            ),
            (
                readable(Line::Full(x(), whole("Unit", Transfer::Move))),
                "x holds a Unit.",
            ),
            (
                readable(Line::Full(x(), whole("animals::Cat", Transfer::Move))),
                "x holds an animals::Cat.",
            ),
            (
                readable(Line::Full(x(), whole("own::Option", Transfer::Move))),
                "x holds an own::Option.",
            ),
            (
                readable(Line::Full(x(), whole("M", Transfer::Move))),
                "x holds an M.",
            ),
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
                "The (i32, bool) from pair goes into x.",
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
    fn only_a_checked_empty_list_says_empty() {
        let ty = Kind::Value(Ground::Whole(Rc::new(Whole {
            name: "Vec<Ticket>".into(),
            definitions: vec![],
            invariant: vec![],
            transfer: Transfer::MoveWithDrop,
        })));
        assert_eq!(
            Claim::Fresh("bag".into(), Product::EmptyVector(ty.clone())).say(),
            "bag now owns an empty Vec<Ticket>."
        );
        assert_eq!(
            Claim::ResultType(2, Product::EmptyVector(ty.clone())).say(),
            "◇2 is an empty Vec<Ticket>."
        );
        assert_eq!(
            readable(Line::Full("bag".into(), ty)).say(),
            "bag owns a Vec<Ticket>."
        );
    }

    #[test]
    fn a_contribution_names_the_product_and_the_field() {
        use Claim::*;
        let some = Product::Variant(
            Kind::Value(Ground::Whole(Rc::new(Whole {
                name: "Option<String>".into(),
                definitions: vec![],
                invariant: vec![],
                transfer: Transfer::MoveWithDrop,
            }))),
            "Some".into(),
        );
        let part = |from, assembly| Contribute {
            from,
            position: "field 0".into(),
            product: some.clone(),
            assembly,
        };
        let finish = |to| Finish {
            number: 3,
            ty: some.ty().clone(),
            to,
        };
        for (claim, text) in [
            (
                part(Supply::Move("s".into()), Assembly::Binding("x".into())),
                "s moves into x (field 0 of Some).",
            ),
            (
                part(Supply::Move("s".into()), Assembly::Number(3)),
                "s moves into ◇3, a new Option<String> (field 0).",
            ),
            (
                part(
                    Supply::Call("get".into(), Kind::STRING),
                    Assembly::Number(3),
                ),
                "The result of get moves into ◇3, a new Option<String> (field 0).",
            ),
            (
                part(Supply::Built(4, some.ty().clone()), Assembly::Number(3)),
                "◇4 is complete. It moves into ◇3, a new Option<String> (field 0).",
            ),
            (
                Fresh("x".into(), some.clone()),
                "x now owns an Option<String> (Some).",
            ),
            (
                ResultType(3, some.clone()),
                "◇3 is an Option<String> (Some).",
            ),
            (
                finish(Delivery::Replace("x".into())),
                "The old value of x is dropped. Then ◇3 moves into x.",
            ),
            (
                finish(Delivery::Named("x".into())),
                "◇3 is complete. It moves into x.",
            ),
            (
                finish(Delivery::Caller),
                "◇3 is complete. It moves to the caller.",
            ),
            (
                finish(Delivery::Call("send".into())),
                "◇3 is complete. It moves to send.",
            ),
            (finish(Delivery::Unused), "◇3 is complete and isn’t kept."),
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
                "Not drawn, because RustViz doesn't cover everything used here yet: `a`.",
                "Not drawn, because RustViz doesn't cover everything used here yet: `a`, `m::b`.",
            ),
            (
                Notice::Guard,
                "Not drawn, because a `match` arm has a guard: `a`.",
                "Not drawn, because a `match` arm has a guard: `a`, `m::b`.",
            ),
            (
                Notice::LetChain,
                "Not drawn, because a chain of conditions includes a `let`: `a`.",
                "Not drawn, because a chain of conditions includes a `let`: `a`, `m::b`.",
            ),
            (
                Notice::ReceiverChoice,
                "Not drawn, because the expression before the dot in a method call contains an `if` or `match`: `a`.",
                "Not drawn, because the expression before the dot in a method call contains an `if` or `match`: `a`, `m::b`.",
            ),
            (
                Notice::IndexChoice,
                "Not drawn, because an `if` or `match` occurs inside the brackets of an index or slice: `a`.",
                "Not drawn, because an `if` or `match` occurs inside the brackets of an index or slice: `a`, `m::b`.",
            ),
            (
                Notice::IndexedChoice,
                "Not drawn, because the expression before the brackets contains an `if` or `match`: `a`.",
                "Not drawn, because the expression before the brackets contains an `if` or `match`: `a`, `m::b`.",
            ),
            (
                Notice::FieldChoice,
                "Not drawn, because a field value contains an `if` or `match`: `a`.",
                "Not drawn, because a field value contains an `if` or `match`: `a`, `m::b`.",
            ),
            (
                Notice::IfArgument,
                "Not drawn, because an `if` stands inside an argument: `a`.",
                "Not drawn, because an `if` stands inside an argument: `a`, `m::b`.",
            ),
            (
                Notice::MatchArgument,
                "Not drawn, because a `match` stands inside an argument: `a`.",
                "Not drawn, because a `match` stands inside an argument: `a`, `m::b`.",
            ),
            (
                Notice::IfWithReference,
                "Not drawn, because an `if` supplies an argument to a call that takes a reference: `a`.",
                "Not drawn, because an `if` supplies an argument to a call that takes a reference: `a`, `m::b`.",
            ),
            (
                Notice::MatchWithReference,
                "Not drawn, because a `match` supplies an argument to a call that takes a reference: `a`.",
                "Not drawn, because a `match` supplies an argument to a call that takes a reference: `a`, `m::b`.",
            ),
            (
                Notice::PatternBinding,
                "Not drawn, because this version doesn’t show patterns that bind a name: `a`.",
                "Not drawn, because this version doesn’t show patterns that bind a name: `a`, `m::b`.",
            ),
            (
                Notice::PatternFields,
                "Not drawn, because this version doesn’t show patterns with fields, such as `Some(_)`: `a`.",
                "Not drawn, because this version doesn’t show patterns with fields, such as `Some(_)`: `a`, `m::b`.",
            ),
            (
                Notice::BlockAssignment,
                "Not drawn, because an assignment has a block on the right: `a`.",
                "Not drawn, because an assignment has a block on the right: `a`, `m::b`.",
            ),
            (
                Notice::MutableBlock,
                "Not drawn, because a block gives a mutable reference: `a`.",
                "Not drawn, because a block gives a mutable reference: `a`, `m::b`.",
            ),
            (
                Notice::DropCall,
                "Not drawn, because it calls `drop`: `a`.",
                "Not drawn, because each calls `drop`: `a`, `m::b`.",
            ),
            (
                Notice::Impl,
                "Not drawn, because it belongs to a trait implementation: `a`.",
                "Not drawn, because each belongs to a trait implementation: `a`, `m::b`.",
            ),
            (
                Notice::MutableReceiver,
                "Not drawn, because it takes `self` by mutable reference: `a`.",
                "Not drawn, because each takes `self` by mutable reference: `a`, `m::b`.",
            ),
            (
                Notice::Receiver,
                "Not drawn, because this version needs a shared receiver like `&self`: `a`.",
                "Not drawn, because this version needs a shared receiver like `&self`: `a`, `m::b`.",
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
                Notice::TooManyBranches,
                "Not drawn, because it has too many branches: `a`.",
                "Not drawn, because they have too many branches: `a`, `m::b`.",
            ),
            (
                Notice::InternalError,
                "Not drawn because of an error in RustViz: `a`.",
                "Not drawn because of an error in RustViz: `a`, `m::b`.",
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
