//! A claim and its certainty are also the data exported for independent checks.
use super::{Callee,TypeName,Row,Deadline,as_borrows, Keeper, Loan, Loans, Case, Place};
use serde::Serialize;
use crate::{Wording as W,Assignment,Passing,Captured,ClosureBody,Method};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Name {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub var: Option<String>,
}
impl Name {
    pub fn closure() -> Self { Self::from("the closure") }
    pub fn caller() -> Self { Self::from("the caller") }

    pub fn loop_name(row: Option<Row>, occurrence: usize) -> Self {
        let mut text = crate::numbered_name("the loop", occurrence);
        if let Some(r) = row { text.push_str(&format!(" on L{}", r.number())); }
        Self::from(text)
    }

    pub fn old_value(self) -> Self {
        Self { text: format!("the old value of {}", self.text), ..self }
    }

    pub fn pointed_to(&self) -> Self { self.target(false, false) }

    pub fn transitively_pointed_to(&self) -> Self { self.target(true, false) }

    pub fn target(&self, transitive:bool, previous:bool) -> Self {
        let depth=if transitive { " transitively" } else { "" };
        let verb=if previous { "pointed" } else { "points" };
        Self { text: format!("what {}{depth} {verb} to", self.text), ..self.clone() }
    }

    pub fn inside(&self) -> Self {
        Self { text: format!("the value inside {}", self.text), ..self.clone() }
    }

    pub fn within(&self, owner:&Self) -> Self {
        Self { text: format!("{} in {owner}",self.text), ..self.clone() }
    }

    pub fn fixed_element(&self,offset:u64,from_end:bool,direct:bool)->Self {
        let text=match (from_end,offset) {
            (false,i) if direct=>format!("{}[{i}]",self.text),
            (false,i)=>format!("the element at index {i} of {}",self.text),
            (true,1)=>format!("the last element of {}",self.text),
            (true,n)=>format!("element {n} from the end of {}",self.text),
        };
        Self {text,..self.clone()}
    }

    pub fn part_of(&self) -> Self {
        Self { text: format!("part of {}", self.text), ..self.clone() }
    }

    pub fn slice_of(&self) -> Self {
        Self { text: format!("a slice of {}", self.text), ..self.clone() }
    }

    pub fn new_value(noun: &Option<TypeName>) -> Self {
        Self::from(new(noun))
    }
}
impl From<String> for Name { fn from(text: String) -> Self { Self { text, place: None, var: None } } }
impl From<&str> for Name { fn from(s: &str) -> Self { s.to_owned().into() } }
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.text) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum How { Shared, Mutable }
impl How {
    pub fn adverb(self) -> &'static str { if self == How::Shared { "immutably" } else { "mutably" } }
    pub fn adjective(self) -> &'static str { if self == How::Shared { "immutable" } else { "mutable" } }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub enum Environment {
    #[serde(rename="the closure")] Closure,
    #[serde(rename="the async block")] AsyncBlock,
}
impl Environment {
    pub fn name(self)->Name { match self {
        Self::Closure=>Name::closure(),
        Self::AsyncBlock=>"the async block".into(),
    }}
}

// The caller is a named destination in the exported record. The key
// `caller` denotes a nested claim, so the copied return flag is `to_caller`.
fn caller_name<S: serde::Serializer>(s: S) -> Result<S::Ok, S::Error> {
    Name::caller().serialize(s)
}

