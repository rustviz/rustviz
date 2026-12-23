//! What the account says, as values. A `Claim` is one sentence with its
//! parts as fields: which place, which line, who keeps a borrow, until when.
//! `say` finds the parts out, and nothing there is text yet; every word of
//! English is in `long`. A form of a claim has to name each of its fields,
//! else it doesn't compile: so none can lose a holder or a line unnoticed.
//!
//! The same values go as data to whoever checks the texts (`Serialize`).
use super::closures::Does;
use super::ways::Case;
use crate::facts::PlaceId;
use serde::Serialize;

/// A place, or what stands for one, in the words of the source.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Name {
    pub text: String,
    /// The place it names. (`None`: only a word of the source is known.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<PlaceId>,
}
impl Name {
    pub fn of(place: &PlaceId, text: impl Into<String>) -> Self { Name { text: text.into(), place: Some(place.clone()) } }
    /// As code has it: `s`, not `s from L4`.
    pub fn bare(&self) -> &str { self.text.split(" from L").next().unwrap_or(&self.text).trim_start_matches("the first ").trim_start_matches("the second ") }
    /// A name for a second variable.
    pub fn another(&self) -> &'static str { if self.bare() == "other" { "another" } else { "other" } }
    /// `*r`: what is borrowed through `r`, told by the name of `r`.
    pub fn front(&self) -> Self { Name { text: self.text.trim_start_matches('*').to_owned(), place: self.place.clone() } }
}
impl From<String> for Name { fn from(text: String) -> Self { Name { text, place: None } } }
impl From<&str> for Name { fn from(text: &str) -> Self { Name { text: text.to_owned(), place: None } } }
thread_local! { static WORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// (While a sentence is put into words, a name from the code carries a mark that `display_text` takes away: so a
/// variable called `what` isn't taken for a word of ours, see `up`.)
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = self.place.is_some() && self.text.split_once(' ').is_none_or(|(_, rest)| rest.starts_with("from L"));
        if code && WORDING.get() { write!(f, "{}", crate::expr_visitor_utils::SCOPE_MARK)?; }
        f.write_str(&self.text)
    }
}
impl std::ops::Deref for Name { type Target = str; fn deref(&self) -> &str { &self.text } }
// (Two names are the same if a reader can't tell them apart.)
impl PartialEq for Name { fn eq(&self, other: &Self) -> bool { self.text == other.text } }
impl Eq for Name {}

/// Several names: all of them, or one of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Names { All(Vec<Name>), One(Vec<Name>) }
impl Names {
    pub fn of(&self) -> &[Name] { match self { Names::All(n) | Names::One(n) => n } }
    pub fn is_empty(&self) -> bool { self.of().is_empty() }
}
impl std::fmt::Display for Names {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&match self { Names::All(n) => list(n, "and"), Names::One(n) => list(n, "or") }) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum How { Shared, Mutable }
impl How {
    pub fn adverb(self) -> &'static str { if self == How::Shared { "immutably" } else { "mutably" } }
    pub fn adjective(self) -> &'static str { if self == How::Shared { "immutable" } else { "mutable" } }
}

/// What a value borrows on every way here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Borrows {
    pub sure: Vec<Name>,
    /// On some of the ways. `one`: on each way one of them.
    pub open: Vec<Name>,
    pub one: bool,
    /// All of the open ones on the same ways.
    pub together: bool,
}
impl std::fmt::Display for Borrows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Borrows { sure, open, one, together } = self;
        let rest = if *one { format!("either {}", list(open, "or")) } else { list(open, if *together { "and" } else { "or" }) };
        match (sure.is_empty(), open.is_empty()) {
            (_, true) => write!(f, "borrows {}", list(sure, "and")),
            (true, _) if *one => write!(f, "borrows {rest}"),
            (true, _) => write!(f, "may borrow {rest}"),
            _ if *one => write!(f, "borrows {} and {rest}", list(sure, "and")),
            _ => write!(f, "borrows {} and may borrow {rest}", list(sure, "and")),
        }
    }
}

/// How long a borrow lasts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Until {
    /// `anew`: the variable is used again later, with another value.
    LastUse { of: Names, line: usize, anew: bool },
    NewValue { of: Name, line: usize },
    Dropped { what: Name, line: usize },
    Line(usize),
    /// Several ends: as long as these use it.
    Used { by: Names },
}
impl std::fmt::Display for Until {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Until::LastUse { of, line, anew: false } => write!(f, " until {of}’s last use on L{line}"),
            Until::LastUse { of, line, anew: true } => write!(f, " until {of}’s last use with this value on L{line}"),
            Until::NewValue { of, line } => write!(f, " until {of} gets a new value on L{line}"),
            Until::Dropped { what, line } => write!(f, " until {what} is dropped on L{line}"),
            Until::Line(line) => write!(f, " until L{line}"),
            Until::Used { by } => write!(f, " for as long as {by} uses it"),
        }
    }
}

/// Why a borrow ends here: what happens to whoever kept it last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Why {
    /// `anew`: the variable gets another value later.
    LastUse { of: Name, anew: bool },
    /// Several had it to the end.
    NoneUsed { of: Vec<Name> },
    NewValue { of: Name },
    NewUnused { of: Name },
    /// `old`: at a new value. `unsure`: only if it still has one.
    Dropped { what: Name, old: bool, unsure: bool },
    OutOfScope { what: Name },
    /// The variable exists only on other ways.
    Nobody,
    LoopOver,
}
impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::NoneUsed { of } => write!(f, "{} aren’t used after this", list(of, "and")),
            Why::LastUse { of, anew: true } => write!(f, "{of} isn’t used again with this value"),
            Why::LastUse { of, anew: false } => write!(f, "{of} isn’t used after this"),
            Why::NewValue { of } => write!(f, "{of} gets a new value"),
            Why::NewUnused { of } => write!(f, "The new value of {of} isn’t used"),
            Why::Dropped { what, old: true, unsure: true } => write!(f, "If {what} still has its old value, that is dropped"),
            Why::Dropped { what, old: true, unsure: false } => write!(f, "The old value of {what} is dropped"),
            Why::Dropped { what, old: false, unsure: true } => write!(f, "If {what} still has its value, that is dropped"),
            Why::Dropped { what, old: false, unsure: false } => write!(f, "{what} is dropped"),
            Why::OutOfScope { what } => write!(f, "{what} goes out of scope"),
            Why::Nobody => f.write_str("Nothing uses it after this"),
            Why::LoopOver => f.write_str("The loop is over"),
        }
    }
}

/// Who gets what this body returns: a closure is called by whoever has it.
/// (`Function`: the closure is written as an argument for it.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Caller { OfFunction, OfClosure, Function(String) }
impl std::fmt::Display for Caller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(match self { Caller::OfFunction => "the caller", Caller::OfClosure => "the closure’s caller", Caller::Function(n) => n }) }
}

