//! A row of evidence has a key and typed facts. There is no slot for a
//! caption or an optional arrow. The same fact supplies both the marks
//! and their explanation.
use crate::checker::*;
use rustviz_words::{Event, Fact, How, Method, Passage, Stretch};
use serde::Serialize;
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Key {
    Strand {slot:Slot,above:usize,below:usize},
    Entry(Slot), Header(Slot), Line(Slot,At), Access(Input),
    OffGraph(usize,usize), Issue(usize), End(usize), Drop(Point), Cleanup(usize),
    Saved(usize), Scope(Point,Slot), Junction {slot:Slot,node:usize,change:Change},
}

/// Changes of a line are also visible events, even with no MIR
/// operand on the row. Each has a witness in the incident pieces.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) enum Change { Fork, Join, Start, End, State }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Tip {
    Column(Slot,Point),
    Call(Point),
    Expression,
    Caller,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum What { Move, Copy, Lend { mutable:bool }, Back { mutable:bool } }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Evidence {
    pub fact: Key,
    pub at: Point,
    pub way: Option<Way>,
    pub arms: Vec<usize>,
    pub row: usize,
}
impl Evidence {
    pub fn new(t:&Table, fact:Key, at:Point, way:Option<Way>) -> Self {
        let (row,arms)=t.source.event(at,way);
        Self {fact,at,way,arms,row}
    }
    pub fn crossing(t:&Table,fact:Key,way:Way) -> Self {
        Self {row:t.source.entrance(&t.graph,way),
              ..Self::new(t,fact,t.graph.edges[way].to,Some(way))}
    }
    pub fn event(mut self,t:&Table,what:Event<Tip>) -> Reason {
        // The point of the call identifies the result. The occurrence
        // of its receipt belongs to the binding that receives it.
        if let Event::Transfer(Passage::Result {to,..})=&what {
            if let Tip::Column(_,at)=to.at {
                t.source.receipt(&mut self.arms,at);
            }
        }
        let when=t.source.case(&self.arms,self.row);
        Reason { site:self,data:Fact::Event {what,when} }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Reason {
    #[serde(flatten)] pub site:Evidence,
    pub data:Fact<Tip>,
}
impl std::ops::Deref for Reason {
    type Target=Evidence;
    fn deref(&self)->&Evidence {&self.site}
}

/// The one table of appearances. A new fact or transfer kind requires a
/// choice here. For a transfer, the arrow is the very same passage as
/// the one whose two ends are used for the dots.
pub(super) enum Appearance<'a> {
    Dot(&'static str),
    Transfer(&'static str, What, &'a Passage<Tip>),
    Rule,
    Line,
}
impl Reason {
    /// Only the occurrence knows which jump led down a shared exit
    /// and which row the contraction left for this event.
    pub(super) fn placed(mut self,t:&Table,row:usize,jump:Option<Point>) -> Self {
        if let Fact::Event {when,..}=&mut self.data {
            *when=t.source.occurrence(&mut self.site.arms,row,self.site.row,jump);
        }
        self
    }

    pub fn appearance(&self) -> Appearance<'_> {
        use rustviz_words::{Destruction,Frequency,State};
        use Appearance::*;
        match &self.data {
            Fact::Rule(_) => Rule,
            Fact::State(Stretch::Here(State::Empty { .. })) if matches!(self.fact,Key::Access(_)) => Dot("declare"),
            Fact::State(_) if matches!(self.fact,Key::Entry(_)) => Dot("param"),
            Fact::Junction {..} => Dot("change"),
            Fact::State(_) => Line,
            Fact::Event {what,..} => match what {
                Event::Transfer(p) => match p {
                    Passage::Give {method:Method::Move,..} => Transfer("move",What::Move,p),
                    Passage::Give {method:Method::Copy,..} => Transfer("copy",What::Copy,p),
                    Passage::Lend {from,..} => Transfer("lend",What::Lend {mutable:from.value.how()==How::Mutable},p),
                    Passage::Back {to,..} => Transfer("back",What::Back {mutable:to.value.how()==How::Mutable},p),
                    Passage::Parameter {..} => Transfer("param",What::Move,p),
                    Passage::Result {method:Method::Move,..} => Transfer("init",What::Move,p),
                    Passage::Result {method:Method::Copy,..} => Transfer("init",What::Copy,p),
                },
                Event::Store(_) => Dot("init"),
                Event::Inspect {..} => Dot("test"),
                Event::Change {..} => Dot("change"),
                Event::End {..} => Dot("back"),
                Event::Leaves {..} => Dot("scope"),
                Event::Destruction(d) => Dot(match d {
                    Destruction::Old {frequency:Frequency::Always,..} => "old",
                    Destruction::Old {frequency:Frequency::Conditional,..} => "old-if",
                    Destruction::Dropped {..} => "drop",
                    Destruction::IfPresent => "drop-if",
                    Destruction::Moved {..} => "never",
                }),
                Event::Address {..} => Dot("raw"),
                Event::Guard {..} => Dot("guard"),
                Event::UntilDrop {..} => Dot("lend"),
            },
        }
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Pin<'a> {
    pub slot:Slot,
    pub at:Point,
    pub tag:&'static str,
    pub why:&'a Reason,
}

#[derive(Debug, Serialize)]
pub(crate) struct Entry {
    pub fact: Key,
    pub slot: Slot,
    pub at: Point,
    pub facts: Vec<Reason>,
    pub includes: Vec<Key>,
}

impl Entry {
    pub fn new(fact:Key, at:Point, slot:Slot) -> Self {
        Self { fact, slot, at, facts:vec![], includes:vec![] }
    }
    pub fn site(&self,t:&Table) -> Evidence { Evidence::new(t,self.fact,self.at,None) }
    pub fn event(&mut self,t:&Table,what:Event<Tip>) {self.facts.push(self.site(t).event(t,what));}
    pub fn state(&mut self,site:Evidence,s:rustviz_words::State) {
        self.facts.push(Reason {site,data:Fact::State(Stretch::Here(s))});
    }
    fn pins(&self,back:bool) -> impl Iterator<Item=Pin<'_>> {
        self.facts.iter().flat_map(move |why| {
            let pin=|slot,at,tag|Some(Pin {slot,at,tag,why});
            match why.appearance() {
                Appearance::Dot(tag) => [pin(self.slot,why.at,tag),None],
                Appearance::Transfer(tag,_,p) => match p {
                    Passage::Back {..} => {
                        let (a,b)=p.ends();
                        let named=|tip:&Tip,kind| match tip {
                            Tip::Column(s,n) => pin(*s,*n,kind),
                            Tip::Caller|Tip::Expression|Tip::Call(_) => None,
                        };
                        [named(b,tag),if back {named(a,"gives")}else{None}]
                    }
                    Passage::Parameter {..}|Passage::Result {..} => match *p.ends().1 {
                        Tip::Column(s,n) => [pin(s,n,tag),None],
                        Tip::Call(_)|Tip::Expression|Tip::Caller => [None,None],
                    },
                    Passage::Give {..}|Passage::Lend {..} => [pin(self.slot,why.at,tag),None],
                },
                Appearance::Rule|Appearance::Line => [None,None],
            }
        }).flatten()
    }
}

pub(crate) enum Complete {}
pub(crate) enum Checked {}
pub(crate) enum Visible {}

/// The request for an arrow is separate from the event on the column.
/// A passage into a one-use temporary still happens to the lender.
#[derive(Clone,Debug,Serialize)]
pub(crate) struct Directed {
    pub site: Evidence,
    pub when: Option<rustviz_words::Case>,
    pub transfer: Passage<Tip>,
    pub what: What,
}
impl Directed {
    pub fn reason(&self) -> Reason {
        let what=Event::Transfer(self.transfer.clone());
        Reason {site:self.site.clone(),data:Fact::Event {what,when:self.when.clone()}}
    }
}
impl Entry {
    fn arrows(&self) -> impl Iterator<Item=Directed> + '_ {
        self.facts.iter().filter_map(|r| {
            if let (Appearance::Transfer(_,what,p),Fact::Event {when,..})=(r.appearance(),&r.data) {
                Some(Directed {site:r.site.clone(),when:when.clone(),transfer:p.clone(),what})
            } else {None}
        })
    }
}

