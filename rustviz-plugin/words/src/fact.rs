//! Public input of the words layer. An anchor A is opaque to this crate.
//! For the drawing it is the exact place and instruction, call or caller
//! that the arrow touches. Words and arrow thus use the same two ends.
use super::{By,Case,Declaration,How,Keeper,Loan,Name,Then,To};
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
    Held { what:Name, owns:bool, noun:String },
    Reference { what:Name, how:How, to:Name },
    Carrier { what:Keeper, noun:String, borrows:NonEmpty<Loan> },
    Empty { what:Name, may:bool },
    Moved { what:NonEmpty<Name>, lines:NonEmpty<usize>, may:bool, whole:Option<Name>, until_new:bool },
    Lent(Lending),
    Reserved { by:By, loan:Loan },
    Guard { what:Name },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lending {
    pub loan:Loan,
    pub by:NonEmpty<Keeper>,
    pub may:bool,
    pub line:Option<usize>,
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
    Into { what:Name, noun:String },
    Caller { noun:String },
    Temporary { of:String, noun:String },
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
    Parameter { from:A, to:Located<A,Name>, noun:String },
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
    Dropped { noun:String },
    IfPresent,
    Moved { lines:NonEmpty<usize> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Event<A> {
    Transfer(Passage<A>),
    Store(Receipt),
    Inspect { what:Name, discriminant:bool },
    Change { what:Name, through:Option<Name> },
    /// No named holder to give this loan back.
    End { last:Option<Keeper>, loan:Loan, branch:bool },
    Leaves { what:Name },
    Destruction(Destruction),
    Address { pointer:Name, target:Name },
    Guard { what:Name },
    UntilDrop { loan:Loan, holder:Keeper, line:usize },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Binding {
    Fixed,
    Mutable { used: Option<bool> },
}

/// The declaration behind a name belongs to its type explanation.
/// Fields have a type, but no declaration of their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Rule {
    PassingMutable {what:Name,binding:Option<Binding>},
    Assigning { what:Name, noun:String, copies:bool, binding:Option<Binding> },
    Immutable { what:Name },
    Declaration { what:Name, rule:Declaration },
    Signature { of:String, result:Name, inputs:[Name;2] },
    Lifetime { what:Name, lifetime:String },
}

/// Conditions apply to events alone. A lane's position already selects
/// the arm of a stretch, even where two arms occupy the same row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Fact<A> {
    Event { what:Event<A>, when:Option<Case> },
    State(Stretch),
    /// A change in the incident lines. It has no statement gap of its own.
    Junction { incoming:usize, outgoing:usize },
    Rule(Rule),
}