/// Where a value goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum To {
    Place(Name),
    Call(String),
    /// Into a tuple, struct or variant that this call gets.
    ArgumentFor(String),
    ThisCall,
    Drop,
    DropHere,
    Closure(Option<Name>),
    /// Into the closure that this call gets.
    ClosureFor(String),
    Match,
    Building,
    Caller(Caller),
    ClosureForCaller(Caller),
    ValueForCaller(Caller),
}

/// Who makes a borrow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum By { Call(String), ThisCall, ThisLine, ForLoop, Holder(Name), Closure(Name), Nobody }
/// What becomes of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Then {
    /// Nothing more is known than that it is made.
    Made,
    OnlyHere,
    WhenReady,
    ForLoop,
    /// `who` has it from now on.
    For(Names),
    Keeps { who: Names, until: Until },
    Lasts(Until),
    /// For the value that goes into this later.
    Into(Name),
    FromHere,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Drops { Nothing, Value, Noun(String), With(Name) }
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum OldOne { Value, ValueOf { what: Name }, WasEmpty, Dropped, IfAny, Rest, MovedOut { line: Option<usize> }, HadNone, PartsMoved { parts: Vec<Name> }, NoNeed }
/// What a place lacks on one way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Lacks { Value, MovedOut { line: Option<usize> }, Parts(Vec<Name>) }
/// What is unclear about a place on the ways here together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Unclear { PartMoved, PartGone, AllOrPart, Nothing, MayHaveMoved, OnSomeWays }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Sure { Is, /** By one, then another. */ InTurn, MayStill }
/// Who has a borrow besides those who have it all along.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Held { pub by: Vec<Name>, pub on: Rows }
/// On which rows: up to its last use there, or from the value on that brings it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Rows { All, Until(usize), From(usize), Between(usize, usize), Perhaps }
/// How long a line's limits hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum While { Line(usize), LoopOn(usize), Loop, Dropped(Name), Used(Names), Open }
/// What one can't do with a borrowed place. (`what`: the parts that are lent,
/// if it isn't the place itself.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Limits { NoUse { what: Option<Names> }, NoMove, Read { what: Option<Names>, copy: bool } }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Either { No, Way, Pass }
/// Which runs of a closure's body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Runs { Each(Name), Once(Name), Closure, ThisCall }
/// What a closure does with a variable around it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Catches { Owns(Name), Borrows(Name, How) }

/// What happens to a variable next, on one of several paths. (In the order of
/// how much it matters to the value.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Next { Moves, Dropped, Gets, Borrowed { mutably: bool }, Read }

/// Why a value that isn't `Copy` can't move out of its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Keeps { Reference(Name), Drop { noun: String } }

/// What needs a variable's `mut`, on the line the claim names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Needed {
    Changes,
    /// A reference gets a new value: "changes" could mean what it points to.
    Assigns,
    Borrows,
    /// `&raw mut x`
    RawPointer,
    Method(String),
    /// It is a closure, and is called.
    Call,
    /// A closure made there borrows it mutably.
    ClosureBorrows,
    /// A closure made there takes it along by value (`copied`: a copy) and
    /// changes it or borrows it mutably.
    Closure { changes: bool, copied: bool },
}
impl Needed {
    pub fn why(&self, line: usize) -> String {
        match self {
            Needed::Changes => format!("L{line} changes it"),
            Needed::Assigns => format!("L{line} assigns to it"),
            Needed::Borrows => format!("L{line} borrows it mutably"),
            Needed::RawPointer => format!("L{line} takes a mutable raw pointer"),
            Needed::Method(m) => format!("{m} on L{line} borrows it mutably"),
            Needed::Call => format!("the call on L{line} borrows it mutably"),
            Needed::ClosureBorrows => format!("the closure on L{line} borrows it mutably"),
            Needed::Closure { changes, copied } => format!("the closure on L{line} {} {}{}", if *changes { "changes" } else { "borrows" }, if *copied { "its copy" } else { "it" }, if *changes { "" } else { " mutably" }),
        }
    }
}

