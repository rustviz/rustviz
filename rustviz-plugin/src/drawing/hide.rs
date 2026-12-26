//! The only list of omissions. A rule can remove an entire entry.
//! It cannot create a new one, change an arrow or change a claim.
use crate::checker::*;
use super::ledger::{Entry,Key,Tip,Appearance,Directed,appearance};
use serde::Serialize;

/// A conditional drop of a field cannot be an unconditional claim
/// on the owner. A shared exit can introduce the condition even
/// for a field that drops on every visit to one of its callers.
pub(super) fn conditional_part(t:&Table,key:Key,column:Slot,possible:bool)->Option<Reason> {
    let Key::Member(i)=key else {return None};
    let c=&t.cleanup[i];
    let (member,rate)=c.member_value();
    // A field with its own name can state its own condition here.
    // A discriminant can also prove the owner has at most one
    // remaining field of this type. The name of the type suffices.
    (member!=column && !t.vars[member].named_field() && c.cover.is_none() &&
        (possible || rate==Frequency::Sometimes)).then_some(Reason::ConditionalPart)
}

pub(super) fn hidden(t:&Table,e:&Entry) -> Option<Reason> {
    use Reason::*;
    if let Key::OffGraph(i,_) = e.fact {
        return Some(if t.detached[i].cleanup { Unwind } else { Check });
    }
    let step = &t.steps[e.at];
    if let Key::Access(i) = e.fact {
        if t.routes.retained.contains(&i) {return Some(SameReference);}
        if t.vars[e.slot].static_address() {return Some(Temporary);}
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
    if let Key::Cleanup(i)=e.fact {
        // The anonymous environment has no binding on the page.
        // Each of its named captures has a separate drop entry.
        if t.cleanup[i].in_parts && t.vars[e.slot].storage==Storage::Capture {return Some(Desugared);}
    }
    if let Some(r)=conditional_part(t,e.fact,e.slot,false) {return Some(r);}
    if let Key::Saved(i) = e.fact {
        if t.saved[i].origin!=SavedOrigin::Local { return Some(Check); }
    }
    // A call may first write to scratch storage. Its arrival at
    // the end of the route belongs to that end, not the scratch slot.
    let mut place=e.slot;
    for r in &e.facts {
        if let Appearance::Transfer(_,_,p @ rustviz_words::Passage::Result {..})=appearance(r) {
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
    if !t.source.skipped.is_empty() &&
        t.source.skipped.contains(&super::family(t,super::owner(t,place))) {
        return Some(Skipped);
    }
    let v=&t.vars[place];
    if v.temporary() {
        if t.source.implicit(n,&t.vars[v.root()]) {
            return Some(Desugared);
        }
        if t.temporaries.hidden(v) { return Some(Temporary); }
    }
    None
}

/// A release has a witness on each side of a return arrow. An author
/// can omit the lender while keeping the holder's last use.
pub(super) fn holder_only(t:&Table,e:&Entry,reason:Reason)->bool {
    if reason!=Reason::Skipped {return false;}
    e.facts.iter().any(|r| {
        let Appearance::Transfer(_,_,p @ rustviz_words::Passage::Back {..})=appearance(r)
            else {return false};
        matches!(*p.ends().0,Tip::Column(s,n) if storage(t,s,n).is_none())
    })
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

pub(crate) use rustviz_page::plan::{Counts,Omission as Reason};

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
