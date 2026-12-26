//! Public input of the words layer. An anchor A is opaque to this crate.
//! A transfer ties the action described to the places it visits.
//! An arrow can pass over storage with no column of its own.
use super::{TypeName,Row,Deadline,By,Case,Declaration,How,Keeper,Loan,Name,Then,To};
use serde::Serialize;

/// What the reader can point to. A choice of paths has no page row.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub enum ForkKind { OrPattern, Guard, LetElse, And, Or, Question, For, While, Match, If, Loop, Macro }

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub struct Fork {
    pub kind:ForkKind,
    pub source:[u32;2],
    pub at:usize,
    pub along:[usize;2],
    /// At a loop header, the ways are entry and back edge. At a
    /// conditional they are the two arms of the same terminator.
    pub entering:bool,
    /// The operand occurs only on a path that cannot return to
    /// the ordinary continuation, such as a panic's arguments.
    pub failure_only:bool,
}


/// A possible event or state carries the two distinct checker
/// paths that justify qualifying it. The wire claim stays boolean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Certainty {
    #[default]
    Certain,
    Possible(Fork),
}
impl Certainty {
    pub fn possible(self)->bool {matches!(self, Self::Possible(_))}
    pub fn witness(self)->Option<Fork> {
        match self { Self::Certain=>None, Self::Possible(f)=>Some(f) }
    }
}
impl Serialize for Certainty {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        s.serialize_bool(self.possible())
    }
}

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

