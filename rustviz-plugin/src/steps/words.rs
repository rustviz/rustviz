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

    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Shared(_) | Self::Mutable(_))
    }

    pub fn inner_lifetimes(&self) -> &[bool] {
        match self {
            Self::Shared(Ground::Whole(w))
            | Self::Mutable(Ground::Whole(w))
            | Self::Value(Ground::Whole(w)) => &w.invariant,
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
            To::Named(name) => format!("into {name}"),
            To::DiscardingCall(name) => format!("into {name}. The reference it returns isn’t used"),
            To::Caller => "to the caller".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Exit {
    Plain,
    MaybeDropped { still: bool },
    Departed { lines: Vec<usize>, possible: bool },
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
    Reborrow(String),
    Result(String),
    ResultSlice(String),
    LocalSlice(String),
    Local(String),
    External(Ground),
    Literal,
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
    Read,
    Update,
    SharedBorrow,
}

/// A written `&mut` excludes readers immediately. A reservation
/// permits them until the arguments have been evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BorrowKind {
    Shared,
    Mutable,
    Reserved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    fn target(self, owner: &str) -> String {
        self.place().label(owner)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Restriction {
    /// A later argument and an earlier result use this list's element lifetime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_lifetime: Option<String>,
    /// A whole can require this loan without containing the address.
    pub carried: bool,
    pub through: bool,
    /// One reservation can coexist with several immutable borrows.
    pub mutable: Option<(Vec<String>, BorrowKind)>,
    /// At least one holder keeps an ancestor alive, or has only
    /// the shared reference produced by a weakening.
    pub indirect: bool,
    /// One named result of a call. The owner need not be the
    /// place reached by dereferencing this name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// A lifetime can be needed after a pointer has been moved.
    pub lifetime: bool,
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
        owners: Vec<String>,
    },
    Calculation,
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

/// Where a successful reference result goes. This is independent
/// of the input lifetimes required by the result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Receipt {
    Binding(String),
    Part,
    Element(String),
    Argument(String),
    Caller,
    Unused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ResultForm {
    Original,
    Mutable,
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
    AtChoice { line: usize },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Continuation {
    /// The caller converts a returned &String before delivering it.
    pub slice_result: bool,
    pub to: Receipt,
    pub until: BorrowDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pointee {
    pub pointer: String,
    pub owner: Option<String>,
}
impl Pointee {
    fn copied(&self, dest: &str) -> String {
        let r = &self.pointer;
        match &self.owner {
            Some(x) => format!("{x} is copied{dest} through {r}"),
            None => format!("What {r} points to is copied{dest}"),
        }
    }
    fn receive(&self, verb: &str, drop: bool) -> String {
        let r = &self.pointer;
        let target = match &self.owner {
            Some(x) => format!("{x} through {r}"),
            None => format!("what {r} points to"),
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
}

/// The names holding shared references and the number of
/// distinct borrows they keep. Copies need not add a borrow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Readers {
    pub carried: bool,
    pub holders: Vec<String>,
    pub loans: usize,
}

/// The result an extra use would depend on. A subscript has
/// no written call whose signature the student could consult.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WouldKeep {
    pub signature: Option<String>,
    pub owners: Vec<String>,
}

impl WouldKeep {
    fn sentence(&self, name: &str, old: bool) -> String {
        let what = if old { "that value" } else { name };
        let prefix = match &self.signature {
            Some(call) => format!(" By {call}’s signature, using"),
            None => " Using".into(),
        };
        format!(
            "{prefix} {what} would keep {} borrowed.",
            conjunction(&self.owners)
        )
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
        restriction: Restriction,
        owner: String,
        holders: Vec<String>,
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

/// First conflicts on one and the same place. A reborrow can
/// become unusable either at its own base or at an earlier one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Obstruction {
    pub owner: String,
    pub through: bool,
    pub causes: Vec<(Change, Vec<usize>)>,
    pub possible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Join {
    /// The same installed name with a different referent.
    EitherOwner {
        name: String,
        first: String,
        second: String,
    },
    MaybeBorrowed {
        owner: String,
        holder: String,
        until: usize,
        moved: Option<usize>,
    },
    InvalidOnWays {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        via: Option<WouldKeep>,
        obstacles: Vec<Obstruction>,
        moves: Vec<usize>,
        empty: bool,
    },
    MaybeEmpty(String),
    Unavailable {
        name: String,
        lines: Vec<usize>,
        possible: bool,
        empty: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ReleaseDate {
    LastUse(usize),
    NextWrite(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Claim {
    AtBreak(Line, Permissions),
    IndirectCopy(Pointee, ReadFor),
    IndirectWrite(Pointee, Kind, WriteFrom),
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
        owners: Vec<String>,
        form: ResultForm,
    },
    CallBorrow {
        /// The caller passes a string slice of the borrowed owner.
        as_slice: bool,
        result: Option<Continuation>,
        access: Borrowing,
        readers: Option<Readers>,
        /// A storage end or a later use has its own end mark.
        separate_end: bool,
        weakened: bool,
        joined: bool,
        call: String,
        owner: String,
        still: Option<BorrowedPlace>,
    },
    AfterCopy {
        owner: String,
        still: Option<BorrowedPlace>,
    },
    Returned {
        unused: bool,
        access: Borrowing,
        call: String,
        owner: String,
        still: Option<BorrowedPlace>,
    },
    /// One named reference, two possible issuing arms.
    OneReturn(String),
    SelectedEnd(String),
    Away {
        access: Borrowing,
        names: Vec<String>,
        owner: String,
        still: Option<BorrowedPlace>,
    },
    Survives {
        owner: Option<String>,
        held: Vec<String>,
        waiting: Vec<String>,
    },
    Read(String),
    AssemblyEnd {
        number: usize,
        owner: String,
        access: Borrowing,
        still: Option<BorrowedPlace>,
    },
    Release {
        on_way: bool,
        access: Borrowing,
        still: Option<BorrowedPlace>,
        last: String,
        date: ReleaseDate,
        owner: String,
    },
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
    Then,
    Else,
    Skip,
    Arm(usize),
    Assigned(String, Kind),
    Provides(Kind),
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
    ResultColumn {
        name: String,
        keyword: &'static str,
        still: bool,
    },
    OldValue(String, Kind),
    AfterDrop(String),
    SuppliesArgument {
        call: String,
        ty: Kind,
    },
    Install {
        name: String,
        keyword: &'static str,
        moved: bool,
    },
    Move(String, To),
    Copy(String, To),
    IndexThrough(String),
    Bound {
        name: String,
        end: bool,
    },
    SliceRead(String, To),
    ReturnBorrow(String),
    FieldBorrow {
        place: String,
        as_slice: bool,
    },
    SameValue(String, String),
    OutOfBlock {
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

fn subject(owner: &str, through: bool) -> String {
    if through {
        format!("What {owner} points to")
    } else if let Some(rest) = owner.strip_prefix("the temporary ") {
        format!("The temporary {rest}")
    } else {
        owner.to_owned()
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

fn end_of_borrow(owner: &str, access: Borrowing, still: Option<BorrowedPlace>) -> String {
    let target = access.target(owner);
    let kind = if access.kind == BorrowKind::Shared {
        "immutable"
    } else {
        "mutable"
    };
    let mut end = format!("this {kind} borrow of {target} ends here");
    if let Some(place) = still {
        end.push_str(&format!(", but {} is still borrowed", place.label(owner)));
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

    fn phrase(&self, possible: bool, lines: &[usize]) -> String {
        let verb = match (self, possible) {
            (Self::Move, _) => "moved",
            (Self::Assignment, false) => "was reassigned",
            (Self::Assignment, true) => "been reassigned",
            (Self::End, false) => "went out of scope",
            (Self::End, true) => "gone out of scope",
            (Self::Borrow | Self::Activation(_) | Self::Reservation, false) => {
                "was borrowed mutably"
            }
            (Self::Borrow | Self::Activation(_) | Self::Reservation, true) => {
                "been borrowed mutably"
            }
            (Self::Read, false) => "was read",
            (Self::SharedBorrow, false) => "was borrowed immutably",
            (Self::Update, false) => "was updated",
            (Self::Read, true) => "been read",
            (Self::SharedBorrow, true) => "been borrowed immutably",
            (Self::Update, true) => "been updated",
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

fn while_borrowed(owner: &str) -> String {
    format!("While it’s borrowed, you can only read {owner} or borrow it immutably.")
}

impl Join {
    fn say(&self, allowed: Permissions, hidden: bool) -> String {
        use Join::*;
        match self {
            EitherOwner {
                name,
                first,
                second,
            } => format!("{name} is an immutable reference to {first} or {second}."),
            MaybeBorrowed {
                owner,
                holder,
                until,
                moved,
            } => {
                let mut text = match moved {
                    None => format!("{owner} may be borrowed immutably by {holder}"),
                    Some(line) if hidden => format!("{owner} may have moved on L{line}. On the other way {owner} is borrowed immutably by {holder}"),
                    Some(line) => format!("{owner} may have moved on L{line}, so you can’t use {owner} here. On the other way {owner} is borrowed immutably by {holder}"),
                };
                if !hidden && moved.is_some() && allowed.refuses_assignment() {
                    text.push_str(&format!(", so you can’t assign to {owner} either"));
                }
                text.push_str(&format!(". This borrow ends on L{until}."));
                if allowed.read() {
                    text.push(' ');
                    text.push_str(&while_borrowed(owner));
                }
                text
            }
            InvalidOnWays {
                name,
                via,
                obstacles,
                moves,
                empty,
            } => {
                let mut text = String::new();
                if *empty {
                    text.push_str(&format!("{name} may have no value yet. "));
                }
                if !moves.is_empty() {
                    text.push_str(&format!("{name} may have moved {}. ", dates(moves)));
                }
                for (index, obstruction) in obstacles.iter().enumerate() {
                    let Obstruction {
                        owner,
                        through,
                        causes,
                        possible,
                    } = obstruction;
                    if index == 0 {
                        text.push_str(&subject(owner, *through));
                    } else if *through {
                        text.push_str(&format!(", or what {owner} points to"));
                    } else {
                        text.push_str(", or ");
                        text.push_str(owner);
                    }
                    text.push_str(if *possible { " may have " } else { " " });
                    for (i, (cause, lines)) in causes.iter().enumerate() {
                        if i != 0 {
                            if matches!(causes[i - 1].0, Change::Activation(Some(_))) {
                                text.push(',');
                            }
                            text.push_str(" or ");
                        }
                        text.push_str(&cause.phrase(*possible, lines));
                    }
                }
                if let Some(why) = via {
                    let old = allowed.offers_assignment();
                    let suffix = if old { "’s old value" } else { "" };
                    let detail = why.sentence(name, old);
                    format!("{text}, so you can’t use {name}{suffix}.{detail}")
                } else {
                    format!("{text}, {}.", unavailable(name, allowed))
                }
            }
            MaybeEmpty(x) if hidden => format!("{x} may have no value yet."),
            MaybeEmpty(x) => format!("{x} may have no value yet, {}.", unavailable(x, allowed)),
            Unavailable {
                name,
                lines,
                possible,
                empty,
            } => {
                let start = if *empty {
                    "may have no value yet or may have moved"
                } else if *possible {
                    "may have moved"
                } else {
                    "moved"
                };
                let reason = format!("{name} {start} {}", dates(lines));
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
            Empty(x) => format!("{x} has no value yet."),
            MutableReference(name, Referent::Reborrow(call)) => mutable(
                name,
                format!("{name} holds a mutable reborrow of the reference returned by {call}."),
            ),
            Reference(name, Referent::Reborrow(call)) => {
                format!("{name} holds an immutable reborrow of the reference returned by {call}.")
            }
            MutableReference(name, Referent::Result(call)) => mutable(
                name,
                format!("{name} holds the mutable reference returned by {call}."),
            ),
            Reference(name, Referent::Result(call)) => {
                format!("{name} holds the immutable reference returned by {call}.")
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
                    Referent::External(ty) => ty.noun(),
                    Referent::Literal => "a string literal".into(),
                    Referent::Reborrow(_)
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
                restriction,
                owner,
                holders,
                several,
                until,
                hidden,
            } => {
                let mut loan = Vec::new();
                let through = restriction.through;
                let what = subject(owner, through);
                let kept = |by: &[String], how: &str| {
                    let verb = if by.len() == 1 { "keeps" } else { "keep" };
                    let target = if through {
                        format!("what {owner} points to")
                    } else {
                        owner.clone()
                    };
                    format!("{} {verb} {target} borrowed {how}", conjunction(by))
                };
                if !holders.is_empty() {
                    if restriction.carried {
                        let mut sentence = kept(holders, "immutably");
                        if let Some(list) = &restriction.element_lifetime {
                            sentence.push_str(&format!(
                                " because Rust uses one lifetime for the elements of {list}"
                            ));
                        }
                        loan.push(format!("{sentence}."));
                    } else {
                        let annotated = holders.iter().filter(|x| x.contains(" (from ")).count();
                        let names = if annotated > 0 && annotated < holders.len() {
                            // Give each holder its own preposition so the source
                            // in parentheses attaches to just that name.
                            let (last, rest) = holders.split_last().unwrap();
                            format!("{}, and by {last}", rest.join(", by "))
                        } else {
                            conjunction(holders)
                        };
                        loan.push(format!("{what} is borrowed immutably by {names}."));
                    }
                }
                let mut reservation = None;
                if let Some((keep, kind)) = &restriction.mutable {
                    let by = conjunction(keep);
                    loan.push(if *kind == BorrowKind::Mutable {
                        let mut sentence = if restriction.carried {
                            kept(keep, "mutably")
                        } else if restriction.lifetime {
                            format!(
                                "Rust still needs the mutable borrow of {} for {by}",
                                Borrowing {
                                    through,
                                    kind: *kind
                                }
                                .target(owner)
                            )
                        } else if let Some(call) = &restriction.signature {
                            format!(
                                "By {call}’s signature, using {by} keeps {what} borrowed mutably"
                            )
                        } else {
                            let how = if restriction.indirect || keep.len() > 1 {
                                "is still borrowed mutably through"
                            } else {
                                "is borrowed mutably by"
                            };
                            format!("{what} {how} {by}")
                        };
                        if !through && hidden.is_none() && !allowed.read() {
                            sentence.push_str(&format!(", so you can’t use {owner} here"));
                        }
                        sentence.push('.');
                        sentence
                    } else {
                        let target = Borrowing {
                            through,
                            kind: *kind,
                        }
                        .target(owner);
                        let sentence = format!("{by} has reserved a mutable borrow of {target}.");
                        reservation = Some(by);
                        sentence
                    });
                }
                let end = if *several {
                    "The last of these borrows"
                } else {
                    "This borrow"
                };
                loan.push(format!("{end} ends {}.", dates(until)));
                if let Some((spelling, by)) = hidden {
                    return format!(
                        "{owner} has a value, but here {spelling} means {by}. {}",
                        loan.join(" ")
                    );
                }
                if through {
                    let read = allowed.through().is_some_and(|t| t.read);
                    loan.push(match (!read, allowed.offers_assignment()) {
                        (true, true) => format!("You can reassign {owner}, but you can’t move it or read or write through it here."),
                        (true, false) => format!("You can’t move {owner} or read or write through it here."),
                        (false, true) => format!("You can reassign {owner} or read through it, but you can’t write through it or move it here."),
                        (false, false) => format!("You can read through {owner}, but you can’t write through it or move it here."),
                    });
                } else if let Some(call) = reservation.filter(|_| allowed.read()) {
                    loan.push(format!(
                        "Until {call} begins, you can only read {owner} or borrow it immutably."
                    ));
                } else if allowed.read() {
                    loan.push(while_borrowed(owner));
                }
                loan.join(" ")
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
                        Change::Reservation => "the reservation of a mutable borrow",
                        Change::Read => "the read",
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
                        cause.phrase(false, &[*line])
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
            Full(x, ty) => format!("{x} {} {}.", ty.possession(), ty.at_gap()),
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

impl Claim {
    pub fn say(&self) -> String {
        use Claim::*;
        match self {
            AtBreak(line, allowed) => line.say(*allowed),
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
                    WriteFrom::Binding(y) if drop => format!("the value from {y} moves"),
                    WriteFrom::Binding(y) if ty.moves() => format!("{y} moves"),
                    WriteFrom::Binding(y) => format!("{y} is copied"),
                    WriteFrom::Call(f) if drop => format!("the result of {f} moves"),
                    WriteFrom::Through(p) => p.copied(""),
                    WriteFrom::Call(f) if ty.moves() => format!("{f} moves {}", ty.noun()),
                    WriteFrom::Call(f) => format!("The result of {f} goes"),
                    WriteFrom::Literal => "This value goes".into(),
                    WriteFrom::Calculation => "The result of this calculation goes".into(),
                    WriteFrom::Saved(q) => format!("The copy read through {q} goes"),
                };
                target.receive(&how, drop)
            }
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
                    Supply::Reference{call,mutable,slice,..}=>{
                        let what=if *slice {"A slice through the reference"}else if *mutable {"The mutable reference"}else{"The immutable reference"};
                        format!("{what} from {call} {}",if *mutable {"moves"}else{"goes"})
                    }
                    Supply::Calculation => "The result of this calculation goes".into(),
                    Supply::Block => "The result of this block goes".into(),
                    Supply::Unit => "The unit value () goes".into(),
                    Supply::Built(n, ty) => format!("◇{n} is complete. It {}", verb(ty)),
                };
                let mut text=if matches!(product, Product::Repeat {..}) {
                    format!("{action} into vec! for {recipient}.")
                } else {
                    format!("{action} into {recipient}.")
                };
                if let Supply::Reference{owners,..}=from {
                    if !owners.is_empty() {
                        text.push_str(&format!(" Using it keeps {} borrowed.",conjunction(owners)));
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
                    if !matches!(t, Ground::Str) {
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
            } => {
                let how = if *slice { " as a string slice" } else { "" };
                if *weakened {
                    let from = subject(owner, access.through);
                    return format!(
                        "{from} is borrowed mutably, and {name} is an immutable reference to it."
                    );
                }
                format!("{name} {}{how}.", access.action(owner))
            }
            CallBorrow {
                as_slice,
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
                if let Some(Continuation {
                    to,
                    until,
                    slice_result,
                }) = result
                {
                    let sent = match to {
                    Receipt::Element(name) => {
                        let BorrowDate::End(line) = until else { unreachable!("element copy across a choice") };
                        return format!("{call} borrows {owner} immutably until Rust copies the element into {name} on L{line}.");
                    }
                        Receipt::Part=> "becomes part of the new value".into(),
                        Receipt::Binding(name) => format!("goes to {name}"),
                        Receipt::Argument(outer) => format!("is passed to {outer}"),
                        Receipt::Unused if *joined => {
                            return format!(
                                "{call} {}{how}. Its result isn’t used, so {}", access.action(owner),
                                end_of_borrow(owner, *access, *still)
                            );
                        }
                        Receipt::Unused => {
                            return format!("{call} {}{how} until it returns.", access.action(owner))
                        }
                        Receipt::Caller => unreachable!("a local loan cannot escape"),
                    };
                    let what = if *slice_result {
                        "Rust takes a slice through the returned reference. That slice"
                    } else {
                        "Its result"
                    };
                    let date = match until {
                        BorrowDate::End(row) => format!(", so this borrow ends on L{row}"),
                        BorrowDate::AtChoice { line } => format!(". The borrow is still active at the test on L{line}"),
                    };
                    if access.kind == BorrowKind::Mutable {
                        return format!("{owner} is borrowed mutably by {call}. {what} {sent}{date}.");
                    }
                    return format!("{owner} is borrowed immutably{how} by {call}. {what} {sent}{date}. While it’s borrowed, you can only read {owner} or borrow it immutably.");
                }
                let target = access.target(owner);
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
                if access.kind == BorrowKind::Reserved && !joined {
                    let mut text = format!("{call} reserves a mutable borrow of {target}.");
                    if let Some(earlier) = readers {
                        let who = conjunction(&earlier.holders);
                        let single=earlier.holders.len()==1;
                        let action=if earlier.carried {
                            let verb=if single {"keeps"} else {"keep"};
                            format!("{verb} {target} borrowed")
                        } else {
                            let verb=if single {"borrows"} else {"borrow"};
                            format!("{verb} {target}")
                        };
                        let finish = match earlier.loans {
                            1 => "this immutable borrow ends".to_owned(),
                            2 => "both immutable borrows end".to_owned(),
                            n => format!("all {n} immutable borrows end"),
                        };
                        text.push_str(&format!(" That’s allowed while {who} {action}, because {finish} before {call} uses its mutable borrow."));
                    } else {
                        text.push_str(" The reservation still allows reads.");
                    }
                    return text;
                }
                let mut text = format!("{call} {}{how} until it returns.", access.action(owner));
                if let Some(place) = still {
                    text.push_str(&format!(" After that, {} is still borrowed.", place.label(owner)));
                }
                text
            }
            AfterCopy { owner, still } => format!(
                "Rust has copied the element, so {}",
                end_of_borrow(owner, Borrowing::SHARED, *still)
            ),
            Returned {
                call,
                owner,
                unused,
                access,
                still,
            } => {
                if *unused {
                    return format!(
                        "The result of {call} isn’t used, so {}",
                        end_of_borrow(owner, *access, *still)
                    );
                }
                let target = access.target(owner);
                match access.kind {
                    BorrowKind::Shared | BorrowKind::Mutable => format!("{call} has returned, so {}", end_of_borrow(owner, *access, *still)),
                    BorrowKind::Reserved => format!("{call} borrows {target} mutably for the call. That borrow ends when {call} returns."),
                }
            }
            ReferenceResult {
                call,
                brackets,
                to,
                owners,
                form,
            } => {
                if let (Receipt::Binding(name), ResultForm::Into(owner)) = (to, form) {
                    return format!("{name} is assigned an immutable reference into {owner}.");
                }
                let mut text = if let (Receipt::Binding(name), ResultForm::Through(receiver)) =
                    (to, form)
                {
                    format!("{name} is assigned a slice of the String that {receiver} refers to.")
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
                } else if matches!(form, ResultForm::Mutable) {
                    match to {
                        Receipt::Binding(name) => format!("{name} is assigned the mutable reference that {call} returns."),
                        Receipt::Unused => format!("The mutable reference that {call} returns isn’t used."),
                        _ => unreachable!("mutable result position"),
                    }
                } else {
                    match to {
                    Receipt::Part=>unreachable!("a contribution has its own words"),
                    Receipt::Element(name) => format!("{call} returns an immutable reference. Rust copies the value it points to into {name}."),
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
Receipt::Binding(name) if *brackets => text.push_str(&format!(
                    " Using {name} keeps {} borrowed.", conjunction(owners)
                )),
                Receipt::Binding(name) => text.push_str(&format!(
                            " By {call}’s signature, using {name} keeps {} borrowed.",
                            conjunction(owners)
                        )),
                        Receipt::Argument(_) => {
                            text.push_str(&format!(" Using it keeps {} borrowed.", conjunction(owners)))
                        }
                    Receipt::Caller | Receipt::Unused | Receipt::Part | Receipt::Element(_) => {}
                    }
                }
                text
            }
            OneReturn(call) => format!("{call} has returned. One immutable borrow ends here."),
            SelectedEnd(owner) => format!("The immutable borrow of {owner} ends here on this way."),
            Survives { owner, held, waiting } => {
                let what = owner.as_deref().unwrap_or("What it pointed to");
                let mut text=if held.is_empty() {
                    format!("{what} stays borrowed.")
                } else {
                    let verb = if held.len() == 1 { "is" } else { "are" };
                    format!(
                        "{what} stays borrowed, because {} {verb} still used.",
                        conjunction(held)
                    )
                };
                for call in waiting {
                    text.push_str(&format!(" {call} still needs the reference."));
                }
                text
            }
            Read(x) => format!("{x} is read here."),
            AssemblyEnd {number, owner, access, still} => format!("◇{number} is complete, so {}", end_of_borrow(owner,*access,*still)),
            Release {
                access,
                last,
                owner,
                date,
                still,
                on_way,
            } => {
                let when = match date {
                    ReleaseDate::LastUse(line) => format!("after L{line}"),
                    ReleaseDate::NextWrite(line) => format!("again before it gets a new value on L{line}"),
                };
                format!("{}{last} isn’t used {when}, so {}", if *on_way {"On this way "} else {""}, end_of_borrow(owner, *access, *still))
            }
            Away {
                access,
                names,
                owner,
                still,
            } => {
                let last = conjunction(names);
                let verb = if names.len() == 1 {
                    "isn’t"
                } else {
                    "aren’t"
                };
                let end = if still.is_some() || *access != Borrowing::SHARED {
                    end_of_borrow(owner, *access, *still)
                } else {
                    format!("the immutable borrow of {owner} ends here.")
                };
                format!("On this way {last} {verb} used any more, so {end}")
            }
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
            Then => "The if block.".into(),
            Else => "The else branch.".into(),
            Skip => "Skip the block.".into(),
            Arm(index) => format!("Arm {index}."),
            Empty(x) => format!("{x} has no value yet."),
            Assigned(x, Kind::STR) => {
                format!("{x} is assigned an immutable reference to a string literal.")
            }
            Assigned(x, ty) => format!("{x} is assigned {}.", ty.noun()),
            Provides(ty) => format!("This arm supplies {}.", ty.noun()),
            TestColumn { call, keyword } => {
                format!("The result of {call} is a temporary. The {keyword} tests this value.")
            }
            Tested { call, ty, keyword } => format!(
                "{call} returns {}. The {keyword} checks its variant.",
                ty.noun()
            ),
            TestEnd(call) => format!("The temporary holding the result of {call} is dropped here."),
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
            SuppliesArgument { call, ty } => format!("This arm supplies {} to {call}.", ty.noun()),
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
            ReturnBorrow(x) => format!("Rust reborrows what {x} points to and gives the caller this mutable reference."),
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
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
            IndexThrough(name) => format!("Rust borrows through {name} immutably to call Index::index."),
            Bound { name, end } => {
                let part = if *end { "end" } else { "start" };
                format!("Rust copies {name} as the {part} of the range passed to Index::index.")
            }
            SameValue(q, r) => format!("{q} and {r} point to the same value."),
            OutOfBlock { source, name, loan } => match loan {
                None => format!("{source} moves out of the block."),
                Some(a) if a.through => format!("Rust borrows through {source} for {name}."),
                Some(_) => format!("Rust borrows {source} mutably for {name}."),
            },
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
                    Exit::MaybeDropped { still } => {
                        format!("{end} {}", conditional_drop("it", ty, *still, "here"))
                    }
                    Exit::Departed { lines, possible } => {
                        let what = if *ty == Kind::STRING {
                            "String"
                        } else {
                            "value"
                        };
                        let how = if *possible { "may have moved" } else { "moved" };
                        format!("{end} Its {what} {how} {}.", dates(lines))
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
    And,
    Or,
    IfWildcard,
    Guard,
    PatternOr,
    PatternRange,
    PatternConstant,
    CoveredArm,
    WildSubject,
    WildValue,
    SingleCase,
    ChosenUse,
    ChosenLocal,
    ExistingReference,
    ChosenResult,
    UnitArgument,
    Unreachable,
    NotPosition,
    IfArgument,
    MatchArgument,
    IfWithReference,
    MatchWithReference,
    TestChoice,
    CalculationChoice,
    AssignmentValue,
    SecondReference,
    PatternBinding,
    PatternFields,
    BlockAssignment,
    MutableBlock,
    Impl,
    MutableReceiver,
    Receiver,
    MutableSupplier,
    DropCall,
    Repeated,
    Substitution,
    DropHint,
    Crowded,
    TooLong,
    PageLimit,
    Unchecked,
}

impl Notice {
    pub fn say(self, names: &[String]) -> String {
        let one = names.len() == 1;
        let reason = match self {
            Self::Outside => "RustViz doesn't cover everything used here yet",
            Self::EarlyReturn => "this version shows `return` only at the end of the function",
            Self::Loop => "this version doesn’t show loops",
            Self::Generic => "this version doesn’t show functions with type or const parameters",
            Self::Destructure => "a `let` statement uses a destructuring pattern",
            Self::And => "this version doesn’t show `&&`",
            Self::Or => "this version doesn’t show `||`",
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
            Self::ChosenUse => "this version needs just one function call after the choice, taking only the chosen reference",
            Self::ChosenLocal => "this version shows a choice of reference only when borrowing parameters",
            Self::ExistingReference => "an arm passes on an existing reference",
Self::ChosenResult => "an arm of the choice supplies a reference returned by a call",
            Self::UnitArgument => "an `if` or `match` supplies `()` as an argument",
            Self::Unreachable => "this version doesn’t show `unreachable!`",
            Self::NotPosition => "this version shows `!` only when it reverses the whole `if` test",
            Self::TestChoice => "an `if` or `match` occurs inside another test",
            Self::CalculationChoice => "an `if` or `match` is part of a calculation",
            Self::AssignmentValue => "a `let` uses an assignment containing an `if` or `match` as its value",
            Self::IfArgument => "an `if` stands inside an argument",
            Self::MatchArgument => "a `match` stands inside an argument",
            Self::IfWithReference => {
                "an `if` supplies an argument to a call that takes a reference"
            }
            Self::MatchWithReference => {
                "a `match` supplies an argument to a call that takes a reference"
            }
            Self::SecondReference => "a variable initialized with a reference gets another assignment",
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
            Self::PageLimit => "the page would be too large",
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
            read,
            exclusive: false,
            take: None,
            assign,
            through: Some(Through { read, write: false }),
        };
        Claim::AtBreak(line, answer.permissions(0, 0))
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
            readable(Line::Reference(r(), Referent::External(Ground::String))).say(),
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
        assert_eq!(reserve(Some(Readers { carried:false,holders: vec!["r".into()], loans: 1 })),"push reserves a mutable borrow of v. That’s allowed while r borrows v, because this immutable borrow ends before push uses its mutable borrow.");
        assert_eq!(reserve(Some(Readers { carried:false,holders: vec!["r".into(),"q".into()], loans: 2 })),"push reserves a mutable borrow of v. That’s allowed while r and q borrow v, because both immutable borrows end before push uses its mutable borrow.");
        assert_eq!(
            Returned {
                unused: false,
                access: Borrowing::SHARED,
                call: "see".into(),
                still: None,
                owner: x()
            }
            .say(),
            "see has returned, so this immutable borrow of x ends here."
        );
        assert_eq!(
            unavailable(Line::Borrowed {
                restriction: Restriction {
                    mutable: Some((vec![r()], BorrowKind::Mutable)),
                    ..Default::default()
                },
                owner: x(),
                holders: vec![],
                until: vec![9],
                several: false,
                hidden: None,
            })
            .say(),
            "x is borrowed mutably by r, so you can’t use x here. This borrow ends on L9."
        );
        let active = |holders, several| {
            readable(Line::Borrowed {
                restriction: Restriction::default(),
                owner: x(),
                holders,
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
            unavailable(Line::Borrowed {
                restriction: Restriction::default(),
                owner: "x₁".into(),
                holders: vec![r()],
                until: vec![7],
                several: false,
                hidden: Some((x(), "x₂".into()))
            })
            .say(),
            "x₁ has a value, but here x means x₂. x₁ is borrowed immutably by r. This borrow ends on L7."
        );
        assert_eq!(
            Release {
                on_way: false,
                access: Borrowing::SHARED,
                last: r(),
                still: Some(BorrowedPlace::Binding),
                owner: x(),
                date: ReleaseDate::LastUse(7)
            }
            .say(),
            "r isn’t used after L7, so this immutable borrow of x ends here, but x is still borrowed."
        );
        assert_eq!(
            replaceable(Line::Invalid {
                carried:false,through: false,
                via: Some(WouldKeep{signature:Some("pair".into()),owners: vec![x(), "y".into()]}),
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
                SuppliesArgument {
                    call: "number".into(),
                    ty: Kind::Value(Ground::I32),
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
                Notice::And,
                "Not drawn, because this version doesn’t show `&&`: `a`.",
                "Not drawn, because this version doesn’t show `&&`: `a`, `m::b`.",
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
                Notice::SecondReference,
                "Not drawn, because a variable initialized with a reference gets another assignment: `a`.",
                "Not drawn, because a variable initialized with a reference gets another assignment: `a`, `m::b`.",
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
