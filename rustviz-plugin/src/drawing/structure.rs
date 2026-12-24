//! Compare the two ends of projection. Start with the compiler's operands
//! and successful stores, independently of whether a Link was made.
//! At the other end, read the actual dots, stretches and arrow ends.
//! All counts are occurrences, including repeated equal-looking operands.
use super::{ledger::*, plan::*};
use crate::checker::*;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Default)]
pub(super) struct Audit {
    pub totals:BTreeMap<String,usize>,
    pub examples:BTreeMap<&'static str,String>,
}
impl Audit {
    fn flag(&mut self, t:&Table, kind:&'static str, detail:impl std::fmt::Debug) {
        *self.totals.entry(format!("structure.{kind}")).or_default()+=1;
        self.examples.entry(kind).or_insert_with(||format!("{} {detail:?}",t.name));
    }

    pub fn body(&mut self,t:&Table,p:&Plan,picture:&Picture) {
        let mut events = BTreeSet::new();
        let mut transfers = BTreeMap::new();
        let mut calls = BTreeSet::new();
        for col in &picture.columns {
            let s=col.slot;
            let v=&t.vars[s];
            let d=&col.drawn;
            for (dot,m) in d.dots.iter().zip(&col.dots) {
                if !m.causes.iter().any(|r|!matches!(r.fact,Fact::Line(..)|Fact::Header(_))) {
                    self.flag(t,"3.orphan-dot",(&v.label,dot.row));
                }
                for r in &m.causes { events.insert((s,r.fact)); }
            }
            for (piece,words) in d.pieces.iter().zip(&col.lines) {
                for m in words {
                    if m.text().len()!=1 || m.text().iter().any(|s|s.when.is_some()) {
                        self.flag(t,"5.states",(&v.label,d.rows[&piece.from]));
                    }
                }
                let a=d.rows[&piece.from];
                let b=d.rows[&piece.to];
                if piece.state==super::graph_lines::lines::State::NOTHING { continue; }
                if a<v.row && v.storage==Storage::Binding {
                    self.flag(t,"4.early",(&v.label,a,v.row));
                }
                for &e in &piece.edges {
                    let Some(edge)=t.graph.edges.get(e) else { continue };
                    if v.ty.reference.is_some() && !t.flow.live(s,edge.to) {
                        self.flag(t,"4.after-last-use",(&v.label,a,b,e));
                    }
                    if !t.flow.value(&t.graph,s,At::Along(e)).stored {
                        self.flag(t,"4.after-scope",(&v.label,a,b,e));
                    }
                }
            }
            for gap in &d.unlined { self.flag(t,"5.gap",(&v.label,gap)); }
        }
        for a in &picture.arrows {
            for tip in [a.from,a.to] {
                match tip {
                    End::Call(n) => {
                        calls.insert(n);
                        if t.steps[n].call.is_none() {self.flag(t,"6.orphan-sign",n);}
                    }
                    End::Dot(c,i) => if !picture.columns.get(c).is_some_and(|col| i<col.dots.len()) {
                        self.flag(t,"2.missing-end",(c,i));
                    }
                    End::Caller => {}
                }
            }
            for r in &a.mark.causes {
                if transfers.insert(r.fact,a).is_some() {self.flag(t,"2.duplicate",r.fact);}
            }
            if a.mark.causes.is_empty() { self.flag(t,"2.orphan",a.at); }
        }
        for &fact in &picture.unpaired { self.flag(t,"2.missing-end",fact); }
        let mut hidden=BTreeSet::new();
        for e in &p.ledger.entries {
            if e.hidden.is_some() {
                hidden.insert(e.fact);
                continue;
            }
            for pin in &e.pins {
                let v=&t.vars[pin.slot];
                if v.storage==Storage::Return || v.storage==Storage::Capture && v.parent.is_none() && pin.tag=="param" { continue; }
                if !events.contains(&(super::plan::owner(t,pin.slot),e.fact)) {
                    self.flag(t,"3.no-dot",(&v.label,e.fact));
                }
            }
        }
        for (s,v) in t.vars.iter().enumerate() {
            if v.parent.is_none() && v.storage==Storage::Argument && !hidden.contains(&Fact::Entry(s)) &&
                transfers.remove(&Fact::Entry(s)).is_none() { self.flag(t,"1.parameter",&v.label); }
        }
        // A scratch store can be hidden, while the arrival of the call's
        // result in a named place still needs its arrow.
        for (n,step) in t.steps.iter().enumerate() {
            if let Some(call)=&step.call {
                if !calls.contains(&n) {
                    self.flag(t,"6.no-sign",(n,&call.written,t.source.sites[n].generated));
                }
            }
            for (index,u) in step.uses.iter().enumerate() {
                let input=Input {at:n,index};
                let key=Fact::Access(input);
                if u.op==Operation::Store && step.call.is_some() && step.form!=Form::Diverge &&
                    !t.vars[u.slot].ty.unit && matches!(t.routes.result[n],Some(Sink::Place(_)|Sink::Caller|Sink::Component{..}|Sink::Call(_))) {
                    if transfers.remove(&key).is_none() { self.flag(t,"1.result",(input,t.routes.result[n])); }
                    continue;
                }
                if hidden.contains(&key) { continue; }
                match u.op {
                    Operation::Move | Operation::Copy | Operation::Borrow => {
                        if u.slot==0 && step.form==Form::Return {continue;}
                        let route=&t.routes.paths[&input];
                        if !matches!(route.to,Sink::Read|Sink::Value(_)) && transfers.remove(&key).is_none() {
                            self.flag(t,"1.operand",(input,u,route.to));
                        }
                    }
                    Operation::Read | Operation::Address | Operation::Inspect | Operation::Begin |
                    Operation::Close | Operation::Mention | Operation::Store | Operation::Drop | Operation::Check => {}
                }
            }
        }
        for (i,end) in t.relations.ends.iter().enumerate() {
            let loan=&t.borrows[end.loan];
            if !loan.tracked || loan.guard.is_some() || loan.made==t.graph.at(end.at) ||
                hidden.contains(&Fact::End(i)) || t.limits.contained.contains_key(&loan.id) {continue;}
            if let [from]=&t.limits.ends[i].last[..] {
                if *from!=loan.place && !t.vars[*from].temporary() && transfers.remove(&Fact::End(i)).is_none() {
                    self.flag(t,"1.back",(i,*from,loan.place));
                }
            }
        }
        for (f,_) in transfers { self.flag(t,"2.orphan",f); }
    }
}
