//! What the account says, as values. A `Claim` is one sentence with its
//! parts as fields: which place, which line, who keeps a borrow, until when.
//! `say` finds the parts out, and nothing there is text yet; every word of
//! English is in `long`. A form of a claim has to name each of its fields,
//! else it doesn't compile: so none can lose a holder or a line unnoticed.
//!
//! The same values go as data to whoever checks the texts (`Serialize`).
use super::lent::{as_borrows, as_lender, as_what, GivenBack, Keeper, Loan, Loans};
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
    pub fn bare(&self) -> &str { self.text.split(" from L").next().unwrap_or(&self.text).trim_start_matches("the first ").trim_start_matches("the second ").trim_start_matches("the third ").trim_start_matches("the fourth ").trim_start_matches("the last ") }
    /// A name for a second variable.
    pub fn another(&self) -> &'static str { if self.bare() == "other" { "another" } else { "other" } }
    /// `*r`: what is borrowed through `r`, told by the name of `r`.
    pub fn front(&self) -> Self { Name { text: self.text.trim_start_matches('*').to_owned(), place: self.place.clone() } }
}
impl From<String> for Name { fn from(text: String) -> Self { Name { text, place: None } } }
impl From<&str> for Name { fn from(text: &str) -> Self { Name { text: text.to_owned(), place: None } } }
thread_local! {
    /// Variables no other one of their name can be taken for where the text stands: told without their line.
    pub(super) static PLAIN: std::cell::RefCell<std::collections::BTreeSet<rustc_middle::mir::Local>> = const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}
thread_local! { static WORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// (While a sentence is put into words, a name from the code carries a mark that `display_text` takes away: so a
/// variable called `what` isn't taken for a word of ours, see `up`.)
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = self.place.is_some() && self.text.split_once(' ').is_none_or(|(_, rest)| rest.starts_with("from L"));
        if code && WORDING.get() { write!(f, "{}", crate::expr_visitor_utils::SCOPE_MARK)?; }
        let plain = self.place.as_ref().is_some_and(|p| PLAIN.with_borrow(|v| v.contains(&p.local)));
        // (Also inside our own words: "what shape from L19 points to".)
        let line = self.text.find(" from L").filter(|_| plain).map(|i| (i, self.text[i + 7..].bytes().take_while(u8::is_ascii_digit).count())).filter(|(i, n)| *n > 0 && !self.text[i + 7 + n..].contains(" from L"));
        match line.map(|(i, n)| (&self.text[..i], &self.text[i + 7 + n..])) {
            Some((name, "")) => f.write_str(["the first ", "the second ", "the third ", "the fourth ", "the last "].iter().find_map(|w| name.strip_prefix(w)).filter(|_| code).unwrap_or(name)),
            Some((name, rest)) => write!(f, "{name}{rest}"),
            None => f.write_str(&self.text),
        }
    }
}
impl std::ops::Deref for Name { type Target = str; fn deref(&self) -> &str { &self.text } }
// (Two names are the same if a reader can't tell them apart.)
impl PartialEq for Name { fn eq(&self, other: &Self) -> bool { self.text == other.text } }
impl Eq for Name {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum How { Shared, Mutable }
impl How {
    pub fn adverb(self) -> &'static str { if self == How::Shared { "immutably" } else { "mutably" } }
    pub fn adjective(self) -> &'static str { if self == How::Shared { "immutable" } else { "mutable" } }
}

/// Who gets what this body returns: a closure is called by whoever has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Caller { OfFunction, OfClosure }
impl std::fmt::Display for Caller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(match self { Caller::OfFunction => "the caller", Caller::OfClosure => "the closure’s caller" }) }
}

/// Where a value goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum To {
    /// A variable, or the caller.
    Place(Name),
    /// A call, a closure, a `match`: in the words of the page.
    Into(String),
    /// Into a struct, tuple or variant that is made here, by its name in the source.
    New { noun: Option<String> },
}

