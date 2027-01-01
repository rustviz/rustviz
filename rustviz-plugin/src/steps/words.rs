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
    Parts {
        left: Vec<String>,
        drops: Vec<String>,
    },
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Change {
    Move(Option<String>),
    Assignment(Option<String>),
    End,
    Borrow(Option<String>),
    /// Name the call when the end of its arguments is on a later row.
    Activation {
        call: Option<String>,
        field: Option<String>,
    },
    Read(Option<String>),
    Update(Option<String>),
    /// A field can prevent another use of a reference to the
    /// whole. Name it on the conflicting access only.
    SharedBorrow(Option<String>),
    Reservation(Option<String>),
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BorrowedPlace {
    Binding,
    Referent,
    Named(Vec<String>),
}

impl BorrowedPlace {
    fn remains(&self, owner: &str) -> String {
        let verb = if matches!(self,Self::Named(list) if list.len()>1) {
            "are"
        } else {
            "is"
        };
        format!("{} {verb} still borrowed", self.label(owner))
    }
    fn label(&self, owner: &str) -> String {
        match self {
            Self::Binding => owner.into(),
            Self::Named(objects) => names(objects),
            Self::Referent => format!("what {owner} points to"),
        }
    }
}

impl Borrowing {
    pub const SHARED: Self = Self {
        kind: BorrowKind::Shared,
        through: false,
    };

    /// A selected name such as r.email already denotes the object.
    /// Only a bare pointer needs “what r points to” around its name.
    pub fn named(self, selected: bool) -> Self {
        Self {
            through: self.through && !selected,
            ..self
        }
    }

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
    pub through: bool,
    /// One reservation can coexist with several immutable borrows.
    pub mutable: Option<(Vec<String>, BorrowKind)>,
    /// At least one holder keeps an ancestor alive, or has only
    /// the shared reference produced by a weakening.
    pub indirect: bool,
}

/// Only a construction with checked contents can claim a particular
/// variant or an empty vector. An arbitrary call result has just a type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Product {
    Plain(Kind),
    Variant(Kind, String),
    EmptyVector(Kind),
}

impl Product {
    pub fn ty(&self) -> &Kind {
        match self {
            Self::Plain(t) | Self::Variant(t, _) | Self::EmptyVector(t) => t,
        }
    }