/// One sentence. (`noun`: a type in the words of the source, `None` if it has
/// no name a reader would know.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Claim {
    // ---- a value goes somewhere
    Moves { what: Name, to: To },
    OnlyTheReference,
    CantUseAfter { what: Name, whole: bool, until_new: bool },
    CopiedTo { what: Name, to: Name, into: bool },
    CopiedToCaller { caller: Caller, what: Name },
    CopiedToCallerBorrowed { caller: Caller, what: Name },
    CopiedIntoNew { what: Name, noun: Option<String> },
    /// `v[i]`, `v[i..]`
    Indexes { what: Name },
    /// Into a closure that takes what it uses with it.
    CopiedIntoClosure { what: Name, to: To },
    Reads { what: Name, only: bool, also: bool },
    NotUsedAfter { what: Name },
    GoesAlong { whole: Name, from: Name, copied: bool, what: Name },
    GoesWithIt { what: Name },
    // ---- a value arrives
    Arrives { noun: Option<String>, inside: String, copied: bool, to: Name },
    Gets { what: Name, from: Name },
    NextElement { what: Name, of: String },
    NextMoves { noun: String, to: Name },
    GetsNext { what: Name, noun: Option<String> },
    CopiedFromInside { of: Name, to: Name },
    Goes { what: Name, to: Name, copied: bool },
    OwnsNow { who: Name, noun: Option<String> },
    WaitsForLet { arm: bool, to: Name, line: usize },
    GetsAsPart { what: Name, new: bool, whole: Name },
    ChangesBehind { through: Name },
    HolderBorrows { who: Name, borrows: Borrows },
    Changes { what: Name, needs_mut: Option<Name> },
    ChangesThrough { what: Names, inside: bool, through: Name },
    ChangesInside { what: Name },
    PointsTo { what: Name, to: Names, into: bool },
    NewReference { what: Name },
    KeepsBorrowed { what: Vec<Name> },
    GetsNew { what: Name, noun: Option<String> },
    Old(OldOne),
    /// `sure`: it surely borrows them. `many`: there are several.
    ItBorrows { borrows: Borrows, sure: bool, many: bool, who: Name },
    HoldsNow { what: Name, owns: bool, noun: Option<String> },
    OneMore { what: Name, noun: String },
    NotCloned,
    GetsResult { what: Name, noun: String, of: String },
    ResultMovesInto { noun: String, of: String, to: Name },
    GetsFromResult { what: Name, of: String },
    GetsValueOf { what: Name, of: &'static str },
    ClosureAt { what: Name, line: usize },
    ItCatches { what: Vec<Catches> },
    HoldsClosure { what: Name, catches: Vec<Catches> },
    RunsWhenCalled { what: Name },
    Completed { what: Name, whole: Name, line: usize },
    Passed { caller: Caller, moves: bool, noun: String, to: Name },
    // ---- a borrow
    BorrowMade { by: By, what: Name, how: How, then: Then },
    LoopKeeps { by: String, what: Name, how: How },
    /// A value from the loop can take the borrow along.
    CanKeep { who: Names },
    MayComeFrom { who: Name, what: Name, until: Option<Until> },
    ArmGets { who: Name, what: Name, by: &'static str, line: usize },
    IfMatches { who: Names },
    BorrowLasts(Until),
    GoesOnInCaller { caller: Caller },
    ForResult { what: Name, how: How },
    IfReturned { caller: Caller, what: Name },
    /// (`root`, here and below: what stays borrowed.)
    CallerGetsFrom { caller: Caller, held: bool, from: Name, root: Name },
    CallerGetsRef { caller: Caller, to: Name },
    ResultBorrows { caller: Caller, what: Name, how: How, root: Name },
    ResultInto { caller: Caller, how: How, what: Name, root: Name },
    // ---- a borrow ends
    /// `line`: it ended there already, on a way without a mark of its own.
    BorrowEnds { why: Option<Why>, how: How, of: Vec<Name>, line: Option<usize> },
    NotBorrowedAfter { of: Vec<Name> },
    /// `sure`: on every way here.
    StaysBorrowed { what: Name, through: Vec<Name>, sure: bool },
    Happens(Why),
    // ---- a scope ends
    OutOfScope { what: Name, drops: Drops },
    DroppedIfNeeded,
    DroppedIfThere,
    DroppedWhen { noun: Option<String>, when: Option<Case> },
    OnlyBoxes { moved: Vec<Name>, many: bool },
    MovedBefore { moved: Vec<Name> },
    RestDropped { of: Name },
    LeftDropped,
    LeftDroppedWhen { when: Case },
    LeftDroppedIfAny,
    /// It is dropped; on these ways only a part of it is left.
    OnlyRestWhen { noun: Option<String>, when: Case },
    NothingLeft,
    ItMovedOut { line: Option<usize>, nothing_dropped: bool },
    NeverGetsValue { what: Name },
    /// `rest`: a part of it moved out before.
    TemporaryDropped { noun: String, rest: bool, when: Option<Case> },
    TemporaryEmpty { noun: String },
    TemporaryLeft { noun: String },
    TemporaryPart { noun: String },
    TemporaryOnly { noun: String, when: Case },
    ThisIs { noun: String },
    TemporaryMaybe { noun: String },
    PartMovedBefore { what: Name, line: Option<usize> },
    OnlyThisEnds { what: Name },
    PartOutOfScope { what: Name, whole: Name },
    BelongsTo { what: Name, whole: Option<Name> },
    // ---- a state
    NotInScope { what: Name, line: usize },
    LoopItems,
    MovedOut { what: Name, line: Option<usize> },
    CantUse { what: Name, until_new: bool },
    DeadCodeCounts { what: Name },
    NoValue { what: Name, yet: bool },
    PartsMovedOut { parts: Vec<Name>, whole: Name },
    StillUsable { what: Vec<Name> },
    LacksWhen { what: Name, ways: Vec<(Lacks, Case)>, whole: bool },
    /// It moved out on every way, all of it or a part; only these gave it back.
    WholeOnly { what: Name, when: Case },
    /// It moved out on every way, and only these ways gave it back.
    GivenBack { what: Name, gone: Lacks, when: Case },
    Unclear { what: Name, why: Unclear },
    ClosureBorrows { what: Name, how: How },
    /// `by`: on all rows. `more`: with the rows they hold on. `reads`: through
    /// a reference that only reads.
    Borrowed { what: Vec<Name>, how: How, sure: Sure, by: Names, more: Vec<Held>, reads: bool },
    /// A method call has reserved the borrow: it counts once its arguments are
    /// ready.
    Reserved { what: Name },
    Restricted { what: Name, during: While, limits: Limits, either: Either },
    NotUsedAnyMore { what: Name, anew: bool },
    IsReference { what: Name, noun: String, to: Names, into: bool },
    IsBorrowing { what: Name, noun: String, borrows: Borrows },
    /// A call's result: from one of these, and rustc keeps all of them.
    ComesFromOneOf { what: Name, noun: String, from: Vec<Name> },
    HoldsBorrowing { what: Name, owns: bool, noun: Option<String>, borrows: Borrows },
    Is { what: Name, noun: String },
    Holds { what: Name, owns: bool, noun: Option<String> },
    CanChange { through: Option<Name> },
    /// (`_: T`)
    NoName,
    OnlyReads { because: Name },
    NotMut { what: Name, cell: bool },
    // ---- a variable's name
    /// Assigning it to another variable, or passing it by value. (`short`: the
    /// names beside it are long.)
    Assigning { what: Name, noun: Option<String>, copies: bool, short: bool },
    /// The same for a mutable reference: passing one can reborrow, and so can
    /// a `let` with a type. (`told`: it was just called one.)
    LetMoves { what: Name, told: bool },
    StaysIn { what: Name, noun: Option<String>, because: Keeps },
    MustBeMut { what: Name, by: Needed, line: usize },
    IsntMut { what: Name },
    /// It isn't `mut` itself, but what it points to can be changed.
    OnlyHoldsMut { what: Name },
    // ---- a closure's body, told outside of it
    /// `sure`: on every run, or on every one with `when`. Else: on some.
    ClosureDoes { runs: Runs, does: Does, what: Name, when: Option<Case>, sure: bool },
    // ---- a mark of the page
    /// `lender` is used on this line (`None`: the mark's own), so what still borrows it is lost.
    Barred { what: Name, how: How, lender: Name, does: Next, line: Option<usize> },
    /// A pattern's variable that its guard reads before it has its value.
    GuardReads { what: Name },
    /// A `match`, `if let` or `let … else` looks at it.
    Tested { what: Name },
    CallerGetsThis { caller: Caller, noun: Option<String> },
    PathsMeet,
    PathsPart,
    PathEnds,
    /// One of the paths that part leaves out these rows.
    OneSkips { from: usize, to: usize },
    /// A part of a parameter, where the parameter arrives.
    CameWith { caller: Caller, what: Name, whole: Name },
    /// The next thing that happens to it on one of the paths, `sure` or not.
    /// (`line`: `None` if the condition has named it.)
    Next { what: Name, does: Next, line: Option<usize>, sure: bool },
    /// `tested`: a guard on these rows can have run on this way as well.
    Skips { from: usize, to: usize, tested: bool },
    FromLine { line: usize, claim: Box<Claim> },
    /// On these ways only.
    When { when: Case, claim: Box<Claim> },
    CallerGetsResult { caller: Caller, of: String },
    ResultGoesOn { caller: Caller, of: String },
    ResultIsTemporary { of: String },
    Static { name: String, outside: bool },
    NeverRuns,
    WayNeverRuns,
}

pub(super) fn list<T: std::fmt::Display>(items: &[T], word: &str) -> String {
    match items {
        [] => String::new(),
        [a] => a.to_string(),
        [a, b] => format!("{a} {word} {b}"),
        [rest @ .., last] => format!("{} {word} {last}", rest.iter().map(T::to_string).collect::<Vec<_>>().join(", ")),
    }
}
pub(super) fn article(noun: &str) -> String {
    let an = noun.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) || matches!(noun, "F" | "H" | "L" | "M" | "N" | "R" | "S" | "X") || noun.starts_with("Rc") || noun.starts_with("Rw") || noun.starts_with("Rng");
    format!("{} {noun}", if an { "an" } else { "a" })
}
/// "v is a Vec<i32>, which isn't Copy"
fn is_copy(what: &Name, noun: &Option<String>, copies: bool) -> String {
    match noun { Some(n) => format!("{what} is {}, which {} Copy", article(n), is_or_not(copies)), None => format!("{what}’s type {} Copy", is_or_not(copies)) }
}
fn is_or_not(is: bool) -> &'static str { if is { "is" } else { "isn’t" } }
pub(super) fn on(line: &Option<usize>) -> String { line.map_or(String::new(), |l| format!(" on L{l}")) }
/// "a String", "a value", "its value".
pub(super) fn some(noun: &Option<String>, without: &str) -> String { noun.as_deref().map_or(without.to_owned(), article) }
pub(super) fn new(noun: &Option<String>) -> String { noun.as_ref().map_or("a new value".to_owned(), |t| format!("a new {t}")) }
pub(super) fn verb(owns: bool) -> &'static str { if owns { "owns" } else { "holds" } }
/// Our own words start a sentence with a capital; code keeps its own.
pub(super) fn up(s: String) -> String {
    let ours = ["the value inside ", "the field ", "the last element of ", "an element of ", "a slice of ", "one of the values inside ", "what ", "the temporary ", "a temporary value", "the function’s ", "the ? ", "the for loop ", "the match ", "the if let ", "the while let ", "this line ", "indexing ", "the caller ", "the closure’s caller ", "the indexing ", "any element ", "a part ", "the first ", "the second ", "the third ", "the fourth ", "the last "];
    if ours.iter().any(|w| s.starts_with(w)) || s.starts_with("the ") && s.split(' ').nth(2) == Some("operator") { format!("{}{}", s[..1].to_uppercase(), &s[1..]) } else { s }
}
impl std::fmt::Display for Catches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { Catches::Owns(n) => write!(f, "owns {n}"), Catches::Borrows(n, how) => write!(f, "borrows {n} {}", how.adverb()) }
    }
}
pub(super) fn lacks(l: &Lacks, what: &Name, when: &Case) -> String {
    let c = when.clause();
    match l {
        Lacks::Value => format!("{what} has no value {c}"),
        // (Its line is the condition's: told once.)
        Lacks::MovedOut { line: Some(l) } if c.ends_with(&format!(" on L{l}")) || c.ends_with(&format!(" on L{l} ran")) => format!("{what}’s value moved out {c}"),
        Lacks::MovedOut { line } => format!("{what}’s value moved out{} {c}", on(line)),
        Lacks::Parts(p) => format!("{} moved out {c}", up(list(p, "and"))),
    }
}