/// Who makes a borrow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum By { Call(String), ThisLine, ForLoop, Holder(Keeper) }
/// What becomes of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Then {
    /// Nothing more is told than that it is made.
    Made,
    /// The call's own: over when it returns.
    OnlyHere,
    /// What the call gives back keeps it, until this other call returns.
    ResultKeeps(String),
    /// Nothing uses what the call gives back after this line.
    ResultOver,
    /// These have it from now on.
    For(Vec<Keeper>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Limits { NoUse, Read }

/// What happens to a variable next, on one of several paths. (In the order of
/// how much it matters to the value.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Next { Moves, Dropped, Gets, Borrowed { mutably: bool }, Read }

/// What needs a variable's `mut`, on the line the claim names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Needed {
    Changes,
    /// A reference gets a new value: "changes" could mean what it points to.
    Assigns,
    Borrows,
    Method(String),
}
impl Needed {
    pub fn why(&self, line: usize) -> String {
        match self {
            Needed::Changes => format!("L{line} changes it"),
            Needed::Assigns => format!("L{line} assigns to it"),
            Needed::Borrows => format!("L{line} borrows it mutably"),
            Needed::Method(m) => format!("{m} on L{line} borrows it mutably"),
        }
    }
}

/// One sentence. (`noun`: a type in the words of the source, `None` if it has
/// no name a reader would know.) Each option here is a sentence of its own to
/// whoever reads the page: one that hardly ever occurs is not told, and the
/// maker says the plainer one (or nothing).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Claim {
    // ---- a value goes somewhere
    Moves { what: Name, to: To },
    CantUseAfter { what: Name, whole: bool },
    CopiedTo { what: Name, to: Name, into: bool },
    CopiedIntoNew { what: Name, noun: Option<String> },
    Reads { what: Name },
    // ---- a value arrives
    Gets { what: Name, noun: Option<String>, from: Name },
    GetsAsPart { what: Name, whole: Name },
    GetsNew { what: Name, noun: Option<String> },
    GetsResult { what: Name, noun: String, of: String },
    Changes { what: Name },
    ChangesThrough { what: Name, through: Name },
    OldDropped,
    ItBorrows { #[serde(flatten, serialize_with = "as_what")] what: Vec<Loan>, who: Keeper },
    ResultMovesInto { noun: String, of: String, to: Name },
    Passed { caller: Caller, moves: bool, noun: String, to: Name },
    // ---- a borrow: what, and how, only a loan of rustc's says (`lent`)
    BorrowMade { by: By, #[serde(flatten)] loan: Loan, then: Then },
    /// The same reference once more: `like` points there too.
    SameReference { who: Name, noun: String, like: Name },
    ArmGets { who: Keeper, #[serde(flatten)] loan: Loan, line: usize },
    ResultBorrows { #[serde(flatten)] back: GivenBack },
    // ---- a borrow ends
    /// `last`: who had it, and isn't used after this.
    BorrowEnds { last: Option<Keeper>, #[serde(flatten)] loans: Loans },
    NotBorrowedAfter { #[serde(flatten)] loans: Loans },
    /// Only some of the ways here end it.
    MayEnd { #[serde(flatten)] loans: Loans },
    // ---- a scope ends
    OutOfScope { what: Name },
    ItsDropped { noun: Option<String> },
    /// On some of the ways that end here: the hollow triangle.
    DroppedIfThere,
    ItMovedOut { lines: Vec<usize> },
    /// With the value it is a part of.
    PartDropped { what: Name, whole: Name },
    PartMoves { what: Name, whole: Name },
    TemporaryDropped { noun: String },
    // ---- a state
    NotInScope { what: Name, line: usize },
    LoopItems,
    /// `lines`: where. `may`: on some of the ways here. `whole`: what these are parts of.
    /// `each`: the lines of each part, where they aren't the same for all.
    MovedOut { what: Vec<Name>, lines: Vec<usize>, #[serde(skip_serializing_if = "Vec::is_empty")] each: Vec<Vec<usize>>, may: bool, whole: Option<Name> },
    Borrowed { #[serde(flatten)] loan: Loan, by: Vec<Keeper> },
    /// `line`: until there; else only "here".
    Restricted { what: Name, line: Option<usize>, limits: Limits },
    IsReference { what: Name, noun: String, to: Name, into: bool },
    IsBorrowing { what: Keeper, noun: String, #[serde(flatten, serialize_with = "as_borrows")] borrows: Vec<Loan> },
    Is { what: Name, noun: String },
    Holds { what: Name, owns: bool, noun: Option<String> },
    CanChange { through: Option<Name> },
    OnlyReads { because: Name },
    NotMut { what: Name },
    // ---- a variable's name
    /// Assigning it to another variable, or passing it by value.
    Assigning { what: Name, noun: Option<String>, copies: bool },
    /// The same for a mutable reference: passing one can reborrow, and so can
    /// a `let` with a type.
    LetMoves { what: Name },
    /// It lies behind this reference.
    StaysIn { what: Name, noun: Option<String>, because: Name },
    MustBeMut { what: Name, by: Needed, line: usize },
    IsntMut { what: Name },
    /// It isn't `mut` itself, but what it points to can be changed.
    OnlyHoldsMut { what: Name },
    // ---- a mark of the page
    /// `lender` is used on this line (`None`: the mark's own), so what still borrows it is lost.
    /// `hits`: what that use is of, by its own name: the lender, a part of it, or what it is a part of.
    Barred { what: Keeper, #[serde(flatten, serialize_with = "as_lender")] lender: Loan, does: Next, hits: Name, line: Option<usize> },
    CallerGetsThis { caller: Caller, noun: Option<String> },
    PathsPart { what: Name },
    ResultIsTemporary { of: String, noun: Option<String> },
    /// A dashed line: its way goes by code of another one.
    OtherPathBeside,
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
    let an = noun.starts_with("f32") || noun.starts_with("f64") || !noun.starts_with("One") && noun.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) || matches!(noun, "F" | "H" | "L" | "M" | "N" | "R" | "S" | "X") || noun.starts_with("Rc") || noun.starts_with("Rw") || noun.starts_with("Rng");
    format!("{} {noun}", if an { "an" } else { "a" })
}
/// "v is a Vec<i32>, which isn't Copy"
fn is_copy(what: &Name, noun: &Option<String>, copies: bool) -> String {
    match noun { Some(n) => format!("{what} is {}, which {} Copy", article(n), is_or_not(copies)), None => format!("{what}’s type {} Copy", is_or_not(copies)) }
}
fn lent(all: &[Loan]) -> Vec<&Name> { all.iter().map(Loan::what).collect() }
fn is_or_not(is: bool) -> &'static str { if is { "is" } else { "isn’t" } }
fn on(lines: &[usize]) -> String { if lines.is_empty() { String::new() } else { format!(" on {}", list(&lines.iter().map(|l| format!("L{l}")).collect::<Vec<_>>(), "or")) } }
/// "a String", "a value", "its value".
pub(super) fn some(noun: &Option<String>, without: &str) -> String { noun.as_deref().map_or(without.to_owned(), article) }
pub(super) fn verb(owns: bool) -> &'static str { if owns { "owns" } else { "holds" } }
/// Our own words start a sentence with a capital; code keeps its own.
pub(super) fn up(s: String) -> String {
    let ours = ["the value inside ", "the field ", "the last element of ", "an element of ", "a slice of ", "one of the values inside ", "what ", "the temporary ", "a temporary value", "the function’s ", "the ? ", "the for loop ", "the match ", "the if let ", "the while let ", "this line ", "this temporary value ", "indexing ", "the caller ", "the closure’s caller ", "the indexing ", "any element ", "a part ", "the first ", "the second ", "the third ", "the fourth ", "the last "];
    if ours.iter().any(|w| s.starts_with(w)) || s.starts_with("the ") { format!("{}{}", s[..1].to_uppercase(), &s[1..]) } else { s }
}
impl Claim {
    /// The sentence as it explains, without its full stop.
    #[deny(unused_variables)]
    pub fn long(&self) -> String {
        let outer = WORDING.replace(true);
        let s = |n: &[&Name]| if n.len() == 1 { "" } else { "s" };
        let said = up(match self {
            Claim::Moves { what, to } => match to {
                To::Place(t) => format!("{what} moves to {t}"),
                To::Into(f) => format!("{what} moves into {f}"),
                To::New { noun: None } => format!("{what} moves here"),
                To::New { noun: Some(n) } => format!("{what} moves into the new {n}"),
            },
            Claim::CantUseAfter { what, whole } => format!("You can’t use {what}{} after this", if *whole { " as a whole" } else { "" }),
            Claim::CopiedTo { what, to, into } => format!("{what} is copied {} {to}", if *into { "into" } else { "to" }),
            Claim::CopiedIntoNew { what, noun: None } => format!("{what} is copied"),
            Claim::CopiedIntoNew { what, noun: Some(n) } => format!("{what} is copied into the new {n}"),
            Claim::Reads { what } => format!("This line reads {what}"),

            Claim::Gets { what, noun, from } => format!("{what} gets {} from {from}", some(noun, "its value")),
            Claim::GetsAsPart { what, whole } => format!("{what} gets its value with {whole}"),
            Claim::GetsNew { what, noun } => format!("{what} gets {}", some(noun, "a value")),
            Claim::GetsResult { what, noun, of } => format!("{what} gets {} from {of}", article(noun)),
            Claim::Changes { what } => format!("This line changes {what}"),
            Claim::ChangesThrough { what, through } => format!("This line changes {what} through {through}"),
            Claim::OldDropped => "The old one is dropped".into(),
            Claim::ItBorrows { what, who } => format!("It borrows {}, so {} borrowed while {who} is used", list(&lent(what), "and"), if what.len() == 1 { "that stays" } else { "they stay" }),
            Claim::ResultMovesInto { noun, of, to } => format!("The {noun} from {of} moves into {to}"),
            Claim::Passed { caller, moves: true, noun, to } => format!("{caller} moves {} into {to}", article(noun)),
            Claim::Passed { caller, moves: false, noun, to } => format!("{caller} passes {} as {to}", article(noun)),

            Claim::BorrowMade { by, loan, then } => {
                let (what, how) = (loan.what(), loan.how());
                let by = match by { By::Call(f) => f.clone(), By::ThisLine => "This line".into(), By::ForLoop => "The for loop".into(), By::Holder(h) => h.to_string() };
                format!("{by} borrows {what} {}{}", how.adverb(), match then {
                    Then::Made => String::new(),
                    Then::OnlyHere => " until it returns".into(),
                    Then::ResultOver => ". Its result isn’t used after this line, so the borrow ends here".into(),
                    Then::ResultKeeps(f) => format!(", and its result keeps this borrow until {f} returns"),
                    Then::For(who) => format!(" for {}", list(who, "and")),
                })
            }
            Claim::SameReference { who, noun, like } => format!("{who} now points to the same {noun} as {like}"),
            Claim::ArmGets { who, loan, line } => format!("{who} keeps the borrow of {} from L{line}", loan.what()),
            Claim::ResultBorrows { back } => format!("What the caller gets borrows {} {}, so {} stays borrowed while it is used", back.loan().what(), back.loan().how().adverb(), if back.loan().what() == back.root() { "that".to_owned() } else { back.root().to_string() }),

            Claim::BorrowEnds { last, loans } => {
                let (how, of) = (loans.how(), &loans.names()[..]);
                let what = format!("he {} borrow{} of {} end{} here", how.adjective(), s(of), list(of, "and"), if of.len() == 1 { "s" } else { "" });
                match last { Some(w) => format!("{w} isn’t used after this, so t{what}"), None => format!("T{what}") }
            }
            Claim::MayEnd { loans } => format!("The {} borrow{} of {} may end here", loans.how().adjective(), s(&loans.names()), list(&loans.names(), "and")),
            Claim::NotBorrowedAfter { loans } => format!("{} {} borrowed any more after this", list(&loans.names(), "and"), if loans.all().len() == 1 { "isn’t" } else { "aren’t" }),

            Claim::OutOfScope { what } => format!("{what} goes out of scope"),
            Claim::ItsDropped { noun } => format!("Its {} is dropped here", noun.as_deref().unwrap_or("value")),
            Claim::DroppedIfThere => "If it still has its value, that is dropped here".into(),
            Claim::ItMovedOut { lines } => format!("Its value moved{}, so nothing is dropped here", on(lines)),
            Claim::PartDropped { what, whole } => format!("{what} is dropped with {whole}"),
            Claim::PartMoves { what, whole } => format!("{what} moves with {whole}"),
            Claim::TemporaryDropped { noun } => format!("The temporary {noun} is dropped here"),

            Claim::NotInScope { what, line } => format!("{what} isn’t in scope until its let ends on L{line}"),
            Claim::LoopItems => "The loop takes its items from this iterator".into(),
            Claim::MovedOut { what, lines, each, may, whole } => format!("{}, so you can’t use {}",
                if each.is_empty() { format!("{} {}moved{}", list(what, "and"), if *may { "may have " } else { "" }, on(lines)) } else { list(&what.iter().zip(each).map(|(w, l)| format!("{w} moved{}", on(l))).collect::<Vec<_>>(), "and") },
                whole.as_ref().map_or_else(|| list(what, "and"), |w| format!("{w} as a whole"))),
            Claim::Borrowed { loan, by } => format!("{} is borrowed {}{}", loan.what(), loan.how().adverb(), if by.is_empty() { String::new() } else { format!(" by {}", list(by, "and")) }),
            Claim::Restricted { what, line, limits } => {
                let limits = match limits { Limits::NoUse => format!("ou can’t use {what}"), Limits::Read => format!("ou can read {what} but not change or move it") };
                match line { Some(n) => format!("Until L{n}, y{limits}"), None => format!("Y{limits} here") }
            }
            Claim::IsReference { what, noun, to, into } => format!("{what} is {} {} {to}", article(noun), if *into { "into" } else { "to" }),
            Claim::IsBorrowing { what, noun, borrows } => format!("{what} is {} that borrows {}", article(noun), list(&lent(borrows), "and")),
            Claim::Is { what, noun } => format!("{what} is {}", article(noun)),
            Claim::Holds { what, owns, noun } => format!("{what} {} {}", verb(*owns), some(noun, if *owns { "its value" } else { "a value" })),
            Claim::CanChange { through } => format!("You can read and change it{}", through.as_ref().map_or(String::new(), |r| format!(" through {r}"))),
            Claim::OnlyReads { because } => format!("You can only read it, because {because} is an immutable reference"),
            Claim::NotMut { what } => format!("{what} isn’t mut, so you can’t change it"),

            Claim::Assigning { what, noun, copies } => format!("{}: assigning it to another variable or passing it by value {} it", is_copy(what, noun, *copies), if *copies { "copies" } else { "moves" }),
            Claim::LetMoves { what } => format!("That isn’t Copy: let {} = {} moves it", what.another(), what.bare()),
            Claim::StaysIn { what, noun, because } => format!("{}: it can’t move out of {because}, which is a reference", is_copy(what, noun, false)),
            Claim::MustBeMut { what, by, line } => format!("{what} must be mut: {}", by.why(*line)),
            Claim::IsntMut { what } => format!("{what} isn’t mut"),
            Claim::OnlyHoldsMut { what } => format!("{what} isn’t mut; it holds a mutable reference"),

            Claim::Barred { what, lender, does, hits, line } => {
                let (how, lender) = (lender.how().adjective(), lender.what());
                let act = match does {
                    Next::Moves => format!("moves {hits}"), Next::Gets => format!("changes {hits}"), Next::Dropped => format!("drops {hits}"), Next::Read => format!("reads {hits}"),
                    Next::Borrowed { mutably } => format!("borrows {hits} {}", if *mutably { "mutably" } else { "immutably" }),
                };
                match line {
                    Some(l) => format!("{what} needs the {how} borrow of {lender}, and L{l} {act}, so you can’t use {what} any more"),
                    None => format!("{what} needs the {how} borrow of {lender}, and this line {act}, so you can’t use {what} after this"),
                }
            }
            Claim::CallerGetsThis { caller, noun } => format!("{caller} gets {}", some(noun, "a value")),
            Claim::PathsPart { what } => format!("The paths of {what} part here"),
            Claim::ResultIsTemporary { of, noun } => format!("The result of {of} is a temporary {}", noun.as_deref().unwrap_or("value")),
            Claim::OtherPathBeside => "The lines beside this belong to another path".into(),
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
impl Serialize for Case { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.words().trim_end_matches(", ")) } }
impl From<Claim> for Sentence { fn from(claim: Claim) -> Self { Sentence { when: None, claim } } }

/// What a mark says, in the order it is told.
pub(crate) type Text = Vec<Sentence>;

impl Claim {
    /// It has moved, or has no value, or rustc counts it as gone.
    pub(super) fn cant_use(what: Name) -> Self { Claim::Restricted { what, line: None, limits: Limits::NoUse } }
    /// It tells of an event, not of what holds after it.
    pub(super) fn is_done(&self) -> bool {
        match self {
            c => matches!(c, Claim::BorrowMade { .. } | Claim::Moves { .. } | Claim::CopiedTo { .. } | Claim::CopiedIntoNew { .. } | Claim::GetsNew { .. } | Claim::Gets { .. } | Claim::GetsResult { .. } | Claim::Changes { .. } | Claim::ChangesThrough { .. }),
        }
    }
    /// It takes a value away, or says that it is gone: never so on a way that doesn't have the event.
    pub(super) fn takes(&self) -> bool {
        matches!(self, Claim::Moves { .. } | Claim::CantUseAfter { .. } | Claim::PartMoves { .. } | Claim::ResultMovesInto { .. } | Claim::OldDropped | Claim::OutOfScope { .. } | Claim::ItsDropped { .. } | Claim::DroppedIfThere | Claim::ItMovedOut { .. } | Claim::PartDropped { .. } | Claim::TemporaryDropped { .. })
    }
    /// The same of a value with a name: its column shows it.
    pub(super) fn takes_mine(&self) -> bool { self.takes() && !matches!(self, Claim::ResultMovesInto { .. }) && !matches!(self, Claim::Moves { what, .. } if what.place.is_none()) }
    /// Both say what one call borrows, each something else.
    fn one_call(&self, other: &Self) -> bool {
        matches!((self, other), (Claim::BorrowMade { by: By::Call(a), loan: x, then: Then::OnlyHere }, Claim::BorrowMade { by: By::Call(b), loan: y, then: Then::OnlyHere }) if a == b && x.how() == y.how())
    }
    /// Without "this line", for a mark on another one.
    pub(super) fn unpointed(self) -> Self {
        match self {
            Claim::Changes { what } => Claim::GetsNew { what, noun: None },
            Claim::ChangesThrough { what, .. } => Claim::GetsNew { what, noun: None },
            c => c,
        }
    }
}

/// A mark's text: what holds on the same ways is one sentence with them.
pub(crate) fn print(text: &Text) -> String {
    let mut out = String::new();
    let mut now: Option<&Case> = None;
    let mut first = true;
    let mut rest = &text[..];
    while let [Sentence { when, claim }, ..] = rest {
        // (One call that borrows several: `println!("{} {}", p.x, p.y)`.)
        let with = rest.iter().take_while(|s| s.when == *when && claim.one_call(&s.claim)).count().max(1);
        let s = match claim {
            Claim::BorrowMade { by: By::Call(f), loan, .. } if with > 1 => {
                let all: Vec<String> = rest[..with].iter().filter_map(|s| match &s.claim { Claim::BorrowMade { loan, .. } => { WORDING.set(true); let t = loan.what().to_string(); WORDING.set(false); Some(t) }, _ => None }).collect();
                up(format!("{f} borrows {} {} until it returns", list(&all, "and"), loan.how().adverb()))
            }
            c => c.long(),
        };
        // ("On L12, value from L12 gets …": the row is said already.)
        let row = when.as_ref().and_then(|w| w.words().strip_prefix("On ")).and_then(|w| w.split_once(", ")).map(|w| format!(" from {} ", w.0));
        let s = match row.and_then(|r| s.split_once(&r).filter(|(name, _)| !name.contains(' ')).map(|(name, more)| format!("{name} {more}"))) { Some(short) => short, None => s };
        rest = &rest[with..];
        let same = !first && when.as_ref() == now;
        match when {
            Some(_) if same => { out.pop(); out.push_str("; "); out.push_str(&low(&s)); }
            Some(c) => { if !out.is_empty() { out.push(' '); } out.push_str(c.words()); out.push_str(&low(&s)); }
            None => { if !out.is_empty() { out.push(' '); } out.push_str(&s); }
        }
        out.push('.');
        now = when.as_ref();
        first = false;
    }
    out
}

/// Our own words lose their capital inside a sentence; code keeps its own.
pub(super) fn low(s: &str) -> String {
    let ours = ["The ", "There is ", "This ", "It ", "Nothing ", "If ", "What ", "You ", "Rust ", "Its ", "On ", "An element ", "A slice ", "A temporary ", "One of ", "Indexing ", "Only ", "A value ", "A part ", "Until ", "While ", "One ", "Each call ", "When the closure ",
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
        let when = Some(Case::of_a_test("When c is true, "));
        let out = |when: &Option<Case>, claim| Sentence { when: when.clone(), claim };
        let text = vec![
            out(&when, Claim::GetsNew { what: n("t"), noun: Some("String".into()) }),
            out(&when, Claim::ItBorrows { what: vec![Loan::of_a_test("s", How::Shared)], who: Keeper::of_a_test("t") }),
            out(&None, Claim::OutOfScope { what: n("s") }),
        ];
        assert_eq!(print(&text), "When c is true, t gets a String; it borrows s, so that stays borrowed while t is used. s goes out of scope.");
        assert_eq!(print(&text[..1].to_vec()), "When c is true, t gets a String.");
        assert_eq!(print(&vec![]), "");
    }

    #[test]
    fn a_claim_goes_out_as_data() {
        let s = Sentence { when: Some(Case::of_a_test("On each pass, ")), claim: Claim::BorrowMade { by: By::Call("f".into()), loan: Loan::of_a_test("v", How::Shared), then: Then::For(vec![Keeper::of_a_test("r")]) } };
        assert_eq!(serde_json::to_string(&s).unwrap(),
            r#"{"when":"On each pass","claim":{"BorrowMade":{"by":{"Call":"f"},"what":{"text":"v"},"how":"Shared","loan":0,"then":{"For":[{"text":"r"}]}}}}"#);
    }
}