    fn noun(&self) -> String {
        match self {
            Self::Plain(t) => t.noun(),
            Self::Variant(t, v) => format!("{} ({v})", t.noun()),
            Self::EmptyVector(t) => format!("an empty {}", t.spelling()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Supply {
    Through(Pointee),
    Move(String),
    Copy(String),
    Call(String, Kind),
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
    ReplaceParts(String, Vec<String>),
    Call(String),
    Caller,
    Unused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pointee {
    pub pointer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub owner: Option<String>,
}
impl Pointee {
    fn place(&self) -> Option<String> {
        self.field.as_ref().map(|field| match &self.owner {
            Some(owner) => format!("{field} ({owner})"),
            None => field.clone(),
        })
    }
    fn copied(&self, dest: &str) -> String {
        if let Some(field) = self.place() {
            return format!("{field} is copied{dest}");
        }
        let r = &self.pointer;
        match &self.owner {
            Some(x) => format!("{x} is copied{dest} through {r}"),
            None => format!("What {r} points to is copied{dest}"),
        }
    }
    fn receive(&self, verb: &str, drop: bool) -> String {
        let r = &self.pointer;
        let (target, old) = if let Some(field) = self.place() {
            (field, format!(" of {}", self.field.as_ref().unwrap()))
        } else {
            match &self.owner {
                Some(x) => (format!("{x} through {r}"), format!(" of {x}")),
                None => (format!("what {r} points to"), String::new()),
            }
        };
        let mut text = format!("{verb} into {target}.");
        if drop {
            text.push_str(&format!(" The old value{old} is dropped first."));
        }
        text
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ReadFor {
    Transfer(To),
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

/// The older loan can be of an ancestor of the holder's target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReaderTarget {
    pub place: String,
    pub indirect: bool,
}

/// The names holding shared references and the number of
/// distinct borrows they keep. Copies need not add a borrow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Readers {
    pub holders: Vec<String>,
    /// In holder order when at least one loan selects a field.
    pub targets: Option<Vec<ReaderTarget>>,
    pub loans: usize,
}

/// A loan still restricting a record or one of its fields. One
/// issue can have several keepers with different final uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HeldPlace {
    pub place: String,
    pub access: Borrowing,
    pub holders: Vec<String>,
    pub indirect: bool,
    pub until: usize,
}

/// The whole can be unavailable even though another field can
/// still be read. Each list answers a separate question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RecordLine {
    pub name: String,
    pub missing: Vec<(String, usize)>,
    pub readable: Vec<String>,
    pub movable: Vec<String>,
    pub refill: Vec<String>,
    pub loans: Vec<HeldPlace>,
    pub hidden: Option<(String, String)>,
}

/// One explanation at an insertion point. The accompanying
/// permissions determine which edits the explanation can offer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Line {
    Record(Box<RecordLine>),
    MissingRoot {
        field: String,
        owner: String,
        moved: Option<usize>,
        hidden: Option<(String, String)>,
    },
    Empty(String),
    Reference(String, Referent),
    MutableReference(String, Referent),
    Borrowed {
        restriction: Restriction,
        owner: String,
        holders: Vec<String>,
        several: bool,
        until: usize,
        hidden: Option<(String, String)>,
    },
    Invalid {
        through: bool,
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

/// A single pointer can lend both the whole referent and one of
/// its fields. Neither can stand in for the other at retirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum SurvivingPlace {
    Named(String),
    Pointee(String),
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
        access: Borrowing,
        weakened: bool,
        name: String,
        owner: String,
    },
    CallBorrow {
        /// The qualified subject of this particular address.
        field: Option<String>,
        access: Borrowing,
        readers: Option<Readers>,
        /// The base of this loan closes before the call.
        closes: bool,
        weakened: bool,
        joined: bool,
        call: String,
        owner: String,
        still: Option<BorrowedPlace>,
    },
    Returned {
        access: Borrowing,
        call: String,
        owner: String,
        still: Option<BorrowedPlace>,
    },
    Survives {
        owners: Vec<SurvivingPlace>,
        held: Vec<String>,
        waiting: Vec<String>,
    },
    Read(String),
    Remainder(String, Vec<String>),
    /// The proper, nonempty subset present after a move
    /// between two fields of the same binding.
    AfterAssignment(Vec<String>),
    Restored(String),
    ReplacedParts(Vec<String>),
    Release {
        access: Borrowing,
        still: Option<BorrowedPlace>,
        last: String,
        line: usize,
        owner: String,
    },
    Heading(String, Kind),
    ReferencedField(String, Kind, String),
    Fixed(String),
    FixedField(String, String),
    SharedField(String, String),
    FixedReference(String),
    Scope(String, usize),
    Parameter(String, Kind),
    Empty(String),
    Assigned(String, Kind),
    Move(String, To),
    Copy(String, To),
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
    Leaves(String, Kind, Exit),
    Function(String),
    TemporaryEnd(Kind, usize),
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
    } else {
        owner.to_owned()
    }
}

fn names(list: &[String]) -> String {
    match list {
        [first] => first.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        [] => unreachable!(),
    }
}

fn end_of_borrow(owner: &str, access: Borrowing, still: &Option<BorrowedPlace>) -> String {
    let target = access.target(owner);
    let kind = if access.kind == BorrowKind::Shared {
        "immutable"
    } else {
        "mutable"
    };
    let mut end = format!("this {kind} borrow of {target} ends here");
    if let Some(place) = still {
        end.push_str(&format!(", but {}", place.remains(owner)));
    }
    end.push('.');
    end
}

fn drop_fields(fields: &[String], when: &str) -> String {
    let how = if fields.len() == 1 { "is" } else { "are" };
    let order = if fields.len() == 1 {
        ""
    } else {
        ", in that order"
    };
    format!("{} {how} dropped {when}{order}.", names(fields))
}

impl RecordLine {
    fn say(&self, allowed: Permissions) -> String {
        let mut sentences = vec![];
        let name = &self.name;
        if let Some((old, here)) = &self.hidden {
            sentences.push(format!("Here {old} means {here}."));
        }
        for (field, row) in &self.missing {
            sentences.push(format!("{field} moved on L{row}."));
        }
        let whole = !self.missing.is_empty() || !self.readable.is_empty();
        if whole {
            if allowed.through().is_some() {
                sentences.push(format!("You can’t use *{name} as a whole."));
            } else {
                sentences.push(format!("You can’t use {name} as a whole."));
            }
            if !self.readable.is_empty() {
                sentences.push(format!("You can still read {}.", names(&self.readable)));
            }
        }
        for loan in &self.loans {
            let who = names(&loan.holders);
            let HeldPlace {
                place,
                access,
                until,
                ..
            } = loan;
            let place = if access.through && access.kind != BorrowKind::Reserved {
                format!("What {place} points to")
            } else {
                access.target(place)
            };
            let words = match access.kind {
                BorrowKind::Shared if loan.indirect => {
                    format!("{place} is still borrowed immutably through {who}")
                }
                BorrowKind::Shared => format!("{place} is borrowed immutably by {who}"),
                BorrowKind::Mutable if loan.indirect || loan.holders.len() > 1 => {
                    format!("{place} is still borrowed mutably through {who}")
                }
                BorrowKind::Mutable => format!("{place} is borrowed mutably by {who}"),
                BorrowKind::Reserved => format!("{who} has reserved a mutable borrow of {place}"),
            };
            sentences.push(format!("{words}. This borrow ends on L{until}."));
        }
        if !whole && self.hidden.is_none() {
            let reservation = self.loans.iter().find(|l| {
                l.access.kind == BorrowKind::Reserved && !l.access.through && &l.place == name
            });
            if let Some(loan) = reservation.filter(|_| allowed.read()) {
                let call = names(&loan.holders);
                sentences.push(format!(
                    "Until {call} begins, you can only read {name} or borrow it immutably."
                ));
            } else if allowed.through().is_some_and(|t| t.read) {
                sentences.push(format!(
                    "You can read through {name}, but you can’t assign to *{name} here."
                ));
            } else if allowed.read() {
                sentences.push(format!(
                    "You can read {name}, but you can’t borrow it mutably here."
                ));
            } else {
                sentences.push(format!("You can’t use {name} here."));
            }
        }
        if !self.movable.is_empty() {
            sentences.push(format!("You can also move {}.", names(&self.movable)));
        }
        if !self.refill.is_empty() {
            sentences.push(format!("You can assign to {}.", names(&self.refill)));
        }
        if allowed.offers_assignment() {
            sentences.push(format!("You can give {name} a new value."));
        }
        sentences.join(" ")
    }
}

impl Line {
    fn say(&self, allowed: Permissions) -> String {
        use Line::*;
        match self {
            Record(r) => r.say(allowed),
            MissingRoot {
                field,
                owner,
                moved,
                hidden,
            } => {
                let why = match moved {
                    Some(row) => format!("{owner} moved on L{row}"),
                    None => format!("{owner} has no value yet"),
                };
                let mut text = format!("{why}, so you can’t use {field}.");
                if let Some((old, here)) = hidden {
                    text.push_str(&format!(" Here {old} means {here}."));
                }
                text
            }
            Empty(x) => format!("{x} has no value yet."),
            Reference(name, referent) | MutableReference(name, referent) => {
                let object = match referent {
                    Referent::Local(x) => x.clone(),
                    Referent::External(ty) => ty.noun(),
                    Referent::Literal => "a string literal".into(),
                };
                if matches!(self, MutableReference(..)) {
                    let mut text = format!("{name} is a mutable reference to {object}.");
                    if allowed.through().is_some_and(|t| t.read && t.write) {
                        text.push_str(&format!(" You can read or write through {name}."));
                    }
                    text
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
                if !holders.is_empty() {
                    let names = names(holders);
                    let how = if restriction.indirect {
                        "is still borrowed immutably through"
                    } else {
                        "is borrowed immutably by"
                    };
                    loan.push(format!("{what} {how} {names}."));
                }
                let mut reservation = None;
                if let Some((keep, kind)) = &restriction.mutable {
                    let by = names(keep);
                    loan.push(if *kind == BorrowKind::Mutable {
                        let how = if restriction.indirect || keep.len() > 1 {
                            "is still borrowed mutably through"
                        } else {
                            "is borrowed mutably by"
                        };
                        let mut sentence = format!("{what} {how} {by}");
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
                loan.push(format!("{end} ends on L{until}."));
                if let Some((spelling, by)) = hidden {
                    return format!(
                        "{owner} has a value, but here {spelling} means {by}. {}",
                        loan.join(" ")
                    );
                }
                if let Some(access) = allowed.through() {
                    loan.push(match (!access.read, allowed.offers_assignment()) {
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
                    loan.push(format!(
                        "While it’s borrowed, you can only read {owner} or borrow it immutably."
                    ));
                }
                loan.join(" ")
            }
            Invalid {
                through,
                name,
                owner,
                cause,
                line,
                hidden,
            } => {
                let change = match cause {
                    Change::Move(_) => "moved",
                    Change::Assignment(_) => "was reassigned",
                    Change::End => "went out of scope",
                    Change::Borrow(_) | Change::Activation { .. } | Change::Reservation(_) => {
                        "was borrowed mutably"
                    }
                    Change::Read(_) => "was read",
                    Change::SharedBorrow(_) => "was borrowed immutably",
                    Change::Update(_) => "was updated",
                };
                let subject = match cause {
                    Change::Assignment(Some(field))
                    | Change::Update(Some(field))
                    | Change::Move(Some(field))
                    | Change::Read(Some(field))
                    | Change::Borrow(Some(field))
                    | Change::Reservation(Some(field))
                    | Change::Activation {
                        field: Some(field), ..
                    }
                    | Change::SharedBorrow(Some(field)) => format!("{owner}.{field}"),
                    _ => subject(owner, *through),
                };
                let mut sentence = format!("{subject} {change}");
                if let Change::Activation {
                    call: Some(call), ..
                } = cause
                {
                    sentence.push_str(&format!(" once {call}’s arguments were ready,"));
                }
                sentence.push_str(&format!(" on L{line}, {}", unavailable(name, allowed)));
                if let Some((spelling, by)) = hidden {
                    sentence.push_str(&format!(", and here {spelling} means {by}"));
                }
                sentence.push('.');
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
                ReadFor::Calculation => format!("{} for this calculation.", purpose.copied("")),
                ReadFor::Assignment => format!("{} before the assignment.", purpose.copied("")),
                ReadFor::Unused => format!("{} and the copy isn’t kept.", purpose.copied("")),
            },
            IndirectWrite(target, ty, from) => {
                let how = match from {
                    WriteFrom::Binding(y) if ty.moves() => format!("{y} moves"),
                    WriteFrom::Binding(y) => format!("{y} is copied"),
                    WriteFrom::Through(p) => p.copied(""),
                    WriteFrom::Call(f) if ty.moves() => format!("{f} moves {}", ty.noun()),
                    WriteFrom::Call(f) => format!("The result of {f} goes"),
                    WriteFrom::Literal => "This value goes".into(),
                    WriteFrom::Calculation => "The result of this calculation goes".into(),
                    WriteFrom::Saved(q) => format!("The copy read through {q} goes"),
                };
                target.receive(&how, ty.needs_drop())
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
                    Supply::Through(p) => p.copied(""),
                    Supply::Move(x) => format!("{x} moves"),
                    Supply::Copy(x) => format!("{x} is copied"),
                    Supply::Call(f, ty) => format!("The result of {f} {}", verb(ty)),
                    Supply::Calculation => "The result of this calculation goes".into(),
                    Supply::Block => "The result of this block goes".into(),
                    Supply::Unit => "The unit value () goes".into(),
                    Supply::Built(n, ty) => format!("◇{n} is complete. It {}", verb(ty)),
                };
                format!("{action} into {recipient}.")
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
                    Delivery::ReplaceParts(x,fields)=>format!("◇{number} moves into {x}. {}",drop_fields(fields,"first")),
                    Delivery::Replace(x) => {
                        format!("◇{number} moves into {x}. The old value of {x} is dropped first.")
                    }
                    Delivery::Call(f) => format!("{complete} It {verb} to {f}."),
                    Delivery::Caller => format!("{complete} It {verb} to the caller."),
                    Delivery::Unused => format!("◇{number} is complete and isn’t kept."),
                }
            }
            ReferencedField(x,ty,owner)=> format!("{x}: {}. You can’t move it out through {owner}.",ty.spelling()),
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
            SharedField(owner,place) => format!("{owner} is an immutable reference, so you can’t assign to {place} or borrow it mutably."),
            FixedField(owner,place) => format!("{owner} isn’t mut, so you can’t assign to {place} or borrow it mutably."),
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
                weakened,
            } => {
                if *weakened {
                    let from = subject(owner, access.through);
                    return format!(
                        "{from} is borrowed mutably, and {name} is an immutable reference to it."
                    );
                }
                format!("{name} {}.", access.action(owner))
            }
            CallBorrow {
                field,
                readers,
                closes,
                weakened,
                call,
                owner,
                access,
                joined,
                still,
            } => {
                let borrowed = field.as_deref().unwrap_or(owner);
                let target = access.target(borrowed);
                if *weakened {
                    let from = subject(borrowed, access.through);
                    if *closes {
                        return format!("{call} receives an immutable reference. {from} is borrowed mutably.");
                    }
                    return format!("{call} receives an immutable reference. {from} is borrowed mutably until {call} returns.");
                }
                if *closes {
                    return format!("{call} {}.", access.action(borrowed));
                }
                if access.kind == BorrowKind::Reserved && !joined {
                    let mut text = format!("{call} reserves a mutable borrow of {target}.");
                    if let Some(earlier) = readers {
                        let who = names(&earlier.holders);
                        let verb = if earlier.holders.len()==1 {"borrows"} else {"borrow"};
                        let finish = match earlier.loans {
                            1 => "this immutable borrow ends".to_owned(),
                            2 => "both immutable borrows end".to_owned(),
                            n => format!("all {n} immutable borrows end"),
                        };
                        if let Some(targets)=&earlier.targets {
                            for (holder,ReaderTarget{place,indirect}) in earlier.holders.iter().zip(targets) {
                                if *indirect{
                                    text.push_str(&format!(" {holder} keeps the immutable borrow of {place} alive."));
                                }else{
                                    text.push_str(&format!(" {holder} borrows {place} immutably."));
                                }
                            }
                            text.push_str(&format!(" That’s allowed because {finish} before {call} uses its mutable borrow."));
                        } else {
                            text.push_str(&format!(" That’s allowed while {who} {verb} {target}, because {finish} before {call} uses its mutable borrow."));
                        }
                    } else {
                        text.push_str(" The reservation still allows reads.");
                    }
                    return text;
                }
                let mut text = format!("{call} {} until it returns.", access.action(borrowed));
                if let Some(place) = still {
                    text.push_str(&format!(" After that, {}.", place.remains(owner)));
                }
                text
            }
            Returned {
                call,
                owner,
                access,
                still,
            } => {
                let target = access.target(owner);
                match access.kind {
                    BorrowKind::Shared | BorrowKind::Mutable => format!("{call} has returned, so {}", end_of_borrow(owner, *access, still)),
                    BorrowKind::Reserved => format!("{call} borrows {target} mutably for the call. That borrow ends when {call} returns."),
                }
            }
            Survives { owners, held, waiting } => {
                let what = match &owners[..] {
                    [SurvivingPlace::Pointee(_)] => "What it pointed to".to_owned(),
                    _ => names(&owners.iter().map(|place| match place {
                        SurvivingPlace::Named(x) => x.clone(),
                        SurvivingPlace::Pointee(p) => format!("*{p}"),
                    }).collect::<Vec<_>>()),
                };
                let stay=if owners.len()>1{"stay"}else{"stays"};
                let mut text=if held.is_empty() {
                    format!("{what} {stay} borrowed.")
                } else {
                    let verb = if held.len() == 1 { "is" } else { "are" };
                    format!(
                        "{what} {stay} borrowed, because {} {verb} still used.",
                        names(held)
                    )
                };
                for call in waiting {
                    text.push_str(&format!(" {call} still needs the reference."));
                }
                text
            }
            Read(x) => format!("{x} is read here."),
            Release {
                access,
                last,
                owner,
                line,
                still,
            } => format!(
                "{last} isn’t used after L{line}, so {}",
                end_of_borrow(owner, *access, still)
            ),
            Empty(x) => format!("{x} has no value yet."),
            Assigned(x, Kind::STR) => {
                format!("{x} is assigned an immutable reference to a string literal.")
            }
            Assigned(x, ty) => format!("{x} is assigned {}.", ty.noun()),
            Move(x, to) => format!("{x} moves {}.", to.phrase()),
            UnusedCopy(x) => format!("{x} is copied, but the copy isn’t used."),
            Copy(x, to) => format!("{x} is copied {}.", to.phrase()),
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
            Result(f, ty, To::Named(x)) => format!("The {} from {f} goes into {x}.", ty.spelling()),
            Result(f, ty, To::Caller) => format!("{f} returns {} to the caller.", ty.noun()),
            Return(ty) => {
                let mut noun = ty.noun();
                noun[..1].make_ascii_uppercase();
                format!("{noun} is returned to the caller.")
            }
            Remainder(x,fields)=>match fields.as_slice() {
                []=>format!("No fields remain in {x}."),
                [one]=>format!("{one} stays in {x}."),
                _=>format!("{} stay in {x}.",names(fields)),
            },
            AfterAssignment(fields) => {
                let verb = if fields.len()==1 {"has a value"} else {"have values"};
                format!("After the assignment, only {} {verb}.",names(fields))
            }
            Restored(owner)=>format!("After the assignment, {owner} has all its fields again."),
            ReplacedParts(fields)=>drop_fields(fields,"here"),
            Replaced(x, Kind::STRING) => format!("The String that {x} owned is dropped here."),
            Replaced(x, _) => format!("The old value of {x} is dropped here."),
            Leaves(x, ty, why) => {
                let end = format!("{x} goes out of scope.");
                match why {
                    Exit::Plain => end,
                    Exit::Parts {left,drops}=>{
                        if !drops.is_empty() {format!("{end} {}",drop_fields(drops,"here"))}
                        else { match left.as_slice() {
                            []=>format!("{end} All its fields have moved."),
                            [one]=>format!("{end} {one} needs no drop."),
                            _=>format!("{end} {} need no drop.",names(left)),
                        }}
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
pub enum FieldLimit {
    Pattern,
    Number,
    Update,
    Reference,
    Nested,
    Through,
    Temporary,
    Packed,
    Base,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum MethodLimit {
    Trait,
    NoSelf,
    TypedSelf,
    Parameters,
    Record,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Notice {
    Outside,
    Field(FieldLimit),
    If,
    Match,
    BlockAssignment,
    MutableBlock,
    Method(MethodLimit),
    DropCall,
    VectorElements,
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
            Self::If if one => "it has an `if`",
            Self::If => "each has an `if`",
            Self::Match if one => "it has a `match`",
            Self::Match => "each has a `match`",
            Self::Field(FieldLimit::Pattern) => "a pattern names a struct or a variant",
            Self::Field(FieldLimit::Number) => "a field is named by number",
            Self::Field(FieldLimit::Update) => "an update takes fields from another value",
            Self::Field(FieldLimit::Reference) => "a struct has a reference field",
            Self::Field(FieldLimit::Nested) => "an access goes through two fields",
            Self::Field(FieldLimit::Through) => {
                "a field needs a dereference other than through one reference variable"
            }
            Self::Field(FieldLimit::Temporary) => "a field belongs to a temporary",
            Self::Field(FieldLimit::Packed) => "a field belongs to a packed struct",
            Self::Field(FieldLimit::Base) => {
                "a field access doesn’t start from a local variable by name"
            }
            Self::BlockAssignment => "an assignment has a block on the right",
            Self::MutableBlock => "a block gives a mutable reference",
            Self::Method(MethodLimit::Trait) => "the function belongs to a trait",
            Self::Method(MethodLimit::NoSelf) => "a function in an `impl` has no `self` parameter",
            Self::Method(MethodLimit::TypedSelf) => "`self` has an explicit type",
            Self::Method(MethodLimit::Parameters) => {
                "the `impl` or its type has parameters or bounds"
            }
            Self::Method(MethodLimit::Record) => {
                "the `impl` must name a local struct with named fields"
            }
            Self::DropCall if one => "it calls `drop`",
            Self::DropCall => "each calls `drop`",
            Self::VectorElements if one => "it uses `vec!` with elements",
            Self::VectorElements => "each uses `vec!` with elements",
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
    use super::super::answer::{Answer, State, Through};
    use super::{Claim, Line};
    pub fn readable(line: Line) -> Claim {
        example(line, true, false, None)
    }
    pub fn unavailable(line: Line) -> Claim {
        example(line, false, false, None)
    }
    pub fn replaceable(line: Line) -> Claim {
        example(line, false, true, None)
    }

    pub fn restricted_pointer(line: Line, read: bool, assign: bool) -> Claim {
        example(line, read, assign, Some(Through { read, write: false }))
    }

    fn example(line: Line, read: bool, assign: bool, through: Option<Through>) -> Claim {
        let answer = Answer {
            fields: vec![],
            state: State::Full(0),
            hidden_by: None,
            demands: vec![],
            invalid: None,
            read,
            exclusive: false,
            take: None,
            assign,
            through,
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
                field: None,
                readers: None,
                closes: false,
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
        assert_eq!(
            Returned {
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
                until: 9,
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
                until: 7,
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
                until: 7,
                several: false,
                hidden: Some((x(), "x₂".into()))
            })
            .say(),
            "x₁ has a value, but here x means x₂. x₁ is borrowed immutably by r. This borrow ends on L7."
        );
        assert_eq!(
            Release {
                access: Borrowing::SHARED,
                last: r(),
                still: Some(BorrowedPlace::Binding),
                owner: x(),
                line: 7
            }
            .say(),
            "r isn’t used after L7, so this immutable borrow of x ends here, but x is still borrowed."
        );
        let expired = |cause| {
            unavailable(Line::Invalid {
                through: false,
                name: r(),
                owner: x(),
                cause,
                line: 9,
                hidden: None,
            })
            .say()
        };
        assert_eq!(
            expired(Change::Move(None)),
            "x moved on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::Assignment(None)),
            "x was reassigned on L9, so you can’t use r."
        );
        assert_eq!(
            expired(Change::End),
            "x went out of scope on L9, so you can’t use r."
        );
        assert_eq!(
            unavailable(Line::Invalid {
                through: false,
                name: "r₁".into(),
                owner: x(),
                line: 9,
                cause: Change::Move(None),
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
            (Copy(x(), To::Caller), "x is copied to the caller."),
            (
                SameValue("q".into(), "r".into()),
                "q and r point to the same value.",
            ),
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
                "◇3 moves into x. The old value of x is dropped first.",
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
                Notice::If,
                "Not drawn, because it has an `if`: `a`.",
                "Not drawn, because each has an `if`: `a`, `m::b`.",
            ),
            (
                Notice::Match,
                "Not drawn, because it has a `match`: `a`.",
                "Not drawn, because each has a `match`: `a`, `m::b`.",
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
                Notice::VectorElements,
                "Not drawn, because it uses `vec!` with elements: `a`.",
                "Not drawn, because each uses `vec!` with elements: `a`, `m::b`.",
            ),
            (
                Notice::Method(MethodLimit::NoSelf),
                "Not drawn, because a function in an `impl` has no `self` parameter: `a`.",
                "Not drawn, because a function in an `impl` has no `self` parameter: `a`, `m::b`.",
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