impl Claim {
    /// The sentence as it explains, without its full stop.
    #[deny(unused_variables)]
    pub fn long(&self) -> String {
        let outer = WORDING.replace(true);
        let said = up(match self {
            Claim::Moves { what, to } => match to {
                To::Place(t) => format!("{what} moves to {t}"),
                To::Call(f) => format!("{what} moves into {f}"),
                To::ArgumentFor(f) => format!("{what} moves into the argument for {f}"),
                To::ThisCall => format!("{what} moves into this call"),
                To::Drop => format!("{what} moves into drop"),
                To::DropHere => format!("{what} moves into drop and is dropped here"),
                To::Closure(Some(f)) => format!("{what} moves into the closure {f}"),
                To::Closure(None) => format!("{what} moves into the closure"),
                To::ClosureFor(f) => format!("{what} moves into the closure, and {f} gets the closure"),
                To::Match => format!("The match takes the value of {what}"),
                To::Building => format!("{what} moves out here, into a value that is being built"),
                To::Caller(c) => format!("{what} moves to {c}"),
                To::ClosureForCaller(c) => format!("{what} moves into the closure that {c} gets"),
                To::ValueForCaller(c) => format!("{what} moves into the value that {c} gets"),
            },
            Claim::OnlyTheReference => "That ends only the reference, not the value it points to".into(),
            Claim::CantUseAfter { what, whole, until_new } => format!("You can’t use {what}{} after this{}", if *whole { " as a whole" } else { "" }, if *until_new { " until it gets a new value" } else { "" }),
            Claim::CopiedTo { what, to, into } => format!("{what} is copied {} {to}", if *into { "into" } else { "to" }),
            Claim::CopiedToCaller { caller, what } => format!("{what} is copied to {caller}"),
            Claim::CopiedToCallerBorrowed { caller, what } => format!("{what} is copied to {caller}, so what {what} points to stays borrowed while the result is used"),
            Claim::Indexes { what } => format!("{what} is copied for the indexing"),
            Claim::CopiedIntoClosure { what, to } => match to {
                To::Closure(Some(f)) => format!("{what} is copied into the closure {f}"),
                To::ClosureFor(f) => format!("{what} is copied into the closure that {f} gets"),
                To::ClosureForCaller(c) => format!("{what} is copied into the closure that {c} gets"),
                _ => format!("{what} is copied into the closure"),
            },
            Claim::CopiedIntoNew { what, noun } => format!("{what} is copied into {}", new(noun)),
            Claim::Reads { what, only, also } => format!("This {}{}reads {what}", if *only { "only " } else { "line " }, if *also { "also " } else { "" }),
            Claim::NotUsedAfter { what } => format!("{what} isn’t used after this"),
            Claim::GoesAlong { whole, from, copied, what } => format!("{from} {} to {whole}, and {what} with it", if *copied { "is copied" } else { "moves" }),
            Claim::GoesWithIt { what } => format!("{what} goes with it"),

            Claim::Arrives { noun, inside, copied, to } => format!("The {} inside {inside} {} to {to}", noun.as_deref().unwrap_or("value"), if *copied { "is copied" } else { "moves" }),
            Claim::Gets { what, from } => format!("{what} gets {from}"),
            Claim::NextElement { what, of } => format!("{what} points to the next element of {of}"),
            Claim::NextMoves { noun, to } => format!("The next {noun} moves to {to}"),
            Claim::GetsNext { what, noun } => format!("{what} gets the next {}", noun.as_deref().unwrap_or("value")),
            Claim::CopiedFromInside { of, to } => format!("A value inside {of} is copied to {to}"),
            Claim::Goes { what, to, copied } => format!("{what} {} to {to}", if *copied { "is copied" } else { "moves" }),
            Claim::OwnsNow { who, noun } => format!("{who} owns {} now", noun.as_ref().map_or("it".to_owned(), |t| format!("the {t}"))),
            Claim::WaitsForLet { arm, to, line } => format!("This {} goes into {to} when the let ends on L{line}", if *arm { "arm’s value" } else { "value" }),
            Claim::GetsAsPart { what, new, whole } => format!("{what} gets {} value as part of {whole}", if *new { "a new" } else { "its" }),
            Claim::ChangesBehind { through } => format!("This line changes the value that {through} points to"),
            Claim::HolderBorrows { who, borrows } => format!("{who} {borrows}"),
            Claim::Changes { what, needs_mut } => format!("This line changes {what}{}", needs_mut.as_ref().map_or(String::new(), |r| format!(", so {r} must be mut"))),
            Claim::ChangesThrough { what, inside, through } => format!("This line changes {}{what} through {through}", if *inside { "a value inside " } else { "" }),
            Claim::ChangesInside { what } => format!("This line changes the value inside {what}"),
            Claim::PointsTo { what, to, into } => format!("{what} now points {} {to}", if *into { "into" } else { "to" }),
            Claim::NewReference { what } => format!("{what} gets a new reference"),
            Claim::KeepsBorrowed { what } => format!("It keeps {} borrowed", list(what, "and")),
            Claim::GetsNew { what, noun } => format!("{what} gets {}", new(noun)),
            Claim::Old(o) => match o {
                OldOne::Dropped => "The old one is dropped".into(),
                OldOne::Value => "The old value is dropped".into(),
                OldOne::ValueOf { what } => format!("The old value of {what} is dropped"),
                OldOne::WasEmpty => "The old one was empty".into(),
                OldOne::IfAny => "If it still had its old one, that is dropped".into(),
                OldOne::Rest => "What was left of the old one is dropped".into(),
                OldOne::MovedOut { line } => format!("The old one moved out{}, so there is nothing to drop", on(line)),
                OldOne::HadNone => "It had no value left, so nothing is dropped".into(),
                OldOne::PartsMoved { parts } => format!("{} moved out before, and what was left needs no drop", list(parts, "and")),
                OldOne::NoNeed => "There is nothing to drop".into(),
            },
            Claim::ItBorrows { borrows, sure, many, who } => format!("It {borrows}, so {} borrowed while {who} is used", match (sure, many) {
                (true, false) => "that stays", (true, true) => "they stay", (false, false) => "that counts as", (false, true) => "all of them count as" }),
            Claim::HoldsNow { what, owns, noun } => format!("{what} now {} {}", verb(*owns), some(noun, "a value")),
            Claim::OneMore { what, noun } => format!("{what} is one more {noun} for the same value"),
            Claim::NotCloned => "The value itself isn’t cloned".into(),
            Claim::GetsResult { what, noun, of } => format!("{what} gets the {noun} that {of} returns"),
            Claim::ResultMovesInto { noun, of, to } => format!("The {noun} that {of} returns moves into {to}"),
            Claim::GetsFromResult { what, of } => format!("{what} gets its value from what {of} returns"),
            Claim::GetsValueOf { what, of } => format!("{what} gets the value of the {of}"),
            Claim::ClosureAt { what, line } => format!("{what} gets this closure when the let ends on L{line}"),
            Claim::ItCatches { what } => format!("It {}", list(what, "and")),
            Claim::HoldsClosure { what, catches } => format!("{what} now holds a closure{}", if catches.is_empty() { String::new() } else { format!(" that {}", list(catches, "and")) }),
            Claim::RunsWhenCalled { what } => format!("Its body runs only when {what} is called"),
            Claim::Completed { what, whole, line } => format!("{what} gets its value when {whole} is complete, on L{line}"),
            Claim::Passed { caller, moves, noun, to } => format!("{caller} {} {} {} {to}",
                if *moves { "moves" } else { "passes" }, article(noun), if *moves { "into" } else { "as" }),

            Claim::BorrowMade { by, what, how, then } => {
                let how = how.adverb();
                let by = match by {
                    By::Call(f) => f.clone(), By::ThisCall => "This call".into(), By::ThisLine => "This line".into(), By::ForLoop => "The for loop".into(),
                    By::Holder(h) => h.to_string(), By::Closure(h) => format!("The closure {h}"), By::Nobody => String::new(),
                };
                match then {
                    Then::FromHere => format!("{what} is borrowed {how} from here on"),
                    Then::Made => format!("{by} borrows {what} {how}"),
                    Then::OnlyHere => format!("{by} borrows {what} {how}, only on this line"),
                    Then::WhenReady => format!("{by} borrows {what} {how} once its arguments are ready"),
                    Then::ForLoop => format!("{by} borrows {what} {how} until it ends"),
                    Then::For(who) => format!("{by} borrows {what} {how} for {who}"),
                    Then::Keeps { who, until } => format!("{by} borrows {what} {how}, and {who} {} this borrow{until}", if who.of().len() > 1 { "keep" } else { "keeps" }),
                    Then::Lasts(until) => format!("{by} borrows {what} {how}{until}"),
                    Then::Into(h) => format!("{by} borrows {what} {how} for the value that goes into {h}"),
                }
            }
            Claim::CanKeep { who } => format!("{who} can keep it longer"),
            Claim::LoopKeeps { by, what, how } => format!("{by} borrows {what} {}, and the for loop keeps this borrow until it ends", how.adverb()),
            Claim::MayComeFrom { who, what, until } => format!("{who} may come from {what}{}", until.as_ref().map_or(String::new(), |u| format!(", so this borrow goes on{u}"))),
            Claim::ArmGets { who, what, by, line } => format!("{who} gets the reference into {what} that {by} on L{line} made, so {what} stays borrowed"),
            Claim::IfMatches { who } => format!("If its pattern matches, {who} {} this borrow", if who.of().len() > 1 { "keep" } else { "keeps" }),
            Claim::BorrowLasts(until) => format!("The borrow lasts{until}"),
            Claim::GoesOnInCaller { caller } => format!("The borrow goes on in {caller}"),
            Claim::ForResult { what, how } => format!("This line borrows {what} {} for the result", how.adverb()),
            Claim::IfReturned { caller, what } => format!("If {caller} gets it, {what} stays borrowed while the result is used"),
            Claim::CallerGetsFrom { caller, held, from, root } => format!("{} a reference that comes from {from}, so {root} stays borrowed while the result is used", if *held { format!("What {caller} gets back holds") } else { format!("{caller} gets back") }),
            Claim::CallerGetsRef { caller, to } => format!("{caller} gets back an immutable reference to {to}"),
            Claim::ResultBorrows { caller, what, how, root } => format!("What {caller} gets back borrows {what} {}, so {root} stays borrowed while the result is used", how.adverb()),
            Claim::ResultInto { caller, how, what, root } => format!("{caller} gets back {} reference into {what}, so {root} stays borrowed while the result is used", article(how.adjective())),

            Claim::BorrowEnds { why, how, of, line: Some(l) } => {
                let what = format!("he {} borrow{} of {} ended on L{l}", how.adjective(), if of.len() == 1 { "" } else { "s" }, list(of, "and"));
                match why { Some(Why::NoneUsed { of }) => format!("{} aren’t used after L{l}, so t{what}", list(of, "and")), Some(Why::LastUse { of, anew }) => format!("{of} isn’t used {}after L{l}, so t{what}", if *anew { "with this value " } else { "" }), Some(w) => format!("{w}, so t{what}"), None => format!("T{what}") }
            }
            Claim::BorrowEnds { why, how, of, line: None } => {
                let (s, v) = if of.len() == 1 { ("", "ends") } else { ("s", "end") };
                let what = format!("he {} borrow{s} of {} {v} here", how.adjective(), list(of, "and"));
                match why { Some(w) => format!("{w}, so t{what}"), None => format!("T{what}") }
            }
            Claim::NotBorrowedAfter { of } => format!("{} {} borrowed any more after this", list(of, "and"), if of.len() == 1 { "isn’t" } else { "aren’t" }),
            Claim::StaysBorrowed { what, through, sure } => format!("{what} {} borrowed through {}", if *sure { "stays" } else { "may stay" }, list(through, if *sure { "and" } else { "or" })),
            Claim::Happens(why) => why.to_string(),

            Claim::OutOfScope { what, drops } => match drops {
                Drops::Nothing => format!("{what} goes out of scope"),
                Drops::Value => format!("{what} goes out of scope and is dropped"),
                Drops::Noun(t) => format!("{what} goes out of scope and its {t} is dropped"),
                Drops::With(part) => format!("{what} goes out of scope and {part} is dropped with it"),
            },
            Claim::DroppedIfNeeded => "If its value needs a drop, it is dropped here".into(),
            Claim::DroppedIfThere => "If it still has its value, that is dropped here".into(),
            Claim::DroppedWhen { noun, when } => format!("{} is dropped here{}", noun.as_ref().map_or("It".to_owned(), |n| format!("Its {n}")), when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()))),
            Claim::OnlyBoxes { moved, many } => format!("{} moved out before, so only the empty {} dropped", list(moved, "and"), if *many { "Boxes are" } else { "Box is" }),
            Claim::MovedBefore { moved } => format!("{} moved out before", list(moved, "and")),
            Claim::RestDropped { of } => format!("The rest of {of} is dropped"),
            Claim::LeftDropped => "What is left of it is dropped".into(),
            Claim::LeftDroppedWhen { when } => format!("What is left of it is dropped here {}", when.clause()),
            Claim::OnlyRestWhen { noun, when } => format!("{} is dropped here, but {} only what was left of it", noun.as_ref().map_or("It".to_owned(), |n| format!("Its {n}")), when.clause()),
            Claim::LeftDroppedIfAny => "If anything is left of it, that is dropped here".into(),
            Claim::NothingLeft => "Nothing is left to drop".into(),
            Claim::ItMovedOut { line, nothing_dropped } => format!("Its value moved out{}{}", on(line), if *nothing_dropped { ", so nothing is dropped here" } else { "" }),
            Claim::NeverGetsValue { what } => format!("{what} never gets a value"),
            Claim::TemporaryEmpty { noun } => format!("Everything in the temporary {noun} has moved out, so nothing is dropped"),
            Claim::TemporaryLeft { noun } => format!("If anything is left of the temporary {noun}, that is dropped here"),
            Claim::TemporaryPart { noun } => format!("A part of this temporary {noun} has moved out"),
            Claim::TemporaryOnly { noun, when } => format!("This temporary {noun} exists only {}", when.clause()),
            Claim::ThisIs { noun } => format!("This is a temporary {noun}"),
            Claim::TemporaryDropped { noun, rest, when } => format!("{} temporary {noun} is dropped here{}", if *rest { "What is left of the" } else { "The" }, when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()))),
            Claim::TemporaryMaybe { noun } => format!("If this line has a temporary {noun}, that is dropped here"),
            Claim::PartMovedBefore { what, line } => format!("{what} moved out{} before, so it isn’t dropped here", on(line)),
            Claim::PartOutOfScope { what, whole } => format!("{what} goes out of scope with {whole}"),
            Claim::OnlyThisEnds { what } => format!("Only {what} goes out of scope"),
            Claim::BelongsTo { what, whole: Some(w) } => format!("{what} belongs to the value that {w} points to now"),
            Claim::BelongsTo { what, whole: None } => format!("{what} belongs to the value it points to"),

            Claim::NotInScope { what, line } => format!("{what} isn’t in scope until its let ends on L{line}"),
            Claim::LoopItems => "The loop takes its items from this iterator".into(),
            Claim::MovedOut { what, line } => format!("{what}’s value moved out{}", on(line)),
            Claim::CantUse { what, until_new } => format!("You can’t use {what}{}", if *until_new { " until it gets a new value" } else { "" }),
            Claim::DeadCodeCounts { what } => format!("You can’t use {what} here, because Rust also counts code that never runs"),
            Claim::NoValue { what, yet: true } => format!("{what} has no value yet"),
            Claim::NoValue { what, yet: false } => format!("{what} has no value here, so you can’t use it"),
            Claim::PartsMovedOut { parts, whole } => format!("{} moved out, so you can’t use {whole} as a whole", list(parts, "and")),
            Claim::StillUsable { what } => format!("You can still use {}", list(what, "and")),
            Claim::LacksWhen { what, ways, whole } => format!("{}, so you can’t use {what}{} here", list(&ways.iter().map(|(l, c)| lacks(l, what, c)).collect::<Vec<_>>(), "and"), if *whole { " as a whole" } else { "" }),
            Claim::WholeOnly { what, when } => format!("{what} is whole only {}, so you can’t use {what} as a whole here", when.clause()),
            Claim::GivenBack { what, gone, when } => match gone {
                Lacks::Value => format!("{what} has a value only {}, so you can’t use {what} here", when.clause()),
                Lacks::MovedOut { line } => format!("{what}’s value moved out{}, and {what} has a value again only {}, so you can’t use {what} here", on(line), when.clause()),
                Lacks::Parts(p) => format!("{} moved out, and {what} is whole again only {}, so you can’t use {what} as a whole here", up(list(p, "and")), when.clause()),
            },
            Claim::Unclear { what, why } => match why {
                Unclear::PartMoved => format!("A part of {what} moved out on some of the ways here, so you can’t use {what} as a whole"),
                Unclear::PartGone => format!("A part of {what} has moved out on every way here, so you can’t use {what} as a whole"),
                Unclear::AllOrPart => format!("{what}’s value moved out, all of it or a part, so you can’t use {what} as a whole"),
                Unclear::Nothing => format!("{what} has no value here, so you can’t use it"),
                Unclear::MayHaveMoved => format!("{what}’s value may have moved out, so you can’t use {what}"),
                Unclear::OnSomeWays => format!("{what} has a value on only some of the ways here, so you can’t use it"),
            },
            Claim::ClosureBorrows { what, how } => format!("The closure borrows {what} {}", how.adverb()),
            Claim::Borrowed { what, how, sure, by, more, reads } => {
                let is = match sure { Sure::Is | Sure::InTurn => if what.len() == 1 && !what[0].text.starts_with(|c: char| c.is_ascii_digit()) { "is" } else { "are" }, Sure::MayStill => "may still be" };
                let who = if by.is_empty() { String::new() } else if *reads { format!(", and {by} {} this borrow", if by.of().len() == 1 { "keeps" } else { "keep" }) } else { format!(" {}by {by}", if *sure == Sure::InTurn { "in turn " } else { "" }) };
                let also = if by.is_empty() { "" } else { "also " };
                let say = |h: &Held| { let by = list(&h.by, "and"); match h.on {
                    Rows::All => format!("{also}by {by}"),
                    Rows::Until(b) => format!("until L{b} {also}by {by}"),
                    Rows::From(a) => format!("from L{a} on {also}by {by}"),
                    Rows::Between(a, b) => format!("from L{a} to L{b} {also}by {by}"),
                    Rows::Perhaps => format!("perhaps {also}by {by}"),
                } };
                // ("Until L6" isn't about who perhaps has it: a part of its own.)
                let (open, sure): (Vec<&Held>, Vec<&Held>) = more.iter().partition(|h| h.on == Rows::Perhaps);
                let mut parts: Vec<String> = Some(list(&sure.into_iter().map(say).collect::<Vec<_>>(), "and")).filter(|t| !t.is_empty()).into_iter().collect();
                let and = if parts.is_empty() { "" } else { "and " };
                parts.extend(open.into_iter().map(|h| format!("{and}{}", say(h))));
                let more = if parts.is_empty() { String::new() } else { format!("{}{}", if by.is_empty() { " " } else { ", " }, parts.join(", ")) };
                format!("{} {is} borrowed {}{who}{more}", list(what, "and"), how.adverb())
            }
            Claim::Reserved { what } => format!("Until the call starts, you can still read {what}"),
            Claim::Restricted { what, during, limits, either } => {
                let limits = match limits {
                    Limits::NoUse { what: None } => format!("you can’t use {what}"),
                    Limits::NoUse { what: Some(w) } => format!("you can’t use {w} or {what} as a whole"),
                    Limits::NoMove => format!("you can’t move {what} or assign to it"),
                    Limits::Read { what: Some(w), copy: true } => format!("you can read {what} but not change {w}"),
                    Limits::Read { what: None, copy: true } => format!("you can read {what} but not change it"),
                    Limits::Read { what: Some(w), copy: false } => format!("you can read {what} but not move it or change {w}"),
                    Limits::Read { what: None, copy: false } => format!("you can read {what} but not change or move it"),
                };
                let either = match either { Either::No => "", Either::Way => ", either way", Either::Pass => ", on every pass" };
                match during {
                    While::Open => format!("Y{} here{either}", &limits[1..]),
                    While::Line(n) => format!("Until L{n}, {limits}{either}"),
                    While::LoopOn(n) => format!("Until the loop on L{n} is over, {limits}{either}"),
                    While::Loop => format!("Until the loop ends, {limits}{either}"),
                    While::Dropped(v) => format!("Until {v} is dropped, {limits}{either}"),
                    While::Used(v) => format!("While {v} is used, {limits}{either}"),
                }
            }
            Claim::NotUsedAnyMore { what, anew: true } => format!("{what} isn’t used again with this value"),
            Claim::NotUsedAnyMore { what, anew: false } => format!("{what} isn’t used any more"),
            Claim::IsReference { what, noun, to, into } => format!("{what} is {} {} {to}", article(noun), if *into { "into" } else { "to" }),
            Claim::IsBorrowing { what, noun, borrows } => format!("{what} is {} that {borrows}", article(noun)),
            Claim::ComesFromOneOf { what, noun, from } => format!("{what} is {} from {}, so {} borrowed", article(noun), list(from, "or"), if from.len() == 2 { "both stay" } else { "all of them stay" }),
            Claim::HoldsBorrowing { what, owns, noun, borrows } => format!("{what} {} {} that {borrows}", verb(*owns), some(noun, "a value")),
            Claim::Is { what, noun } => format!("{what} is {}", article(noun)),
            Claim::Holds { what, owns, noun } => format!("{what} {} {}", verb(*owns), some(noun, if *owns { "its value" } else { "a value" })),
            Claim::NoName => "This parameter has no name, so the function can’t use it".into(),
            Claim::CanChange { through } => format!("You can read and change it{}", through.as_ref().map_or(String::new(), |r| format!(" through {r}"))),
            Claim::OnlyReads { because } => format!("You can only read it, because {because} is an immutable reference"),
            Claim::Assigning { what, noun, copies, short } => format!("{}: assigning it{} or passing it by value {} it", is_copy(what, noun, *copies), if *short { "" } else { " to another variable" }, if *copies { "copies" } else { "moves" }),
            Claim::LetMoves { what, told } => format!("{} Copy: let {} = {} moves it", if *told { "That isn’t".to_owned() } else { format!("{what} is a mutable reference, which isn’t") }, what.another(), what.bare()),
            Claim::StaysIn { what, noun, because } => format!("{}: it can’t move out of {}", is_copy(what, noun, false), match because {
                Keeps::Reference(r) => format!("{r}, which is a reference"),
                Keeps::Drop { noun } => format!("{}, which implements Drop", article(noun)),
            }),
            Claim::MustBeMut { what, by, line } => format!("{what} must be mut: {}", by.why(*line)),
            Claim::IsntMut { what } => format!("{what} isn’t mut"),
            Claim::OnlyHoldsMut { what } => format!("{what} isn’t mut; it holds a mutable reference"),
            Claim::NotMut { what, cell } => format!("{what} isn’t mut, so you can’t {}", if *cell { "assign to it" } else { "change it" }),

            Claim::ClosureDoes { runs, does, what, when, sure } => {
                let who = match runs { Runs::Each(f) => format!("Each call of {f}"), Runs::Once(f) => format!("The call of {f}"), Runs::Closure => "When the closure runs, it".into(), Runs::ThisCall => "This call".into() };
                let (verb, end) = match does {
                    Does::Changes => ("change", ""), Does::CanChange => ("change", ""), Does::OnlyReads => ("only read", ""), Does::Borrows => ("borrow", " immutably"),
                    Does::Returns => ("return", ""), Does::Moves => ("move", " out of the closure"), Does::Drops => ("drop", " at its end"),
                };
                let when = when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()));
                if *does == Does::CanChange { format!("{who} can {verb} {what}{end}{when}") }
                else if *sure { format!("{who} {verb}s {what}{end}{when}") } else { format!("{who} may {verb} {what}{end}{when}") }
            }
            Claim::CameWith { caller, what, whole } => format!("{what} is a part of {whole}, which {caller} passes"),
            Claim::Barred { what, how, lender, does, line } => {
                let how = how.adjective();
                let act = match does {
                    Next::Moves => format!("moves {lender}"), Next::Gets => format!("changes {lender}"), Next::Dropped => format!("drops {lender}"), Next::Read => format!("reads {lender}"),
                    Next::Borrowed { mutably } => format!("borrows {lender} {}", if *mutably { "mutably" } else { "immutably" }),
                };
                match line {
                    Some(l) => format!("{what} needs the {how} borrow of {lender}, and L{l} {act}, so you can’t use {what} any more"),
                    None => format!("{what} needs the {how} borrow of {lender}, and this line {act}, so you can’t use {what} after this"),
                }
            }
            Claim::GuardReads { what } => format!("The guard can already read {what}, but {what} gets its value only if the guard is true"),
            Claim::Tested { what } => format!("This line checks which pattern {what} matches"),
            Claim::CallerGetsThis { caller, noun } => format!("{caller} gets {} from this line", some(noun, "the value")),
            Claim::PathsMeet => "The paths meet here".into(),
            Claim::OneSkips { from, to } => if from == to { format!("One of them skips L{from}") } else { format!("One of them skips L{from} to L{to}") },
            Claim::PathEnds => "The program never gets past this line, so this path ends here".into(),
            Claim::PathsPart => "The paths part here".into(),
            Claim::Next { what, does, line, sure } => {
                let (it, can) = match does {
                    Next::Moves => ("moves out", "move out"), Next::Gets => ("gets a new value", "get a new value"),
                    Next::Borrowed { mutably: true } => ("is borrowed mutably", "be borrowed mutably"), Next::Borrowed { mutably: false } => ("is borrowed", "be borrowed"),
                    Next::Read => ("is read", "be read"), Next::Dropped => ("is dropped", "be dropped"),
                };
                if *sure { format!("{what} {it}{}", on(line)) } else { format!("{what} may {can}{}", on(line)) }
            }
            Claim::Skips { from, to, tested } => match (from == to, tested) {
                (true, false) => format!("This path skips L{from}"),
                (false, false) => format!("This path skips L{from} to L{to}"),
                (true, true) => format!("This path doesn’t take the arm on L{from}"),
                (false, true) => format!("This path doesn’t take an arm on L{from} to L{to}"),
            },
            Claim::FromLine { line, claim } => format!("From L{line} on: {}", claim.long()),
            Claim::When { when, claim } => format!("{}{}", when.0, low(&claim.long())),
            Claim::CallerGetsResult { caller, of } => format!("{caller} gets what {of} returns"),
            Claim::ResultGoesOn { caller, of } => format!("What {of} returns goes into the value that {caller} gets"),
            Claim::ResultIsTemporary { of } => format!("What {of} returns is a temporary value"),
            Claim::Static { name, outside: true } => format!("{name} is a static from outside this program, so reading it needs unsafe"),
            Claim::Static { name, outside: false } => format!("{name} is a static. It lives as long as the program"),
            Claim::WayNeverRuns => "This way never runs".into(),
            Claim::NeverRuns => "This line never runs".into(),
        });
        WORDING.set(outer);
        said
    }
}

