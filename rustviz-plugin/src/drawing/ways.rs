//! Which events survive on every way through a row of a particular
//! column? We still have the paths before contraction, including the
//! edge cuts and separate occurrences of a common exit.
use super::{graph_lines::lines::Visit, ledger::*};
use crate::checker::*;
use rustviz_page::rows::ModelRow;
use rustviz_words::{By,Case,Destruction,Duration,Event,Fact,How,Method,Name,Passage,Receipt,ScopeDrop,To};
use std::collections::{BTreeMap,BTreeSet};

/// A receipt is independent of the instruction that supplied its
/// value. The *ending* of a loan, in contrast, is specific to that loan.
#[derive(Clone,Copy,PartialEq)]
enum Meaning<'a> {
    Receipt(&'a Receipt),
    Give(&'a Name,&'a To,Method),
    Lend(&'a Name,How,&'a By,&'a Duration),
    Read(&'a Name),
    Exit(&'a Name),
    End(usize),
    Other(&'a Event<Tip>),
}
fn meaning<'a>(t:&Table,r:&'a Reason)->Option<Meaning<'a>> {
    let Fact::Event {what,..}=&r.data else {return None};
    Some(match what {
        Event::Transfer(Passage::Result {to,..})=>Meaning::Receipt(&to.value),
        Event::Store(x)=>Meaning::Receipt(x),
        Event::Transfer(Passage::Give {from,to,method})=>Meaning::Give(&from.value,&to.value,*method),
        Event::Transfer(Passage::Lend {from,to,duration})=>
            Meaning::Lend(from.value.what(),from.value.how(),&to.value,duration),
        Event::Inspect {what,..}=>Meaning::Read(what),
        Event::Leaves {what,..}=>Meaning::Exit(what),
        // This restriction belongs to the loan at the same access.
        Event::UntilDrop {..}=>return None,
        _=>if let Key::End(i)=r.fact {Meaning::End(t.relations.ends[i].loan)} else {Meaning::Other(what)},
    })
}

/// After resolving both dots, compare the actual places, direction
/// and method of a transfer. The choice and occurrence must agree too.
/// Distinct borrows keep their own loan identities.
pub(super) fn same_transfer(t:&Table,a:&Reason,b:&Reason)->bool {
    let Fact::Event {may,when,..}=&a.data else {return false};
    matches!(&b.data,Fact::Event {may:m,when:w,..} if m==may && w==when)
        && a.row==b.row && a.arms==b.arms && a.jump==b.jump && a.way==b.way
        && t.same_origin(a.at,b.at)
        && matches!(meaning(t,a),Some(x @ Meaning::Give(..)) if Some(x)==meaning(t,b))
}

#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
enum Encounter { Event(usize), Gap(At) }

/// A prefix without the line can become relevant if it meets the
/// declaration further along the same row. Keep it apart until then.
#[derive(Clone,Default)]
struct Paths {
    absent:bool,
    common:Option<BTreeSet<Encounter>>,
}
impl Paths {
    fn include(&mut self,other:&Self) {
        self.absent|=other.absent;
        if let Some(events)=&other.common {
            if let Some(ours)=&mut self.common {ours.retain(|id|events.contains(id));}
            else {self.common=Some(events.clone());}
        }
    }
    fn cross(&mut self,t:&Table,row:usize,way:Way) {
        if let Some(events)=&mut self.common {
            if let Some(at)=t.source.ops.crossing(&t.graph,row+1,way) {
                events.insert(Encounter::Gap(at));
            }
        }
    }
    fn present(&mut self) {
        if self.absent {
            self.common=Some(BTreeSet::new());
            self.absent=false;
        }
    }
}

#[derive(Clone,Default)]
pub(super) struct Occurrences {
    /// Rows of actual dots by compiler release, after contraction.
    ends:BTreeMap<usize,BTreeSet<ModelRow>>,
    pub possible:BTreeSet<(Key,Option<Point>)>,
    exits:BTreeMap<(Key,Option<Point>),ScopeDrop>,
    /// A shared cleanup may run on the way out of several jumps.
    /// An arrow belongs to a visit of its transfer, just like a dot.
    pub transfers:BTreeMap<Key,BTreeSet<(usize,Option<Point>)>>,
    /// A gap crossed by every way after the alternatives meet on this row.
    pub joined:BTreeMap<usize,At>,
    /// A possible write and its definite consequence are one group.
    /// The second key places the consequence directly after that write.
    pub replacement:BTreeMap<(Key,Option<Point>),(usize,bool)>,
}
impl Occurrences {
    pub fn placed(&mut self,reason:&Reason,row:ModelRow) {
        if let Key::End(i)=reason.fact {
            self.ends.entry(i).or_default().insert(row);
        }
    }

    /// A number must lead to the corresponding end on every arm.
    /// A hidden end, or copies on different rows, cannot supply it.
    pub fn deadline(&self,t:&Table,first:ModelRow,interval:&Interval)->Option<rustviz_words::Deadline> {
        let end=interval.finish()?;
        for id in &end.releases {
            let rows=self.ends.get(id)?;
            if rows.len()!=1 || !rows.contains(&ModelRow(end.row)) {return None;}
        }
        rustviz_words::Deadline::after(t.printed(first.0)?,t.printed(end.row)?)
    }

    pub fn row(&mut self,t:&Table,row:usize,steps:&[Visit],pins:&[Reason],column:Option<&super::graph_lines::lines::Column>) {
        let mut classes:Vec<(Meaning<'_>,Option<Case>)>=vec![];
        let mut occurrences=vec![];
        let mut at:Vec<Paths>=Vec::with_capacity(steps.len());
        let mut all=Paths::default();
        let mut exits=BTreeMap::<usize,ExitEffect>::new();
        let mut writes=BTreeMap::new();
        let mut replaced=BTreeSet::new();
        let mut prior=Vec::new();

        for step in steps {
            let mut here=Paths::default();
            for &(prev,e,live) in &step.inputs {
                let mut ways=prev.map(|i|at[i].clone()).unwrap_or(Paths {absent:true,common:None});
                if live {ways.present();}
                if prev.is_some() {ways.cross(t,row,e);}
                here.include(&ways);
            }
            if step.inputs.is_empty() {here.absent=true;}
            if !step.pins.is_empty() {here.present();}
            for &pin in &step.pins {
                // A return arrow and the holder's copy both use the
                // decision at the place where the loan ends.
                if column.is_some_and(|c|c.marks[pin].what=="gives") {continue;}
                let r=&pins[pin];
                let Some(event)=meaning(t,r) else {continue};
                if matches!(&r.data,Fact::Event {what:Event::Transfer(_),..}) {
                    self.transfers.entry(r.fact).or_default().insert((row,step.jump));
                }
                let lane=t.source.occurrence(&mut r.arms.clone(),row,r.row,step.jump);
                let pair=(event,lane);
                let id=classes.iter().position(|p|*p==pair).unwrap_or_else(||{
                    classes.push(pair);
                    classes.len()-1
                });
                // The normal successor of a replacing Drop is the
                // assignment. Match the instruction, never its caption.
                match &classes[id].0 {
                    Meaning::Receipt(Receipt::Into{..})|Meaning::Other(Event::Change{..})=>{
                        writes.insert((step.point,step.jump),id);
                    }
                    Meaning::Other(Event::Destruction(Destruction::Old{..}))=>{
                        let Key::Cleanup(i)=r.fact else {unreachable!()};
                        let c=&t.cleanup[i];
                        if let [e]=t.graph.nodes[c.at].after[..] {
                            let write=(t.graph.edges[e].to,step.jump);
                            if c.frequency==Frequency::Always {
                                replaced.insert((write,c.place));
                            }
                            prior.push((r.fact,step.jump,write,c.place));
                        }
                    }
                    _=>{}
                }
                let seen=here.common.as_mut().unwrap();
                if matches!(r.fact,Key::End(_)) {
                    seen.retain(|x|!matches!(x,Encounter::Gap(_)));
                }
                if let Fact::Event{what:Event::Leaves {then,..},..}=&r.data {
                    exits.entry(id).or_default().include(then,seen.contains(&Encounter::Event(id)));
                }
                seen.insert(Encounter::Event(id));
                occurrences.push((r,step.jump,id));
            }
            for &exit in &step.exits {
                let mut end=here.clone();
                if let Some(e)=exit {end.cross(t,row,e);}
                all.include(&end);
            }
            at.push(here);
        }
        let joined=all.common.iter().flatten().find_map(|x|match x {
            Encounter::Gap(at)=>Some(*at), _=>None,
        });
        // Several writes can have one receipt. "If it does" is true
        // only if every write behind it drops that place for certain.
        let mut linked=BTreeSet::new();
        for (old,jump,write,place) in prior {
            let Some(&id)=writes.get(&write) else {continue};
            if !all.common.as_ref().is_some_and(|a|a.contains(&Encounter::Event(id))) &&
                writes.iter().all(|(&site,&k)|k!=id || replaced.contains(&(site,place))) {
                self.replacement.insert((old,jump),(id,true));
                linked.insert(id);
            }
        }
        let exits:BTreeMap<_,_>=exits.into_iter().map(|(id,e)|(id,e.result())).collect();
        for (r,jump,id) in occurrences {
            if let Some(end)=exits.get(&id) {
                self.exits.insert((r.fact,jump),end.clone());
            }
            if linked.contains(&id) {self.replacement.insert((r.fact,jump),(id,false));}
            if classes[id].1.is_some() || all.common.as_ref().is_some_and(|a|a.contains(&Encounter::Event(id))) {continue;}
            self.possible.insert((r.fact,jump));
            if let (Key::End(i),Some(at))=(r.fact,joined) {self.joined.insert(i,at);}
        }
    }
    pub fn place(&self,t:&Table,r:Reason,row:usize,jump:Option<Point>)->Reason {
        let mut r=placed(r,t,row,jump);
        if let Fact::Event {may,what,..}=&mut r.data {
            if let Event::Leaves {then,..}=what {
                *then=self.exits[&(r.site.fact,jump)].clone();
            }
            *may=self.possible.contains(&(r.site.fact,jump));
        }
        r
    }
}