#[derive(Debug,Serialize)]
pub(crate) struct Ledger<Phase> {
    pub entries:Vec<Entry>,
    pub arrows:Vec<Directed>,
    #[serde(skip)] phase:PhantomData<Phase>,
}
impl Ledger<Complete> {
    pub fn new(entries:Vec<Entry>) -> Self {Self {entries,arrows:vec![],phase:PhantomData}}
    /// Independently enumerate the input rows. Two copies at one point
    /// must not stand in for a missing third operand.
    pub fn check(self,t:&Table) -> Ledger<Checked> {
        use Key::*;
        let mut expected = Vec::new();
        for (n,step) in t.steps.iter().enumerate() {
            for index in 0..step.uses.len() { expected.push(Access(Input { at:n,index })); }
        }
        for (d,detached) in t.detached.iter().enumerate() {
            for i in 0..detached.step.uses.len() { expected.push(OffGraph(d,i)); }
        }
        expected.extend(t.borrows.iter().map(|l| Issue(l.id)));
        expected.extend((0..t.relations.ends.len()).map(End));
        expected.extend(t.destruction.keys().copied().map(Drop));
        expected.extend((0..t.cleanup.len()).map(Cleanup));
        expected.extend((0..t.saved.len()).map(Saved));
        let mut actual = Vec::new();
        for entry in &self.entries {
            if !matches!(entry.fact,Entry(_)|Scope(..)) { actual.push(entry.fact); }
            actual.extend_from_slice(&entry.includes);
            for r in &entry.facts {
                assert_eq!(r.fact,entry.fact);
                if let Access(input)=r.fact {assert_eq!(entry.slot,t.operand(input).slot);}
            }
        }
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(expected,actual,"incomplete ledger for {}",t.name);
        let arrows=self.entries.iter().flat_map(|e|e.arrows()).collect();
        Ledger {entries:self.entries,arrows,phase:PhantomData}
    }
}
impl Ledger<Checked> {
    pub(super) fn split(self,t:&Table) -> (Ledger<Visible>,super::hide::Hidden) {
        let mut hidden=super::hide::Hidden::default();
        let mut entries=vec![];
        for entry in self.entries {
            if let Some(reason)=super::hide::hidden(t,&entry) {hidden.put(reason,entry);}
            else {entries.push(entry);}
        }
        let omitted=hidden.entries.iter().map(|(reason,e)|(e.fact,*reason)).collect::<std::collections::BTreeMap<_,_>>();
        let mut arrows=vec![];
        for arrow in self.arrows {
            let cause=omitted.get(&arrow.site.fact).copied()
                .or_else(||super::hide::arrow(t,&arrow.transfer));
            if let Some(reason)=cause {hidden.arrows.push((reason,arrow));}
            else {arrows.push(arrow);}
        }
        (Ledger {entries,arrows,phase:PhantomData},hidden)
    }
}

impl Ledger<Visible> {
    /// The release is an event on the lender. Its opposite endpoint
    /// only has a dot when the return arrow itself is visible.
    pub fn pins(&self)->impl Iterator<Item=Pin<'_>> {
        let backs=self.arrows.iter().filter(|a|matches!(a.what,What::Back {..}))
            .map(|a|a.site.fact).collect::<std::collections::BTreeSet<_>>();
        self.entries.iter().flat_map(move |e| e.pins(backs.contains(&e.fact)))
    }
}