/// A claim with the ways it holds on. (`None`: on every way to its mark.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Sentence {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Case>,
    pub claim: Claim,
}
impl Serialize for Case { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.0.trim_end_matches(", ")) } }
impl From<Claim> for Sentence { fn from(claim: Claim) -> Self { Sentence { when: None, claim } } }

/// What a mark says, in the order it is told.
pub(crate) type Text = Vec<Sentence>;

/// A mark's text: what holds on the same ways is one sentence with them.
pub(crate) fn print(text: &Text) -> String { join(text, Claim::long) }
/// The same in fewer words: every claim, with its ways.
pub(crate) fn print_brief(text: &Text) -> String { join(text, Claim::brief) }
fn join(text: &Text, say: impl Fn(&Claim) -> String) -> String {
    let mut out = String::new();
    let mut now: Option<&Case> = None;
    let mut first = true;
    for Sentence { when, claim } in text {
        let s = say(claim);
        let same = !first && when.as_ref() == now;
        match when {
            Some(c) if same => { out.pop(); out.push_str("; "); out.push_str(&low(&s)); let _ = c; }
            Some(c) => { if !out.is_empty() { out.push(' '); } out.push_str(&c.0); out.push_str(&low(&s)); }
            None => {
                if !out.is_empty() { out.push(' '); }
                if now.is_some() { out.push_str("Either way, "); out.push_str(&low(&s)); } else { out.push_str(&s); }
            }
        }
        out.push('.');
        now = when.as_ref();
        first = false;
    }
    out
}