/// Parts with precisely the same set of originating rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MovedParts {
    pub what:NonEmpty<Name>,
    pub lines:NonEmpty<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum State {
    Held { what:Name, owns:bool, noun:TypeName },
    Reference { what:Name, how:How, to:Name },
    Carrier { what:Keeper, owns:bool, noun:TypeName, borrows:NonEmpty<Loan> },
    Empty { what:Name, may:Certainty },
    Moved {
        #[serde(flatten)] first:MovedParts,
        #[serde(skip_serializing_if="Vec::is_empty")] also:Vec<MovedParts>,
        may:Certainty, whole:Option<Name>, until_new:bool,
    },
    Lent(Lending),
    Reserved { by:By, loan:Loan },
    Guard { what:Name, read_only:bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lending {
    pub loan:Loan,
    pub by:NonEmpty<Keeper>,
    pub may:Certainty,
    pub line:Option<Deadline>,
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub indirect:bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Located<A,T> { pub at:A, pub value:T }
impl<A,T> Located<A,T> {
    pub fn new(at:A,value:T) -> Self {Self {at,value}}
}
/// The delivered value and the operation at which it arrives form
/// one fact. A selection takes a part of a prior value at its own
/// instruction. Its arrow can still start at the original call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Delivered<A,T> {
    pub receiver:A,
    pub value:T,
    #[serde(skip_serializing_if="Option::is_none")]
    pub selected:Option<A>,
}

/// The arrowhead may be on a later named column, for example when
/// the value goes into a tuple and a pattern later takes that tuple.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Arrival<A,T> {
    pub at:A,
    #[serde(flatten)]
    pub delivered:Delivered<A,T>,
}
impl<A,T> Arrival<A,T> {
    pub fn new(at:A,value:T)->Self where A:Clone {
        Self::via(at.clone(),at,value)
    }
    pub fn via(at:A,receiver:A,value:T)->Self {
        Self {at,delivered:Delivered {receiver,value,selected:None}}
    }
    pub fn selected(mut self,operand:A)->Self {
        self.delivered.selected=Some(operand);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Method { Move, Copy }

/// The caller can reborrow a mutable reference when passing it
/// to this parameter. A non-Copy parameter alone is not a proof
/// that its argument was moved.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub enum Passing { Copy, Move, MutableReference }

#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
pub enum Assignment {
    Value,
    Produced(super::Callee),
    Copied(super::Callee),
    Reference { how:How, lenders:NonEmpty<Name> },
    StringLiteral,
}

#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
pub enum ClosureBody { Anonymous, Named(Name), Passed(super::Callee) }

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub enum Captured { Reference(How), Value(Method) }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Receipt {
    Moved { from:Name, what:Name },
    Copied { from:Name, what:Name },
    Borrow { by:By, loan:Loan, reborrow:bool },
    Into { what:Name, noun:TypeName, supply:Assignment },
    Caller { noun:TypeName, producer:Option<super::Callee> },
    Temporary { of:super::Callee, noun:TypeName },
}

impl Receipt {
    /// A component goes to the aggregate on the arrow. Its
    /// enclosing value has a separate receipt at the binding.
    pub fn is_component(&self) -> bool {
        matches!(self,
            Self::Into {what,supply:Assignment::Produced(_) | Assignment::Copied(_),..}
            | Self::Copied {what,..} | Self::Moved {what,..} if what.place.is_none())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Duration {
    Borrow {
        then:Then,
        reborrow:bool,
        /// A mutable borrow can supply a second, shared one.
        #[serde(skip_serializing_if="Option::is_none")]
        shared:Option<Loan>,
    },
    Reserved,
}

/// What is true where a loan ends on a row, over all its ways through
/// the row. Holders are named only if every live carrier is traced to
/// those names on all ways through the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndCause {
    Every,
    Last { holders: NonEmpty<Keeper>, branch: bool },
    /// Another way keeps this loan or reaches the release without
    /// it. The choice between the two is only for the checks.
    Sometimes(Option<Fork>),
}
impl Serialize for EndCause {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            last: Option<&'a Keeper>,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            holders: &'a [Keeper],
            branch: bool,
        }
        match self {
            Self::Every | Self::Sometimes(_) => Wire { last: None, holders: &[], branch: false },
            Self::Last { holders, branch } => match holders.as_slice() {
                [one] => Wire { last: Some(one), holders: &[], branch: *branch },
                many => Wire { last: None, holders: many, branch: *branch },
            },
        }.serialize(s)
    }
}

/// A motion has a place at each end even if the hide list removes
/// an intermediate column. One variant for each kind of transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Passage<A> {
    Give { from:Located<A,Name>, to:Arrival<A,To>, method:Method },
    Lend {
        from:Located<A,Loan>,
        to:Arrival<A,By>,
        /// Additional arrow destinations belonging to the same loan.
        #[serde(skip)]
        also:Vec<A>,
        duration:Duration,
    },
    /// The cause is known only on a row, with all its ways.
    Back { from:Located<A,Option<EndCause>>, to:Located<A,Loan> },
    Parameter { from:A, to:Located<A,Name>, noun:TypeName, passing:Passing },
    Result { from:A, to:Arrival<A,Receipt>, method:Method },
}
impl<A> Passage<A> {
    /// Endpoints of the action the sentence describes, before
    /// following on to any column used only to place the arrow.
    pub fn delivery(&self) -> Option<(&A,&A)> {
        match self {
            Self::Give {from,to,..}=>Some((&from.at,&to.delivered.receiver)),
            Self::Lend {from,to,..}=>Some((&from.at,&to.delivered.receiver)),
            Self::Result {from,to,..}=>Some((to.delivered.selected.as_ref().unwrap_or(from),&to.delivered.receiver)),
            Self::Back {..}|Self::Parameter {..}=>None,
        }
    }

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frequency { Always, Conditional(Fork) }

impl Serialize for Frequency {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        s.serialize_str(match self { Self::Always=>"Always",Self::Conditional(_)=>"Conditional" })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Destruction {
    Old { of:Name, noun:TypeName, frequency:Frequency },
    /// A member is destroyed at its owner's scope boundary. On the
    /// owner's timeline the field can be named explicitly.
    Part {
        of:Name, noun:TypeName, frequency:Frequency,
        #[serde(skip_serializing_if="std::ops::Not::not")]
        named:bool,
    },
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

/// A single surviving value can have a different type on each
/// alternative. This slot accepts only a nonempty set of Rust types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropTypes(pub NonEmpty<TypeName>);

impl From<TypeName> for DropTypes {
    fn from(t:TypeName)->Self {Self(NonEmpty::one(t))}
}
impl Serialize for DropTypes {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        s.serialize_str(&self.label())
    }
}

/// A consequence belongs to the scope end that justifies it. Its
/// condition and certainty can only come from that same event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeDrop {
    None,
    Dropped { noun:DropTypes },
    IfPresent(Fork),
    Moved { lines:NonEmpty<Row> },
    /// No drop on this way. At least one of the moves consumed
    /// a component rather than its owner. Keep its evidence for a
    /// possible join with a path that does drop the whole.
    Partial { lines:NonEmpty<Row> },
}
impl Serialize for ScopeDrop {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        #[derive(Serialize)]
        enum Effect<'a> {None,Dropped{noun:&'a DropTypes},IfPresent,Moved{lines:&'a NonEmpty<Row>},Partial{lines:&'a NonEmpty<Row>}}
        match self {
            Self::None=>Effect::None,
            Self::IfPresent(_)=>Effect::IfPresent,
            Self::Dropped{noun}=>Effect::Dropped{noun},
            Self::Moved{lines}=>Effect::Moved{lines},
            Self::Partial{lines}=>Effect::Partial{lines},
        }.serialize(s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Event<A> {
    Transfer(Passage<A>),
    Store(Receipt),
    Inspect { what:Name, discriminant:bool },
    Change { what:Name, noun:TypeName, through:Option<Name> },
    /// No named holder to give this loan back.
    End { #[serde(flatten)] cause:Option<EndCause>, loan:Loan },
    Leaves { what:ScopedName, part:Option<Name>, noun:TypeName, then:ScopeDrop },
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
    Body(ClosureBody),
    Capture { by:Name, place:Name, mode:Captured },
    PassingMutable {what:Name,binding:Option<Binding>},
    Assigning { what:Name, noun:TypeName, copies:bool, binding:Option<Binding> },
    Immutable { what:Name },
    Declaration { what:Name, rule:Declaration },
    Signature { of:String, result:Name, inputs:[Name;2] },
    Lifetime { what:Name, lifetime:String },
}

/// An implicit event can be absent on some ways through the evaluation.
/// The end of a loan carries its own answer in its cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact<A> {
    Event { what:Event<A>, when:Option<Case>, may:Certainty },
    State(Stretch),
    Rule(Rule),
}

impl<A:Serialize> Serialize for Fact<A> {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        #[derive(Serialize)]
        enum Wire<'a,A> {
            Event { what:&'a Event<A>, when:&'a Option<Case>, may:bool },
            State(&'a Stretch),
            Rule(&'a Rule),
        }
        match self {
            Self::Event {what,when,..}=>Wire::Event {what,when,may:self.possible()},
            Self::State(x)=>Wire::State(x),
            Self::Rule(x)=>Wire::Rule(x),
        }.serialize(s)
    }
}

/// Event occurrence and disposition of the value are independent.
/// The same dot can have one witness for each.
impl<A> Fact<A> {
    pub fn ending(&self)->Option<&EndCause> {
        match self {
            Self::Event{what:Event::End{cause,..}|Event::Transfer(Passage::Back{from:Located{value:cause,..},..}),..}=>cause.as_ref(),
            _=>None,
        }
    }

    pub fn possible(&self)->bool {
        match self {
            Self::Event{may,..}=>may.possible() || matches!(self.ending(),Some(EndCause::Sometimes(_))),
            _=>false,
        }
    }

    pub fn forks(&self)->impl Iterator<Item=Fork> {
        let timing=match self {
            Self::Event{may,..}=>match self.ending() {
                Some(EndCause::Sometimes(fork))=>*fork,
                _=>may.witness(),
            },
            Self::State(Stretch::Here(
                State::Empty{may,..}|State::Moved{may,..}|State::Lent(Lending{may,..})
            ))=>may.witness(),
            _=>None,
        };
        let effect=match self {
            Self::Event{what:Event::Leaves{then:ScopeDrop::IfPresent(f),..}|
                Event::Destruction(Destruction::Old{frequency:Frequency::Conditional(f),..}|
                                   Destruction::Part{frequency:Frequency::Conditional(f),..}),..}=>Some(*f),
            _=>None,
        };
        timing.into_iter().chain(effect)
    }
}
