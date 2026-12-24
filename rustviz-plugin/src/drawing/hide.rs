//! The only list of omissions. A rule can remove an entire entry.
//! It cannot create a new one, change an arrow or change a claim.
use crate::checker::*;
use super::ledger::{Entry,Key,Tip,Appearance,Directed};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Reason { Desugared, Check, Temporary, Unwind }

pub(super) fn hidden(t:&Table,e:&Entry) -> Option<Reason> {
    use Reason::*;
    if let Key::OffGraph(i,_) = e.fact {
        return Some(if t.detached[i].cleanup { Unwind } else { Check });
    }
    let step = &t.steps[e.at];
    if let Key::Access(i) = e.fact {
        if step.check() || matches!(t.operand(i).op,Operation::Mention|Operation::Check) {
            return Some(Check);
        }
        if t.operand(i).op==Operation::Borrow {
            if let Some(id)=step.loan {
                if t.internal_guard(id) {return Some(Check);}
                if t.expansions.reads.contains_key(&id) {return Some(Temporary);}
            }
        }
    }
    if let Key::End(i)=e.fact {
        let r=&t.relations.ends[i];
        if t.internal_guard(r.loan) {return Some(Check);}
        if t.passing(r.loan) || t.expansions.reads.contains_key(&r.loan) {return Some(Temporary);}
        if !t.limits.ends[i].visible {return Some(Desugared);}
    }
    if let Key::Saved(i) = e.fact {
        if t.saved[i].origin!=SavedOrigin::Local { return Some(Check); }
    }
    // A call may first write to scratch storage. Its arrival at
    // the end of the route belongs to that end, not the scratch slot.
    let mut place=e.slot;
    for r in &e.facts {
        if let Appearance::Transfer(_,_,p @ rustviz_words::Passage::Result {..})=r.appearance() {
            match *p.ends().1 {
                Tip::Column(s,_) => place=s,
                Tip::Caller => return None,
                Tip::Call(_)|Tip::Expression => {}
            }
        }
    }
    storage(t,place,e.at)
}

fn storage(t:&Table,place:Slot,n:Point) -> Option<Reason> {
    use Reason::*;
    let v=&t.vars[place];
    if v.temporary() {
        if t.source.implicit(n,&t.vars[v.root()]) {
            return Some(Desugared);
        }
        if t.temporaries.hidden(v) { return Some(Temporary); }
    }
    None
}

/// A passage has its own two marks. The omission belongs to the
/// transfer only if its terminal storage itself is hidden. Intermediate
/// operands never decide visibility (the source's reborrow survives).
pub(super) fn arrow(t:&Table,p:&rustviz_words::Passage<Tip>) -> Option<Reason> {
    let (from,to)=p.ends();
    [from,to].into_iter().find_map(|tip|match *tip {
        Tip::Column(s,n)=>storage(t,s,n),
        Tip::Call(_)|Tip::Expression|Tip::Caller=>None,
    })
}

#[derive(Clone,Debug,Default,Serialize)]
pub(crate) struct Counts {
    pub by: BTreeMap<Reason,usize>,
    pub examples: BTreeMap<Reason,Key>,
}
impl Counts {
    pub fn total(&self) -> usize { self.by.values().sum() }
}

#[derive(Default,Serialize)]
pub(crate) struct Hidden {
    pub counts: Counts,
    pub entries: Vec<(Reason,Entry)>,
    pub arrows: Vec<(Reason,Directed)>,
}
impl Hidden {
    pub(super) fn put(&mut self,reason:Reason,e:Entry) {
        *self.counts.by.entry(reason).or_default()+=1;
        self.counts.examples.entry(reason).or_insert(e.fact);
        self.entries.push((reason,e));
    }
}

/// The mark keeps the operation for the drawing and its witnesses.
/// These two consequences have no unqualified wording on other ways.
pub(super) fn explanation(r:&super::ledger::Reason)->bool {
    use rustviz_words::{Destruction,Event,Fact,Frequency};
    !matches!(&r.data,Fact::Event {may:true,what:
        Event::UntilDrop{..} |
        Event::Destruction(Destruction::Old {frequency:Frequency::Conditional,..}),..})
}