/// Our own words lose their capital inside a sentence; code keeps its own.
pub(super) fn low(s: &str) -> String {
    let ours = ["The ", "This ", "It ", "Nothing ", "If ", "What ", "You ", "Rust ", "Its ", "On ", "An element ", "A slice ", "A temporary ", "One of ", "Indexing ", "Only ", "A value ", "A part ", "Until ", "While ", "One ", "Each call ", "When the closure ",
        // (The short form's.)
        "Copy of ", "Copy from ", "Next ", "Immutable borrow", "Mutable borrow", "Borrows ", "Borrowed ", "Changes ", "Reads ", "Also reads ", "Last use of ", "Old one ", "Rest of ", "Temporary ", "No ", "Runs only ", "When run, ", "Dropped if ", "Can be ", "Read-only"];
    if ours.iter().any(|w| s.starts_with(w)) { format!("{}{}", s[..1].to_lowercase(), &s[1..]) } else { s.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name { s.into() }

    #[test]
    fn what_holds_on_the_same_ways_is_one_sentence() {
        let when = Some(Case("When c is true, ".into()));
        let out = |when: &Option<Case>, claim| Sentence { when: when.clone(), claim };
        let text = vec![
            out(&when, Claim::Moves { what: n("s"), to: To::Place(n("t")) }),
            out(&when, Claim::CantUseAfter { what: n("s"), whole: false, until_new: true }),
            out(&None, Claim::NothingLeft),
        ];
        assert_eq!(print(&text), "When c is true, s moves to t; you can’t use s after this until it gets a new value. Either way, nothing is left to drop.");
        assert_eq!(print(&text[..1].to_vec()), "When c is true, s moves to t.");
        assert_eq!(print(&vec![]), "");
    }

    #[test]
    fn one_of_them_is_not_all_of_them() {
        let is = |sure, by| Claim::Borrowed { what: vec![n("v")], how: How::Shared, sure, by, more: vec![], reads: false }.long();
        assert_eq!(is(Sure::Is, Names::All(vec![n("a"), n("b")])), "v is borrowed immutably by a and b");
        assert_eq!(is(Sure::MayStill, Names::One(vec![n("a"), n("b")])), "v may still be borrowed immutably by a or b");
        assert_eq!(Claim::Borrowed { what: vec![n("v")], how: How::Mutable, sure: Sure::Is, by: Names::All(vec![n("a")]), more: vec![Held { by: vec![n("c")], on: Rows::Until(4) }], reads: false }.long(),
            "v is borrowed mutably by a, until L4 also by c");
    }

    #[test]
    fn a_claim_goes_out_as_data() {
        let s = Sentence { when: Some(Case("On each pass, ".into())), claim: Claim::BorrowMade { by: By::Call("f".into()), what: n("v"), how: How::Shared, then: Then::Keeps { who: Names::All(vec![n("r")]), until: Until::Line(7) } } };
        assert_eq!(serde_json::to_string(&s).unwrap(),
            r#"{"when":"On each pass","claim":{"BorrowMade":{"by":{"Call":"f"},"what":{"text":"v"},"how":"Shared","then":{"Keeps":{"who":{"All":[{"text":"r"}]},"until":{"Line":7}}}}}}"#);
    }
}
