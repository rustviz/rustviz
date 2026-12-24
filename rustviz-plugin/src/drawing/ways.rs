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
    Lend(&'a Name,&'a [Name],How,&'a By,&'a Duration),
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
            Meaning::Lend(from.value.what(),from.value.others(),from.value.how(),&to.value,duration),
        Event::Inspect {what,..}=>Meaning::Read(what),
        Event::Leaves {what,..}=>Meaning::Exit(what.name()),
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

/// A fixed introduction narrows the paths quantified over. It does
/// not establish that an event happens on all those paths. A test
/// after a successful ? can still choose whether to leave the scope.
#[derive(Clone,Default)]
struct Visits {
    any: Paths,
    within: BTreeMap<Case, Paths>,
}
impl Visits {
    fn include(&mut self, other:&Self) {
        self.any.include(&other.any);
        for (&lane,paths) in &other.within {
            self.within.entry(lane).or_default().include(paths);
        }
    }

    fn lane(&mut self, lane:Option<Case>) {
        if let Some(lane)=lane {
            self.within.insert(lane,self.any.clone());
        }
    }

    fn present(&mut self) {
        self.any.present();
        for paths in self.within.values_mut() { paths.present(); }
    }

    fn record(&mut self, id:usize) {
        for paths in self.within.values_mut().chain([&mut self.any]) {
            if let Some(events)=&mut paths.common { events.insert(Encounter::Event(id)); }
        }
    }

    fn certain(&self, id:usize, lane:Option<Case>) -> bool {
        let paths=lane.map_or(&self.any,|k|&self.within[&k]);
        paths.common.as_ref().is_some_and(|events|events.contains(&Encounter::Event(id)))
    }
}

#[derive(Clone,Default)]
pub(super) struct Occurrences {
    /// Rows of actual dots by compiler release, after contraction.
    ends:BTreeMap<usize,BTreeSet<ModelRow>>,
    drops:BTreeMap<Point,BTreeSet<ModelRow>>,
    pub possible:BTreeSet<(Key,Option<Point>)>,
    exits:BTreeMap<(Key,Option<Point>),ScopeDrop>,
    /// The line may end on all ways through a row, but two different
    /// dots on that row need not have the same disposition of the value.
    outlets:BTreeMap<(Key,Option<Point>),usize>,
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
    pub fn placed(&mut self,t:&Table,reason:&Reason,row:ModelRow,dot:usize,jump:Option<Point>) {
        if matches!(reason.data,Fact::Event{what:Event::Leaves{..},..}) {
            self.outlets.insert((reason.fact,jump),dot);
        }
        match reason.fact {
            Key::End(i)=>{ self.ends.entry(i).or_default().insert(row); }
            Key::Cleanup(i) if t.cleanup[i].frequency!=Frequency::Never=>{
                self.drops.entry(t.cleanup[i].at).or_default().insert(row);
            }
            _=>{}
        }
    }

    /// The same destructor in MIR can be reached by several exits.
    /// Use the actual mark after distributing those exits. An invisible
    /// carrier (the loop) has only a release mark on the lender.
    pub fn duration(&self,t:&Table,column:&[Option<usize>],row:usize,reason:&Reason)->Option<Reason> {
        let Fact::Event{what:Event::Transfer(Passage::Lend{from,..}),when,may}= &reason.data else {return None;};
        let id=t.steps[reason.at].loan?;
        let (s,i)=t.carrier_drop(reason.at,id)?;
        let end=t.relations.ends[i].at;
        let rows=if column[s].is_none() {
            self.ends.get(&i)?
        } else {
            self.drops.get(&end)?
        };
        if rows.len()!=1 {return None;}
        let line=t.printed(rows.first()?.0)?;
        if line<t.printed(row)? {return None;}
        let what=Event::UntilDrop {loan:from.value.clone(),holder:super::explain::keeper(t,s),line};
        Some(Reason{site:reason.site.clone(),data:Fact::Event{what,when:*when,may:*may}})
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
        let mut at:Vec<Visits>=Vec::with_capacity(steps.len());
        let mut all=Visits::default();
        let mut exits=BTreeMap::<(usize,usize),ExitEffect>::new();
        let mut writes=BTreeMap::new();
        let mut replaced=BTreeSet::new();
        let mut prior=Vec::new();

        for step in steps {
            let mut here=Visits::default();
            for &(prev,e,live) in &step.inputs {
                let mut ways=prev.map(|i|at[i].clone()).unwrap_or_else(|| Visits {any:Paths {absent:true,common:None}, ..Visits::default()});
                if live {ways.present();}
                if prev.is_some() {ways.any.cross(t,row,e);}
                here.include(&ways);
            }
            if step.inputs.is_empty() {here.any.absent=true;}
            if let Some(site)=t.source.sites.get(step.jump.unwrap_or(step.point)) {
                here.lane(t.source.case(&site.arms,row));
            }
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
                here.lane(lane);
                let seen=here.any.common.as_mut().unwrap();
                if matches!(r.fact,Key::End(_)) {
                    seen.retain(|x|!matches!(x,Encounter::Gap(_)));
                }
                if let Fact::Event{what:Event::Leaves {then,..},..}=&r.data {
                    let dot=self.outlets[&(r.fact,step.jump)];
                    exits.entry((id,dot)).or_default().include(then,seen.contains(&Encounter::Event(id)));
                }
                // Testing a payload can bypass destruction of that
                // payload. The variable still leaves on this path.
                here.record(id);
                occurrences.push((r,step.jump,id));
            }
            for &exit in &step.exits {
                let mut end=here.clone();
                if let Some(e)=exit {end.any.cross(t,row,e);}
                all.include(&end);
            }
            at.push(here);
        }
        let joined=all.any.common.iter().flatten().find_map(|x|match x {
            Encounter::Gap(at)=>Some(*at), _=>None,
        });
        // Several writes can have one receipt. "If it does" is true
        // only if every write behind it drops that place for certain.
        let mut linked=BTreeSet::new();
        for (old,jump,write,place) in prior {
            let Some(&id)=writes.get(&write) else {continue};
            if !all.certain(id,classes[id].1) &&
                writes.iter().all(|(&site,&k)|k!=id || replaced.contains(&(site,place))) {
                self.replacement.insert((old,jump),(id,true));
                linked.insert(id);
            }
        }
        let exits:BTreeMap<_,_>=exits.into_iter().map(|(id,e)|(id,e.result())).collect();
        for (r,jump,id) in occurrences {
            if let Some(&dot)=self.outlets.get(&(r.fact,jump)) {
                self.exits.insert((r.fact,jump),exits[&(id,dot)].clone());
            }
            if linked.contains(&id) {self.replacement.insert((r.fact,jump),(id,false));}
            if all.certain(id,classes[id].1) {continue;}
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
            if let Event::Destruction(Destruction::Part{frequency,..})=what {
                if *may {*frequency=rustviz_words::Frequency::Conditional;}
            }
        }
        r
    }
}
