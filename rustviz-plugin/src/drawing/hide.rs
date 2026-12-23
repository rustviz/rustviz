//! The only list of omissions. A rule can remove an entire entry.
//! It cannot create a new one, change an arrow or change a claim.
use crate::checker::*;
use super::ledger::{Entry,Fact,Ledger};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Reason { Desugared, Check, Temporary, Unwind }

fn hidden(t:&Table,e:&Entry) -> Option<Reason> {
    use Reason::*;
    if let Fact::OffGraph(i,_) = e.fact {
        return Some(if t.detached[i].cleanup { Unwind } else { Check });
    }
    let step = &t.steps[e.at];
    if let Fact::Access(i) = e.fact {
        if step.form==Form::Check || matches!(t.operand(i).op,Operation::Mention|Operation::Check) {
            return Some(Check);
        }
    }
    if let Fact::Saved(i) = e.fact {
        if t.saved[i].origin!=SavedOrigin::Local { return Some(Check); }
    }
    let v = &t.vars[e.slot];
    if v.temporary() {
        if matches!(t.source.sites[e.at].generated,Written::For|Written::Try|Written::Await) ||
            matches!(Written::at(t.vars[v.root()].span),Written::For|Written::Try|Written::Await) {
            return Some(Desugared);
        }
        if t.single(e.slot) { return Some(Temporary); }
    }
    None
}

#[derive(Clone,Debug,Default,Serialize)]
pub(crate) struct Counts {
    pub by: BTreeMap<Reason,usize>,
    pub examples: BTreeMap<Reason,Fact>,
}
impl Counts {
    pub fn total(&self) -> usize { self.by.values().sum() }
}

pub(super) fn apply(t:&Table,ledger:&mut Ledger) -> Counts {
    let mut counts = Counts::default();
    for e in &mut ledger.entries {
        if let Some(reason) = hidden(t,e) {
            e.hidden = Some(reason);
            *counts.by.entry(reason).or_default()+=1;
            counts.examples.entry(reason).or_insert(e.fact);
        }
    }
    counts
}