/// Where a value goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum To {
    #[serde(serialize_with="caller_name")]
    Caller,
    /// A variable.
    Place(Name),
    /// A call, a closure, a `match`: in the words of the page.
    Into(Callee),
    #[serde(rename="Into")]
    Capture(Environment),
    /// Into a struct, tuple or variant that is made here, by its name in the source.
    New { noun: Option<TypeName> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum By { Call(Callee), ThisLine, ForLoop, Holder(Keeper), Holders(crate::NonEmpty<Keeper>), Closure(Name), AsyncBlock(Name) }

impl By {
    pub fn environment(kind:Environment,what:Name)->Self {match kind {
        Environment::Closure=>Self::Closure(what),
        Environment::AsyncBlock=>Self::AsyncBlock(what),
    }}
}

impl std::fmt::Display for By {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Call(name) => f.write_str(name.label()),
            Self::ThisLine => f.write_str("This line"),
            Self::ForLoop => f.write_str("The loop"),
            Self::Holder(h) => h.fmt(f),
            Self::Holders(hs) => f.write_str(&list(hs.as_slice(), "and")),
            Self::Closure(what) => write!(f,"The closure {what}"),
            Self::AsyncBlock(what) => write!(f,"The async block {what}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Then {
    Made,
    OnlyHere,
    /// The invocation has no normal return on the borrowing path.
    /// The same short sentence as Made, with a different endpoint.
    NoReturn,
    For(Vec<Keeper>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Declaration {
    Static { copies:bool },
    StaticField { item:Name, copies:bool },
    StaticMove,
    ImmutableReference { target: Name, pointee_copy: bool },
    BehindReference { target: Name },
    ThroughDeref {
        depth: usize,
        /// Other projections described by this transitive target.
        #[serde(skip_serializing_if="Vec::is_empty")]
        further: Vec<usize>,
    },
    ThroughIndex { index: String },
    HasDrop { noun: TypeName },
    AlreadyAssigned,
}

fn no(v: &bool) -> bool { !*v }

/// The public data are the reasons for the marks. Within one kind the
/// choice of wording depends only on these fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Claim {
    Holds { what: Name, owns: bool, noun: TypeName },
    IsReference { what: Name, how: How, to: Name },
    IsBorrowing { what: Keeper, owns: bool, noun: TypeName, #[serde(flatten, serialize_with = "as_borrows")] borrows: Vec<Loan> },
    NoValue { what: Name, may: bool },
    MovedOut { what: Vec<Name>, lines: Vec<Row>, may: bool, whole: Option<Name>, until_new: bool },
    Borrowed {
        #[serde(flatten)] loan: Loan, by: Vec<Keeper>, may: bool, line: Option<Deadline>,
        #[serde(skip_serializing_if="no")] indirect: bool,
    },
    OtherPathBeside,
    GetsNew { what: Name, noun: TypeName, supply:Assignment },
    CallerGetsThis { noun: TypeName, producer:Option<Callee> },
    Passed { noun: TypeName, to: Name, passing:Passing },
    ResultIsTemporary { of: Callee, noun: TypeName },
    Moves { what: Name, to: To },
    CopiedTo { what: Name, to: Name, into: bool, #[serde(rename="to_caller",skip_serializing_if="no")] caller:bool },
    CopiedIntoNew { what: Name, noun: Option<TypeName> },
    Reads { what: Name, discriminant: bool },
    Changes { what: Name, noun:TypeName },
    ChangesThrough { what: Name, noun:TypeName, through: Name },
    BorrowMade { by: By, #[serde(flatten)] loan: Loan, then: Then,
                 #[serde(skip_serializing_if="no")] reborrow: bool },
    BorrowEnds { #[serde(flatten)] cause: Ending, #[serde(flatten)] loans: Loans },
    OutOfScope { what: crate::ScopedName },
    ItsDropped { noun: crate::DropTypes },
    DroppedIfThere { noun:TypeName },
    ItMovedOut { noun:TypeName, lines: Vec<Row> },
    OldDropped { of: Name, noun:TypeName, conditional: bool },
    PartMoved { what:Name, lines:Vec<Row> },
    Body(ClosureBody),
    Capture { by:Name, place:Name, mode:Captured },
    NotMut { what: Name },
    PassingMutable { what:Name,binding:Option<crate::Binding> },
    Assigning { what: Name, noun: TypeName, copies: bool, binding:Option<crate::Binding> },
    Declared { what: Name, rule: Declaration },
    Reserved { by: By, #[serde(flatten)] loan: Loan },
    Guard { what: Name, #[serde(skip_serializing_if="no")] read_only:bool },
    RawPointer { what: Name, to: Name },
    Signature { of: String, result: Name, inputs: [Name; 2] },
    UntilDrop { #[serde(flatten)] loan: Loan, holder: Keeper, line: Row },
    Lifetime { what: Name, lifetime: String },
}

/// The cause without its proof. Two choices give the same sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending { Every, Last { holders: crate::NonEmpty<Keeper>, branch: bool }, Sometimes }
impl From<crate::EndCause> for Ending {
    fn from(cause: crate::EndCause) -> Self {
        match cause {
            crate::EndCause::Every => Self::Every,
            crate::EndCause::Last { holders, branch } => Self::Last { holders, branch },
            crate::EndCause::Sometimes(_) => Self::Sometimes,
        }
    }
}
impl Serialize for Ending {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            last: Option<&'a Keeper>,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            holders: &'a [Keeper],
            branch: bool,
        }
        match self {
            Self::Every | Self::Sometimes => Wire { last: None, holders: &[], branch: false },
            Self::Last { holders, branch } => match holders.as_slice() {
                [one] => Wire { last: Some(one), holders: &[], branch: *branch },
                many => Wire { last: None, holders: many, branch: *branch },
            },
        }.serialize(s)
    }
}

fn list<T: std::fmt::Display>(items: &[T], word: &str) -> String {
    match items {
        [] => panic!("a list of names or lines must have at least one member"),
        [a] => a.to_string(),
        [rest @ .., last] => format!("{} {word} {last}", rest.iter().map(T::to_string).collect::<Vec<_>>().join(", ")),
    }
}

impl crate::DropTypes {
    pub(crate) fn label(&self)->String {
        list(&self.0.as_slice().iter().map(TypeName::label).collect::<Vec<_>>(),"or")
    }
}

fn an(noun: &str) -> bool {
    noun.starts_with("f32") || noun.starts_with("f64") ||
        !noun.starts_with("One") && noun.starts_with(['A','E','I','O','a','e','i','o']) ||
        matches!(noun, "F" | "H" | "L" | "M" | "N" | "R" | "S" | "X") ||
        noun.starts_with("Rc") || noun.starts_with("Rw") || noun.starts_with("Rng")
}
fn new(noun: &Option<TypeName>) -> String { format!("the new {}",noun.as_ref().map(TypeName::label).unwrap_or("value")) }
fn rows(lines: &[Row]) -> String {
    let mut names = lines.iter().map(|n| format!("L{}",n.number())).collect::<Vec<_>>();
    if let Some(first) = names.first_mut() { first.remove(0); }
    list(&names,"or")
}

#[derive(PartialEq,Eq)]
struct Filled {
    form: W,
    fields: Vec<(&'static str, String)>,
    how: Option<How>,
    caller: bool,
}
macro_rules! fill {
    ($form:expr $(, $key:literal=$v:expr)* $(;)?) => {
        Filled { form: $form, fields: vec![$(($key, ($v).to_string())),*], how: None, caller:false }
    }
}
impl Filled {
    fn returning(mut self,caller:bool)->Self { self.caller=caller; self }
    fn with(mut self, how: How) -> Self { self.how = Some(how); self }

    /// Scan the template alone. Code (including a `{s}` inside an
    /// expression) is opaque. Do not substitute inside earlier fields.
    fn words(&self) -> String {
        let mut fixed = self.form.template().replace("can't","can’t").replace("isn't","isn’t").replace("aren't","aren’t");
        if self.caller { fixed=fixed.replace(" into {f}"," to {f}"); }
        if let Some(how) = self.how {
            if how == How::Mutable { fixed = fixed.replace("an immutable|mutable","a mutable"); }
            fixed = fixed.replace("immutable|mutable",how.adjective()).replace("immutably|mutably",how.adverb());
        }
        if self.fields.iter().any(|(key,noun)| *key == "T" && an(noun)) {
            fixed = fixed.replace(" a {T}"," an {T}").replace("A {T}","An {T}");
        }
        let mut rest = fixed.strip_suffix('.').unwrap();
        let mut out = String::new();
        while let Some((prefix, tail)) = rest.split_once('{') {
            out.push_str(prefix);
            let (key, next) = tail.split_once('}').expect("unclosed field");
            let (_,value) = self.fields.iter().find(|(k,_)| *k == key)
                .unwrap_or_else(|| panic!("{:?} needs {key}",self.form));
            assert!(!value.is_empty(), "empty {key} for {:?}",self.form);
            if out.is_empty() {
                out.push_str(&up(value));
            } else {
                out.push_str(value);
            }
            rest = next;
        }
        out.push_str(rest);
        out
    }
}

impl Claim {
    pub fn wording(&self,may:bool) -> W { self.fill(may).form }
    #[cfg(test)]
    pub fn long(&self) -> String { self.fill(false).words() }

    fn fill(&self,may:bool) -> Filled {
        use Claim::*;
        match self {
            Holds { what, owns, noun } => fill!(if *owns { W::Own } else { W::Hold }, "x"=what,"T"=noun.label()),
            IsReference { what, how, to } => fill!(W::Reference,"r"=what,"place"=to).with(*how),
            IsBorrowing { what, owns, noun, borrows } =>
                fill!(if *owns {W::OwnCarry} else {W::Carry},"x"=what,"T"=noun.label(),"s"=list(&borrows.iter().flat_map(Loan::subjects).collect::<Vec<_>>(),"and")),
            NoValue { what, may } => fill!(if *may { W::MaybeEmpty } else { W::Empty },"x"=what),
            MovedOut { what, lines, may, whole, until_new } => {
                let moved = list(what,if *may { "or" } else { "and" });
                if let Some(s) = whole {
                    fill!(if *may { W::MaybePart } else { W::Part },"s.part"=moved,"n"=rows(lines),"s"=s)
                } else {
                    let form = match (may,until_new) {
                        (false,false) => W::Moved, (true,false) => W::MaybeMoved,
                        (false,true) => W::MovedUntil, (true,true) => W::MaybeMovedUntil,
                    };
                    fill!(form,"s"=moved,"n"=rows(lines))
                }
            }
            Borrowed { loan, by, may, line, indirect } => {
                let form = match (loan.how(),may,line.is_some()) {
                    (How::Mutable,false,false) if *indirect => W::Kept,
                    (How::Mutable,true,false) if *indirect => W::MaybeKept,
                    (How::Mutable,false,true) if *indirect => W::KeptUntil,
                    (How::Mutable,true,true) if *indirect => W::MaybeKeptUntil,
                    (How::Shared,false,false) => W::Shared, (How::Shared,true,false) => W::MaybeShared,
                    (How::Mutable,false,false) => W::Exclusive, (How::Mutable,true,false) => W::MaybeExclusive,
                    (How::Shared,false,true) => W::SharedUntil, (How::Shared,true,true) => W::MaybeSharedUntil,
                    (How::Mutable,false,true) => W::ExclusiveUntil, (How::Mutable,true,true) => W::MaybeExclusiveUntil,
                };
                let mut a = fill!(form,"s"=loan.what(),"r"=list(by,"and"));
                if let Some(n) = line { a.fields.push(("n",n.row().number().to_string())); }
                a
            }
            OtherPathBeside => fill!(W::Other),
            GetsNew { what, noun, supply } => match supply {
                Assignment::Value => fill!(if may { W::MayAssigned } else { W::Assigned },"x"=what,"T"=noun.label()),
                Assignment::Copied(f) => fill!(if may { W::MayCallCopies } else { W::CallCopies },"f"=f.label(),"x"=what,"T"=noun.label()),
                Assignment::Produced(f) => fill!(if may { W::MayCallMoves } else { W::CallMoves },"f"=f.label(),"x"=what,"T"=noun.label()),
                Assignment::StringLiteral => fill!(if may { W::MayStringLiteral } else { W::StringLiteral },"x"=what),
                Assignment::Reference {how,lenders} =>
                    fill!(if may { W::MayReferenceResult } else { W::ReferenceResult },"x"=what,"s"=list(lenders.as_slice(),"and")).with(*how),
            },
            CallerGetsThis { noun, producer:None } => fill!(if may { W::MayCaller } else { W::Caller },"T"=noun.label()),
            CallerGetsThis { noun, producer:Some(f) } =>
                fill!(if may { W::MayCallReturns } else { W::CallReturns },"f"=f.label(),"T"=noun.label()),
            Passed { noun, to, passing } => fill!(match passing {
                Passing::MutableReference=>W::Passed,Passing::Copy=>W::CopiedParameter,Passing::Move=>W::MovedParameter,
            },"x"=to,"T"=noun.label()),
            ResultIsTemporary { of, noun } => fill!(W::Temporary,"f"=of.label(),"T"=noun.label()),
            Moves { what, to: To::Place(to) } => fill!(if may { W::MayMoveInto } else { W::MoveInto },"x"=what,"f"=to),
            Moves { what, to: To::Caller } => fill!(if may { W::MayMoveInto } else { W::MoveInto },"x"=what,"f"="the caller").returning(true),
            Moves { what, to: To::Into(f) } => fill!(if may { W::MayMoveInto } else { W::MoveInto },"x"=what,"f"=f.label()),
            Moves { what, to: To::Capture(kind) } => fill!(if may { W::MayMoveInto } else { W::MoveInto },"x"=what,"f"=kind.name()),
            Moves { what, to: To::New { noun } } => fill!(if may { W::MayMoveInto } else { W::MoveInto },"x"=what,"f"=new(noun)),
            CopiedTo { what, to, caller, .. } => fill!(if may { W::MayCopyInto } else { W::CopyInto },"x"=what,"f"=to).returning(*caller),
            CopiedIntoNew { what, noun } => fill!(if may { W::MayCopyInto } else { W::CopyInto },"x"=what,"f"=new(noun)),
            Reads { what,.. } => fill!(if may { W::MayRead } else { W::Read },"x"=what),
            Changes { what,noun } => fill!(if may { W::MayAssigned } else { W::Assigned },"x"=what,"T"=noun.label()),
            ChangesThrough { what,noun,through } => fill!(if may { W::MayThrough } else { W::Through },"x"=what,"T"=noun.label(),"r"=through),
            BorrowMade { by:By::ThisLine, loan, reborrow, .. } => {
                if *reborrow {
                    fill!(if may { W::MayReborrowed } else { W::Reborrowed },"place"=loan.what())
                } else {
                    fill!(if may { W::MayBorrowed } else { W::Borrowed },"s"=loan.what())
                }.with(loan.how())
            }
            BorrowMade { by:By::Holders(hs), loan, reborrow, .. } => {
                let r = list(hs.as_slice(), "and");
                if *reborrow {
                    fill!(if may { W::MayReborrowedBy } else { W::ReborrowedBy },"place"=loan.what(),"r"=r)
                } else {
                    fill!(if may { W::MayBorrowedBy } else { W::BorrowedBy },"s"=loan.what(),"r"=r)
                }.with(loan.how())
            }
            BorrowMade { by, loan, then, reborrow } => {
                let s = loan.what();
                match (reborrow,matches!(then,Then::OnlyHere)) {
                    (false,false) => fill!(if may { W::MayLend } else { W::Lend },"r"=by,"s"=s),
                    (false,true) => fill!(if may { W::MayLendUntil } else { W::LendUntil },"f"=by,"s"=s),
                    (true,false) => fill!(if may { W::MayRelend } else { W::Relend },"r"=by,"place"=s),
                    (true,true) => fill!(if may { W::MayRelendUntil } else { W::RelendUntil },"f"=by,"place"=s),
                }.with(loan.how())
            }
            BorrowEnds { cause, loans } => {
                let s = list(&loans.names(),"and");
                match cause {
                    Ending::Last { holders, branch } => {
                        let many = holders.as_slice().len() > 1;
                        let form = match (*branch, many) {
                            (false, false) => W::Last,
                            (false, true) => W::LastMany,
                            (true, false) => W::Unused,
                            (true, true) => W::UnusedMany,
                        };
                        fill!(form,"r"=list(holders.as_slice(),"and"),"s"=s)
                    }
                    Ending::Every => fill!(W::End,"s"=s),
                    Ending::Sometimes => fill!(W::MayEnd,"s"=s),
                }.with(loans.how())
            }
            OutOfScope { what } => fill!(if may { W::MayScope } else { W::Scope },"x"=what.name()),
            ItsDropped { noun } => fill!(if may { W::MayDrop } else { W::Drop },"T"=noun.label()),
            DroppedIfThere {noun} => fill!(W::IfPresent,"T"=noun.label()),
            ItMovedOut {noun,lines} => fill!(W::NoDrop,"T"=noun.label(),"n"=rows(lines)),
            OldDropped {of,noun,conditional} => fill!(if *conditional { W::IfOld } else if may { W::MayOld } else { W::Old },"T"=noun.label(),"x"=of),
            PartMoved {what,lines} => fill!(W::PartMoved,"s.part"=what,"n"=rows(lines)),
            Body(ClosureBody::Anonymous) => fill!(W::Closure),
            Body(ClosureBody::Named(c)) => fill!(W::ClosureNamed,"c"=c),
            Body(ClosureBody::Passed(f)) => fill!(W::ClosurePassed,"f"=f.label()),
            Capture {by,place,mode} => match mode {
                Captured::Reference(how) => fill!(W::CaptureReference,"c"=by,"s"=place).with(*how),
                Captured::Value(method) => fill!(if *method==Method::Move {W::CaptureMove} else {W::CaptureCopy},"c"=by,"s"=place),
            },
            PassingMutable {what,..} => fill!(W::PassMut,"x"=what),
            Assigning { what, noun, copies,.. } =>
                fill!(if *copies { W::CopyType } else { W::MoveType },"x"=what,"T"=noun.label()),
            NotMut { what } => fill!(W::NotMut,"x"=what),
            Declared { what, rule } => match rule {
                Declaration::Static { copies } => fill!(if *copies { W::StaticCopy } else { W::StaticItem },"x"=what),
                Declaration::StaticField { item,copies } => fill!(if *copies { W::StaticCopyField } else { W::StaticField },"s"=item,"x"=what),
                Declaration::StaticMove => fill!(W::StaticMove,"x"=what),
                Declaration::AlreadyAssigned => fill!(W::AlreadyAssigned,"x"=what),
                Declaration::ImmutableReference { target, pointee_copy } =>
                    fill!(if *pointee_copy { W::ImmutableReference } else { W::ImmutableNonCopy },"r"=what,"place"=target),
                Declaration::BehindReference { target } => fill!(W::BehindReference,"r"=what,"place"=target),
                Declaration::ThroughDeref { depth,.. } =>
                    fill!(W::BehindReference,"r"=what,"place"=what.target(*depth>1,false)),
                Declaration::ThroughIndex { index } => fill!(W::Index,"v"=what,"i"=index),
                Declaration::HasDrop { noun } => fill!(W::HasDrop,"T"=noun.label()),
            },
            Reserved { by, loan } => fill!(W::Reserve,"f"=by,"v"=loan.what()),
            Guard { what, read_only:true } => fill!(W::GuardRead,"x"=what),
            Guard { what, read_only:false } => fill!(W::Guard,"x"=what),
            RawPointer { what, to } => fill!(W::Raw,"p"=what,"n"=to),
            Signature { of, result, inputs: [a,b] } => fill!(W::Signature,"f"=of,"r"=result,"a"=a,"b"=b),
            UntilDrop { loan, holder, line } => fill!(W::UntilDrop,"s"=loan.what(),"g"=holder,"n"=line.number()),
            Lifetime { what, lifetime } => fill!(W::Lifetime,"x"=what,"'a"=lifetime),
        }
    }
}

/// Capitalize a descriptive subject inside its own slot. A Rust
/// identifier like `the` must keep its case even before a space.
fn up(s: &str) -> String {
    if ["the ", "what ", "a temporary ", "an element ", "a part ", "part of ", "a slice ", "one of "].iter().any(|w| s.starts_with(w)) {
        format!("{}{}", s[..1].to_uppercase(), &s[1..])
    } else { s.to_owned() }
}
/// Certainty of an event is distinct from a fixed introduction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sentence {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Case>,
    #[serde(skip_serializing_if = "no")]
    pub may: bool,
    pub claim: Claim,
}
impl Sentence {
    /// The same spelling with the same arguments and condition has a
    /// single place in a caption, even when the loan numbers differ.
    pub(super) fn same_wording(&self,other:&Self)->bool {
        self.when==other.when && self.may==other.may &&
        self.claim.fill(self.may)==other.claim.fill(other.may)
    }
}
impl Serialize for Case { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.words().trim_end_matches(", ")) } }
impl From<Claim> for Sentence { fn from(claim: Claim) -> Self { Sentence { when: None, may:false, claim } } }

/// What a mark says, in the order it is told.
#[cfg(test)]
pub type Text = Vec<Sentence>;

/// Write the introduction once, even when several facts hold under it.
pub fn print<'a>(text: impl IntoIterator<Item=&'a Sentence>) -> String {
    let mut result = String::new();
    let mut last = None;
    for s in text {
        let words = s.claim.fill(s.may).words();
        if let Some(c) = &s.when {
            if last == Some(c) { result.push_str("; "); }
            else {
                if !result.is_empty() { result.push_str(". "); }
                result.push_str(c.words());
            }
            result.push_str(&low(&words));
        } else {
            if !result.is_empty() { result.push_str(". "); }
            result.push_str(&words);
        }
        last = s.when.as_ref();
    }
    if !result.is_empty() { result.push('.'); }
    result
}
/// Reader note naming functions written inside a local macro expansion.
pub fn macro_written_functions(names: &[&str]) -> Option<String> {
    let quote = |items: &[&str]| items.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    match names {
        [] => None,
        [one] => Some(format!("`{one}` is written by a macro, so RustViz doesn't draw it.")),
        [first @ .., last] => Some(format!(
            "{} and `{last}` are written by a macro, so RustViz doesn't draw them.",
            quote(first)
        )),
    }
}

/// Our own words lose their capital inside a sentence; code keeps its own.
pub(super) fn low(s: &str) -> String {
    let ours = ["The ", "This ", "If ", "Its ", "Until ", "What ", "An element ", "A slice ", "A temporary ", "One of "];
    if ours.iter().any(|w| s.starts_with(w)) { format!("{}{}", s[..1].to_lowercase(), &s[1..]) } else { s.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name { s.into() }

    #[test]
    fn possible_scope_and_end() {
        let maybe = |claim| Sentence { when:None, may:true, claim };
        let text = vec![
            maybe(Claim::BorrowEnds {cause:Ending::Sometimes,loans:Loan::of_a_test("form.name", How::Shared).into()}),
            maybe(Claim::OutOfScope { what:crate::ScopedName::sample(n("x")) }),
            maybe(Claim::ItsDropped { noun: crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap())).into() }),
        ];
        assert_eq!(print(&text), "The immutable borrow of form.name may end here. x may go out of scope here. If it does, the String it owns is dropped.");
        assert_eq!(print(&[]), "");
    }

    #[test]
    fn macro_written_functions_note_formats_singular_and_plural_lists() {
        assert_eq!(macro_written_functions(&[]), None);
        assert_eq!(
            macro_written_functions(&["size"]).as_deref(),
            Some("`size` is written by a macro, so RustViz doesn't draw it.")
        );
        assert_eq!(
            macro_written_functions(&["S::get", "S::len"]).as_deref(),
            Some("`S::get` and `S::len` are written by a macro, so RustViz doesn't draw them.")
        );
        assert_eq!(
            macro_written_functions(&["a", "b", "c", "d", "e", "f"]).as_deref(),
            Some("`a`, `b`, `c`, `d`, `e` and `f` are written by a macro, so RustViz doesn't draw them.")
        );
    }

    #[test]
    fn a_claim_goes_out_as_data() {
        let s = Sentence { may:false, when: Some(Case::EachPass), claim: Claim::BorrowMade { reborrow: false, by: By::Call(Callee::written("f",0..1).unwrap()), loan: Loan::of_a_test("v", How::Shared), then: Then::For(vec![Keeper::of_a_test("r")]) } };
        assert_eq!(serde_json::to_string(&s).unwrap(),
            r#"{"when":"On each pass","claim":{"BorrowMade":{"by":{"Call":"f"},"what":{"text":"v"},"how":"Shared","loan":0,"then":{"For":[{"text":"r"}]}}}}"#);
    }

    #[test]
    fn plural_borrow_ends_use_written_list_form() {
        let end = |names: &[&str], branch: bool| {
            let holders = crate::NonEmpty::collect(names.iter().map(|s| Keeper::of_a_test(s))).unwrap();
            print(&[Sentence::from(Claim::BorrowEnds {
                cause: Ending::Last { holders, branch },
                loans: Loan::of_a_test("a", How::Shared).into(),
            })])
        };
        assert_eq!(end(&["left"], false), "left isn’t used after this, so the immutable borrow of a ends here.");
        assert_eq!(end(&["left", "right"], false), "left and right aren’t used after this, so the immutable borrow of a ends here.");
        assert_eq!(end(&["a", "b", "c"], false), "a, b and c aren’t used after this, so the immutable borrow of a ends here.");
        assert_eq!(end(&["left", "right"], true), "left and right aren’t used on this branch, so the immutable borrow of a ends here.");
        assert_eq!(end(&["a", "b", "c"], true), "a, b and c aren’t used on this branch, so the immutable borrow of a ends here.");
    }
}

#[cfg(test)]
mod coverage {
    use super::*;

    #[test]
    fn each_template_can_be_filled() {
        use Claim::*;
        let who = || Keeper::of_a_test("r");
        let loan = || Loan::of_a_test("s",How::Shared);
        let name = || Name::from("s");
        let noun = || crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap()));
        let mut data = vec![
            Holds { what:name(), owns:true, noun:noun() },
            Holds { what:"x".into(), owns:false, noun:crate::TypeName::of(crate::TypeForm::Rust("i32".parse().unwrap())) },
            IsReference { what:"r".into(), how:How::Mutable, to:name() },
            IsBorrowing { what:who(), owns:false, noun:crate::TypeName::of(crate::TypeForm::Rust("Option".parse().unwrap())), borrows:vec![loan()] },
            PassingMutable {what:name(),binding:None}, OtherPathBeside, GetsNew { what:name(), noun:noun(), supply:Assignment::Value }, CallerGetsThis { noun:noun(), producer:None },
            IsBorrowing {what:who(),owns:true,noun:noun(),borrows:vec![loan()]},
            GetsNew {what:name(),noun:noun(),supply:Assignment::Copied(Callee::written("f",0..1).unwrap())},
            GetsNew {what:name(),noun:noun(),supply:Assignment::Produced(Callee::written("f",0..1).unwrap())},
            GetsNew {what:name(),noun:noun(),supply:Assignment::Reference {how:How::Shared,lenders:crate::NonEmpty::collect([name()]).unwrap()}},
            GetsNew {what:name(),noun:noun(),supply:Assignment::StringLiteral},
            CallerGetsThis {noun:noun(),producer:Some(Callee::written("g",0..1).unwrap())},
            Passed {noun:noun(),to:name(),passing:Passing::Copy},
            Passed {noun:noun(),to:name(),passing:Passing::Move},
            Body(ClosureBody::Anonymous),
            Body(ClosureBody::Named(name())),
            Body(ClosureBody::Passed(Callee::written("map",0..3).unwrap())),
            Capture {by:name(),place:"r".into(),mode:Captured::Reference(How::Mutable)},
            Capture {by:name(),place:"r".into(),mode:Captured::Value(Method::Move)},
            Capture {by:name(),place:"r".into(),mode:Captured::Value(Method::Copy)},
            BorrowMade {by:By::ThisLine,loan:loan(),then:Then::Made,reborrow:false},
            BorrowMade {by:By::ThisLine,loan:loan(),then:Then::Made,reborrow:true},
            BorrowMade {by:By::Holders(crate::NonEmpty::collect([who(),Keeper::of_a_test("q")]).unwrap()),loan:loan(),then:Then::Made,reborrow:false},
            BorrowMade {by:By::Holders(crate::NonEmpty::collect([who(),Keeper::of_a_test("q")]).unwrap()),loan:loan(),then:Then::Made,reborrow:true},
            PartMoved {what:name(),lines:vec![crate::printed(5)]},
            ResultIsTemporary { of:Callee::written("f",0..1).unwrap(), noun:noun() }, Passed { noun:noun(), to:name(), passing:Passing::MutableReference },
            Moves { what:name(), to:To::Into(Callee::written("f",0..1).unwrap()) },
            CopiedTo { what:"i".into(), to:"f".into(), into:true, caller:false },
            Reads { what:name(), discriminant:true },
            ChangesThrough { what:name(), noun:noun(), through:"r".into() },
            BorrowEnds { cause:Ending::Every, loans:loan().into() },
            BorrowEnds { cause:Ending::Sometimes, loans:loan().into() },
            OutOfScope { what:crate::ScopedName::sample(name()) }, ItsDropped { noun:noun().into() }, DroppedIfThere {noun:noun()},
            ItMovedOut { noun:noun(),lines:vec![crate::printed(4),crate::printed(6)] }, NotMut { what:name() },
            Reserved { by:By::Call(Callee::written("push",0..4).unwrap()), loan:Loan::of_a_test("v",How::Mutable) },
            Guard { what:name(),read_only:false }, Guard {what:name(),read_only:true}, RawPointer { what:"p".into(), to:name() },
            Signature { of:"first".into(), result:"r".into(), inputs:["a".into(),"b".into()] },
            UntilDrop { loan:loan(), holder:who(), line:crate::printed(9) },
            Lifetime { what:name(), lifetime:"'a".into() },
        ];
        for rule in [Declaration::Static {copies:true},Declaration::Static {copies:false},
                     Declaration::StaticField {item:name(),copies:true},Declaration::StaticField {item:name(),copies:false},
                     Declaration::StaticMove,Declaration::AlreadyAssigned, Declaration::BehindReference { target:"what r points to".into() },
                     Declaration::ImmutableReference { target:"what r points to".into(), pointee_copy:true },
                     Declaration::ImmutableReference { target:"what r points to".into(), pointee_copy:false },
                     Declaration::ThroughIndex { index:"0".into() },Declaration::HasDrop { noun:crate::TypeName::of(crate::TypeForm::Rust("Tidy".parse().unwrap())) }] {
            data.push(Declared { what:"r".into(), rule });
        }
        for b in [false,true] {
            data.push(Assigning {what:name(),noun:noun(),copies:b,binding:None});
            data.push(NoValue { what:name(), may:b });
            data.push(OldDropped { of:name(), noun:noun(), conditional:b });
            data.push(BorrowEnds { cause:Ending::Last { holders:crate::NonEmpty::collect([who()]).unwrap(), branch:b }, loans:loan().into() });
            data.push(BorrowEnds { cause:Ending::Last { holders:crate::NonEmpty::collect([who(),Keeper::of_a_test("q")]).unwrap(), branch:b }, loans:loan().into() });
            data.push(MovedOut { what:vec!["s.a".into()], lines:vec![crate::printed(5)], may:b, whole:Some(name()), until_new:false });
            for c in [false,true] {
                data.push(MovedOut { what:vec![name()], lines:vec![crate::printed(5)], may:b, whole:None, until_new:c });
                data.push(BorrowMade { by:By::Call(Callee::written("f",0..1).unwrap()), loan:loan(), then:if c { Then::OnlyHere } else { Then::Made }, reborrow:b });
                for how in [How::Shared, How::Mutable] {
                    for indirect in std::iter::once(false).chain((how==How::Mutable).then_some(true)) {
                        data.push(Borrowed {loan:Loan::of_a_test("s",how),by:vec![who()],may:b,indirect,
                            line:c.then(||Deadline::after(crate::printed(1),crate::printed(7)).unwrap())});
                    }
                }
            }
        }
        let mut actual = Vec::new();
        for c in &data {
            let s = c.long();
            assert!(!s.contains(['|','{','}']),"{s}");
            assert!(!s.contains("  "),"{s}");
            actual.push(c.wording(false));
            if c.wording(true)!=c.wording(false) {
                let s=c.fill(true).words();
                assert!(!s.contains(['|','{','}']) && !s.contains("  "),"{s}");
                actual.push(c.wording(true));
            }
        }
        actual.sort();
        assert_eq!(actual,W::ALL);
        assert_eq!(data[1].long(),"x holds an i32");
        assert_eq!(data[2].long(),"r is a mutable reference to s");
        assert!(data.iter().any(|c| c.long() == "Its String moved on L4 or L6, so it owns nothing to drop"));
        assert_eq!(BorrowMade { by:By::Call(Callee::written("fill",0..4).unwrap()), loan:Loan::of_a_test("what v points to",How::Mutable),
             then:Then::OnlyHere, reborrow:true }.long(), "fill reborrows what v points to mutably until it returns");
        assert_eq!(BorrowMade { by:By::Holders(crate::NonEmpty::collect([Keeper::of_a_test("first"),Keeper::of_a_test("last")]).unwrap()),
             loan:Loan::of_a_test("names",How::Mutable), then:Then::Made, reborrow:false }.long(),
             "names is borrowed mutably by first and last");
    }

    #[test]
    fn returns_keep_a_named_destination_for_the_claim_reader() {
        use serde_json::{json,to_value};
        let m=Claim::Moves {what:"v".into(),to:To::Caller};
        let c=Claim::CopiedTo {what:"n".into(),to:"the caller".into(),into:false,caller:true};
        assert_eq!(to_value(m).unwrap(),json!({"Moves":{
            "what":{"text":"v"},"to":{"Caller":{"text":"the caller"}}
        }}));
        assert_eq!(to_value(c).unwrap(),json!({"CopiedTo":{
            "what":{"text":"n"},"to":{"text":"the caller"},"into":false,"to_caller":true
        }}));
    }

    #[test]
    fn place_and_function_destinations_use_into_and_the_caller_takes_to() {
        let x=Name::from("x");
        let y=Name::from("y");
        let a=Claim::Moves {what:x.clone(),to:To::Place(y.clone())};
        let b=Claim::Moves {what:x.clone(),to:To::Caller};
        let c=Claim::CopiedTo {what:x.clone(),to:y,into:false,caller:false};
        let d=Claim::CopiedTo {what:x.clone(),to:"the caller".into(),into:false,caller:true};
        assert_eq!(a.long(),"x moves into y");
        assert_eq!(b.long(),"x moves to the caller");
        assert_eq!(c.long(),"x is copied into y");
        assert_eq!(d.long(),"x is copied to the caller");
        let noun=crate::TypeName::of(crate::TypeForm::Rust("i32".parse().unwrap()));
        let change=Claim::Changes {what:x,noun:noun.clone()};
        assert_eq!(change.long(),"x is assigned an i32");
        let copy=Claim::CallerGetsThis {noun,producer:None};
        assert_eq!(copy.long(),"An i32 is returned to the caller");
        assert_eq!(copy.fill(true).words(),"An i32 may be returned to the caller");
    }

    #[test]
    fn capitalize_the_description_without_changing_the_identifier() {
        let leaves = |what: &str| Claim::OutOfScope { what:crate::ScopedName::sample(what.into()) }.long();
        assert_eq!(leaves("what"), "what goes out of scope");
        assert_eq!(leaves("the"), "the goes out of scope");
        assert_eq!(leaves("what the points to"), "What the points to goes out of scope");
        assert_eq!(leaves("the value inside what"), "The value inside what goes out of scope");
        assert_eq!(Claim::Moves { what: "part of a".into(), to: To::Place("rest".into()) }.long(),
            "Part of a moves into rest");
    }

    #[test]
    fn source_is_opaque_and_one_condition_covers_several_facts() {
        let mut text: Text = vec![Claim::OutOfScope { what:crate::ScopedName::sample("line".into()) }.into(),Claim::ItsDropped { noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap())).into() }.into()];
        for s in &mut text { s.when = Some(Case::Early); }
        assert_eq!(print(&text),"When ? returns early, line goes out of scope; the String it owns is dropped here.");
        let s = Claim::Moves { what:"v[{s}]".into(), to:To::Place("w[{x}]".into()) };
        assert_eq!(s.long(),"v[{s}] moves into w[{x}]");
    }
}
