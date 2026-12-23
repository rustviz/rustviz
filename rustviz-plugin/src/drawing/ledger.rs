//! The list before layout. Every operand, including a second occurrence
//! of the same place, has its own key. A link carries both endpoints and
//! all the reasons for its caption before any entries can be hidden.
use crate::checker::*;
use rustviz_words::{Claim, Text, Sentence};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Fact {
    Entry(Slot),
    Header(Slot),
    Line(Slot,Way),
    Access(Input),
    OffGraph(usize,usize),
    Issue(usize),
    End(usize),
    Drop(Point),
    Saved(usize),
    Scope(Point,Slot),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Reason {
    pub fact: Fact,
    pub at: Point,
    pub way: Option<Way>,
    pub arms: Vec<usize>,
    pub row: usize,
    pub text: Text,
}
impl Reason {
    pub fn new(t:&Table, fact:Fact, at:Point, way:Option<Way>) -> Self {
        let site = &t.source.sites[at];
        let arms = way.map_or(&site.arms,|w| &t.source.edges[w]).clone();
        Self { fact, at, way, arms, row:site.row, text:vec![] }
    }
    pub fn say(&mut self, t:&Table, claim:Claim) {
        self.text.push(Sentence { when:t.source.case(&self.arms,self.row), claim });
    }
    pub fn with(mut self,t:&Table,claim:Claim) -> Self { self.say(t,claim); self }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Tip {
    /// A particular endpoint of the same transfer.
    Column(Slot,Point),
    Call(Point),
    Caller,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum What { Move, Copy, Lend { mutable:bool }, Back { mutable:bool } }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Link {
    pub from: Tip,
    pub to: Tip,
    pub what: What,
    pub why: Reason,
    pub via: Vec<Input>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Pin {
    pub slot: Slot,
    pub tag: &'static str,
    pub why: Reason,
}

#[derive(Debug, Serialize)]
pub(crate) struct Entry {
    pub fact: Fact,
    pub slot: Slot,
    pub at: Point,
    pub pins: Vec<Pin>,
    pub link: Option<Link>,
    /// The same decision may also account for another row of the
    /// inventory, e.g. a Drop operand and its post-elaboration result.
    pub includes: Vec<Fact>,
    pub hidden: Option<super::hide::Reason>,
}

impl Entry {
    pub fn new(fact:Fact, at:Point, slot:Slot) -> Self {
        Self { fact, slot, at, pins:vec![], link:None, includes:vec![], hidden:None }
    }
    pub fn reason(&self,t:&Table) -> Reason { Reason::new(t,self.fact,self.at,None) }
    pub fn pin(&mut self,slot:Slot,tag:&'static str,why:Reason) {
        assert!(!why.text.is_empty(),"missing reason for {:?}",self.fact);
        self.pins.push(Pin { slot,tag,why });
    }
    pub fn dot(&mut self,t:&Table,tag:&'static str,claim:Claim) {
        self.pin(self.slot,tag,self.reason(t).with(t,claim));
    }
}

#[derive(Debug,Default,Serialize)]
pub(crate) struct Ledger {
    pub entries:Vec<Entry>,
}
impl Ledger {
    /// Independently enumerate the input rows. In particular, two copies
    /// at one point must not stand in for a missing third operand.
    pub fn check(&self,t:&Table) {
        use Fact::*;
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
        expected.extend((0..t.saved.len()).map(Saved));
        let mut actual = Vec::new();
        for entry in &self.entries {
            if !matches!(entry.fact,Entry(_)|Scope(..)) { actual.push(entry.fact); }
            actual.extend_from_slice(&entry.includes);
            if let Some(link) = &entry.link {
                assert_eq!(link.why.fact,entry.fact);
                assert!(!link.why.text.is_empty());
                if let Access(i) = entry.fact {
                    assert_eq!(link.via,t.routes.paths[&i].via);
                    assert_eq!(t.operand(i).slot,entry.slot);
                }
            }
        }
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(expected,actual,"incomplete ledger for {}",t.name);
    }
}
