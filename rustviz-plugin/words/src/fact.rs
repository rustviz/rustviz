//! Public input of the words layer. An anchor A is opaque to this crate.
//! For the drawing it is the exact place and instruction, call or caller
//! that the arrow touches. Words and arrow thus use the same two ends.
use super::{TypeName,Row,Deadline,By,Case,Declaration,How,Keeper,Loan,Name,Then,To};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct NonEmpty<T>(Vec<T>);
impl<T> NonEmpty<T> {
    pub fn one(item:T) -> Self { Self(vec![item]) }
    pub fn collect(values: impl IntoIterator<Item=T>) -> Option<Self> {
        let mut items=values.into_iter();
        let mut result=Self::one(items.next()?);
        result.0.extend(items);
        Some(result)
    }
    pub fn as_slice(&self) -> &[T] { &self.0 }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Stretch {
    Here(State),
    Elsewhere,
    /// Geometry within an expression. There is no position here for
    /// the reader to insert a statement and test a restriction.
    Inside { above:usize,below:usize },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum State {
    Held { what:Name, owns:bool, noun:TypeName },
    Reference { what:Name, how:How, to:Name },
    Carrier { what:Keeper, noun:TypeName, borrows:NonEmpty<Loan> },
    Empty { what:Name, may:bool },
    Moved { what:NonEmpty<Name>, lines:NonEmpty<Row>, may:bool, whole:Option<Name>, until_new:bool },
    Lent(Lending),
    Reserved { by:By, loan:Loan },
    Guard { what:Name },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lending {
    pub loan:Loan,
    pub by:NonEmpty<Keeper>,
    pub may:bool,
    pub line:Option<Deadline>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Located<A,T> { pub at:A, pub value:T }
impl<A,T> Located<A,T> {
    pub fn new(at:A,value:T) -> Self {Self {at,value}}
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Method { Move, Copy }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Receipt {
    Into { what:Name, noun:TypeName },
    Caller { noun:TypeName },
    Temporary { of:super::Callee, noun:TypeName },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Duration {
    Borrow { then:Then, reborrow:bool },
    Reserved,
}

/// A motion has a place at each end even if the hide list removes
/// an intermediate column. One variant for each kind of transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Passage<A> {
    Give { from:Located<A,Name>, to:Located<A,To>, method:Method },
    Lend { from:Located<A,Loan>, to:Located<A,By>, duration:Duration },
    Back { from:Located<A,Option<Keeper>>, to:Located<A,Loan>, branch:bool },
    Parameter { from:A, to:Located<A,Name>, noun:TypeName },
    Result { from:A, to:Located<A,Receipt>, method:Method },
}
impl<A> Passage<A> {
    pub fn ends(&self) -> (&A,&A) {
        match self {
            Self::Give { from,to,.. } => (&from.at,&to.at),
            Self::Lend { from,to,.. } => (&from.at,&to.at),
            Self::Back { from,to,.. } => (&from.at,&to.at),
            Self::Parameter { from,to,.. } => (from,&to.at),
            Self::Result { from,to,.. } => (from,&to.at),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Frequency { Always, Conditional }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Destruction {
    Old { of:Name, frequency:Frequency },
    /// A member with its own timeline is destroyed at its owner's
    /// scope boundary. It has no scope of its own.
    Part { of:Name, noun:TypeName, frequency:Frequency },
}

/// The subject of a scope is always a whole binding or temporary.
/// The original local is mandatory even if it has no written name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ScopedName(Name);

impl ScopedName {
    pub fn local(name:Name)->Option<Self> {
        name.place.as_ref()?.projection.is_empty().then_some(Self(name))
    }
    pub fn name(&self)->&Name {&self.0}

    #[cfg(test)]
    pub(crate) fn sample(name:Name)->Self {
        Self::local(Name {place:Some(super::Place {local:1,projection:vec![]}),..name}).unwrap()
    }
}

/// A consequence belongs to the scope end that justifies it. Its
/// condition and certainty can only come from that same event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ScopeDrop {
    None,
    Dropped { noun:TypeName },
    IfPresent,
    Moved { lines:NonEmpty<Row> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Event<A> {
    Transfer(Passage<A>),
    Store(Receipt),
    Inspect { what:Name, discriminant:bool },
    Change { what:Name, through:Option<Name> },
    /// No named holder to give this loan back.
    End { last:Option<Keeper>, loan:Loan, branch:bool },
    Leaves { what:ScopedName, then:ScopeDrop },
    Destruction(Destruction),
    Address { pointer:Name, target:Name },
    UntilDrop { loan:Loan, holder:Keeper, line:Row },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Binding {
    Fixed,
    Mutable { used: Option<bool> },
}

/// The declaration behind a name belongs to its type explanation.
/// Fields have a type, but no declaration of their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Rule {
    PassingMutable {what:Name,binding:Option<Binding>},
    Assigning { what:Name, noun:TypeName, copies:bool, binding:Option<Binding> },
    Immutable { what:Name },
    Declaration { what:Name, rule:Declaration },
    Signature { of:String, result:Name, inputs:[Name;2] },
    Lifetime { what:Name, lifetime:String },
}

/// An event may be absent on some ways through its row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Fact<A> {
    Event { what:Event<A>, when:Option<Case>, may:bool },
    State(Stretch),
    Rule(Rule),
}
