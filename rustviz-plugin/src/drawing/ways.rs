//! Determine an event's certainty within the operation being
//! evaluated. One visit per compiler instruction and way out,
//! before loop copies or row contraction.
use super::{graph_lines::lines::Visit, ledger::*};
use crate::checker::*;
use rustviz_page::rows::ModelRow;
use rustviz_words::{By,Destruction,Duration,Event,Fact,How,Located,Method,Name,Passage,Receipt,ScopeDrop,To};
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
    Other(&'a Event<Tip>),
}
fn meaning<'a>(r:&'a Reason)->Option<Meaning<'a>> {
    let Fact::Event {what,..}=&r.data else {return None};
    Some(match what {
        Event::Transfer(Passage::Result {to,..})=>Meaning::Receipt(&to.value),
        Event::Store(x)=>Meaning::Receipt(x),
        Event::Transfer(Passage::Give {from,to,method})=>Meaning::Give(&from.value,&to.value,*method),
        Event::Transfer(Passage::Lend {from,to,duration,..})=>
            Meaning::Lend(from.value.what(),from.value.others(),from.value.how(),&to.value,duration),
        Event::Inspect {what,..}=>Meaning::Read(what),
        Event::Leaves {what,..}=>Meaning::Exit(what.name()),
        // This restriction belongs to the loan at the same access.
        Event::UntilDrop {..}=>return None,
        // The row decides whether a loan ends on every way.
        Event::End {..}|Event::Transfer(Passage::Back {..})=>return None,
        _=>Meaning::Other(what),
    })
}

/// A dropped old value, transfer or replacement is an action each
/// time the evaluation reaches it. Repeated tests of the same written
/// pattern, by contrast, describe the same inspection.
pub(super) fn repeats(t:&Table,a:&Reason,b:&Reason)->bool {
    let Some(kind)=meaning(a) else {return false};
    if meaning(b)!=Some(kind) {return false}
    match kind {
        Meaning::Exit(_)=>false,
        Meaning::Read(_)|Meaning::Lend(..)=>!t.same_origin(a.at,b.at),
        Meaning::Other(Event::Destruction(Destruction::Part {..}))=>false,
        _=>true,
    }
}

/// A written pattern can be tried several times before any move.
/// Each matching store of one value also has one receipt.
pub(super) fn same_action(t:&Table,a:&Reason,b:&Reason)->bool {
    if a.piece!=b.piece || !t.same_origin(a.at,b.at) {return false}
    matches!(meaning(a),Some(x @ (Meaning::Receipt(_)|Meaning::Lend(..)|Meaning::Read(_)))
        if Some(x)==meaning(b))
}

/// After resolving both dots, compare the actual places, direction
/// and method of a transfer. The choice and occurrence must agree too.
/// Distinct borrows keep their own loan identities.
pub(super) fn same_transfer(t:&Table,a:&Reason,b:&Reason)->bool {
    let Fact::Event {may,when,..}=&a.data else {return false};
    matches!(&b.data,Fact::Event {may:m,when:w,..} if m==may && w==when)
        && a.row==b.row && a.arms==b.arms && a.jump==b.jump && a.way==b.way
        && t.same_origin(a.at,b.at)
        && matches!(meaning(a),Some(x @ Meaning::Give(..)) if Some(x)==meaning(b))
}

/// At each join keep a representative path and the first pair of
/// differing paths for each event lost from the intersection. An
/// event encountered again on the common continuation is certain.
#[derive(Clone,Default)]
struct Observed {
    path:Trail,
    common:BTreeSet<usize>,
    different:BTreeMap<usize,(Trail,Trail)>,
}
impl Observed {
    fn include(&mut self,other:&Self) {
        for (&id,&proof) in &other.different {
            self.different.entry(id).or_insert(proof);
        }
        for event in self.common.symmetric_difference(&other.common) {
            let id=*event;
            let pair=if self.common.contains(event) {(self.path,other.path)} else {(other.path,self.path)};
            self.different.entry(id).or_insert(pair);
        }
        self.common.retain(|id|other.common.contains(id));
    }
}

/// A prefix without the binding becomes relevant if a declaration
/// or an event is still to come. Until then it witnesses no claim.
#[derive(Clone,Default)]
struct Paths {
    absent:Option<Trail>,
    seen:Option<Observed>,
}
impl Paths {
    fn include(&mut self,other:&Self) {
        self.absent=self.absent.or(other.absent);
        if let Some(events)=&other.seen {
            if let Some(ours)=&mut self.seen {ours.include(events);}
            else {self.seen=Some(events.clone());}
        }
    }

    fn along(&mut self,paths:&mut Trails<'_>,e:Way) {
        if let Some(prev)=&mut self.absent {*prev=paths.cross(*prev,e);}
        if let Some(seen)=&mut self.seen {seen.path=paths.cross(seen.path,e);}
    }

    fn present(&mut self) {
        if let Some(path)=self.absent.take() {
            let prefix=Observed {path,..Observed::default()};
            if let Some(seen)=&mut self.seen {seen.include(&prefix);}
            else {self.seen=Some(prefix);}
        }
    }
}

/// A fixed introduction narrows the paths quantified over. It does
/// not establish that an event happens on all those paths. A test
/// after a successful ? can still choose whether to leave the scope.
#[derive(Clone,Default)]
struct Visits {
    any: Paths,
    within: BTreeMap<usize, Paths>,
}
impl Visits {
    fn include(&mut self, other:&Self) {
        self.any.include(&other.any);
        for (&lane,paths) in &other.within {
            self.within.entry(lane).or_default().include(paths);
        }
    }

    fn along(&mut self,paths:&mut Trails<'_>,e:Way) {
        self.any.along(paths,e);
        for within in self.within.values_mut() {within.along(paths,e);}
    }

    fn lane(&mut self, lane:Option<usize>) {
        if let Some(lane)=lane {
            // This path may already have selected the arm before
            // its result was tested. A later occurrence in cleanup
            // cannot admit paths that bypassed its first operand.
            self.within.entry(lane).or_insert_with(||self.any.clone());
        }
    }

    fn present(&mut self) {
        self.any.present();
        for paths in self.within.values_mut() { paths.present(); }
    }

    fn record(&mut self, id:usize) {
        for paths in self.within.values_mut().chain([&mut self.any]) {
            if let Some(events)=&mut paths.seen {
                events.common.insert(id);
                events.different.remove(&id);
            }
        }
    }

    fn paths(&self, lane:Option<usize>)->Option<&Observed> {
        match lane { Some(k)=>self.within.get(&k)?, None=>&self.any }.seen.as_ref()
    }
}

/// Quantify over the ways that continue. A path to a diverging call
/// can still explain an operand on the failure path itself. If the
/// entire arm ends there, the arm is its own domain.
#[derive(Default)]
struct Outgoing {
    normal:Visits,
    failed:Visits,
}
impl Outgoing {
    fn continuing(&self,lane:Option<usize>)->Option<&Observed> {
        self.normal.paths(lane).or_else(||self.failed.paths(lane))
    }

    fn possible(&self,id:usize,lane:Option<usize>,routes:&Trails<'_>)->Option<rustviz_words::Fork> {
        let paths=self.continuing(lane).unwrap();
        if paths.common.contains(&id) {return None;}
        if let Some(&(yes,no))=paths.different.get(&id) {
            return Some(routes.split(yes,no).unwrap());
        }
        // All normal ways avoid the operand. The two witnesses
        // must come from opposite domains, not two failing arms.
        let failed=self.failed.paths(lane).unwrap();
        let hit=failed.different.get(&id).map_or(failed.path,|&(yes,_)|yes);
        let mut choice=routes.split(hit,paths.path).unwrap();
        choice.failure_only=true;
        Some(choice)
    }
}

#[derive(Clone,Default)]
pub(super) struct Occurrences {
    /// Alternative instructions implementing the same expression result.
    receipts:BTreeMap<Key,StatementId>,
    /// A receipt depends on the value that reached the assignment.
    /// Several such values can share exactly the same store.
    sources:BTreeMap<(Key,Point),Vec<(Point,rustviz_words::Fork)>>,
    /// Releases whose visit is the destruction of the last holder.
    /// The arm containing that binding determines the domain of
    /// the release on both dots and their arrow.
    pub at_drop:BTreeSet<Key>,
    /// Settled row of each graph node from `graph_lines::rows`, and
    /// drawn dot row per `(operand column, point)` (including column beginnings).
    pub settled:Vec<usize>,
    pub moved:BTreeMap<(Slot,Point),usize>,
    /// Rows of actual dots by compiler release, after contraction.
    ends:BTreeMap<usize,BTreeSet<ModelRow>>,
    drops:BTreeMap<Point,BTreeSet<ModelRow>>,
    pub possible:BTreeMap<(Key,Option<Point>),rustviz_words::Fork>,
    exits:BTreeMap<(Key,Option<Point>),std::rc::Rc<ExitProof>>,
    /// A shared cleanup may run on the way out of several jumps.
    /// An arrow belongs to a visit of its transfer, just like a dot.
    pub transfers:BTreeMap<Key,BTreeSet<(usize,Option<Point>)>>,
    /// The one answer for each loan, row and lane where it ends.
    pub causes:super::ends::Answers,
    /// A possible write and its definite consequence are one group.
    /// The second key places the consequence directly after that write.
    pub replacement:BTreeMap<(Key,Option<Point>),(usize,bool)>,
}

/// A scope ends at a written boundary, even when rustc emits the
/// cleanup in distinct operands leading there. The jumping instruction
/// identifies an early exit, including which of several ? operators.
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
struct Boundary {
    owner:Slot,
    jump:Option<Point>,
    end:u32,
    case:Option<usize>,
}

impl Boundary {
    fn of(t:&Table,r:&Reason,jump:Option<Point>,case:Option<usize>)->Self {
        let owner=match r.fact {
            Key::Scope(_,s)=>s,
            Key::Access(i)=>t.operand(i).slot,
            Key::Cleanup(i)=>t.cleanup[i].subject().0,
            Key::FieldEnd(i)=>t.field_ends[i].slot,
            _=>unreachable!(),
        };
        // A zero-length StorageDead may follow a Drop whose span
        // covers the entire delimiter. They share its ending byte.
        let end=t.source.sites[jump.unwrap_or(r.at)].span.hi().0;
        Self {owner,jump,end,case}
    }
}

#[derive(Default)]
struct Closing {
    effect:ExitEffect,
    facts:Vec<(Key,Option<Point>)>,
}

impl Occurrences {
    /// Several stores into the return place can implement one value.
    /// Prove this over the written operation before laying out any of
    /// the instructions. Calls and named operands keep their own arrows.
    pub fn evaluated(t:&Table,results:&[Reason])->Self {
        let mut groups=BTreeMap::<StatementId,Vec<&Reason>>::new();
        for r in results {
            let Fact::Event{what:Event::Transfer(Passage::Result{from:Tip::Expression,..}),..}=&r.data else {continue};
            let Some(op)=t.source.sites[r.at].statement else {continue};
            groups.entry(op).or_default().push(r);
        }
        let mut this=Self::default();
        for (op,rs) in groups {
            let first=rs[0];
            if rs.len()<2 || rs.iter().any(|r| {
                let Fact::Event{what,..}=&r.data else {unreachable!()};
                !matches!(&first.data,Fact::Event{what:a,..} if a==what) ||
                    t.source.residual(r.at)!=t.source.residual(first.at) ||
                    r.arms.iter().any(|&arm|t.source.arms[arm].lane.is_some())
            }) {continue}
            let points=rs.iter().map(|r|r.at).collect::<Vec<_>>();
            if !t.exactly_once(op,&points) {continue}
            for r in rs {this.receipts.insert(r.fact,op);}
        }
        this
    }

    pub fn same_receipt(&self,a:Key,b:Key)->bool {
        self.receipts.get(&a).is_some_and(|op|self.receipts.get(&b)==Some(op))
    }

    pub fn locate_receipts(&mut self,t:&Table) {
        for (&key,&op) in &self.receipts {
            let row=t.source.ops.written[op.0].end;
            self.transfers.entry(key).or_default().insert((row,None));
        }
    }

    pub fn row(&self,t:&Table,m:&Taken)->usize {
        t.graph.id(m.at)
            .and_then(|n|self.moved.get(&(super::plan::owner(t,m.operand),n)).copied()
                .or_else(||self.settled.get(n).copied()))
            .unwrap_or(m.row)
    }

    pub fn placed(&mut self,t:&Table,reason:&Reason,row:ModelRow) {
        match reason.fact {
            Key::End(i)=>{ self.ends.entry(i).or_default().insert(row); }
            Key::Cleanup(i) if t.cleanup[i].frequency!=Frequency::Never=>{
                self.drops.entry(t.cleanup[i].at).or_default().insert(row);
            }
            Key::Access(i) if t.operand(i).op==Operation::Move=>{
                self.moved.insert((super::plan::owner(t,t.operand(i).slot),reason.at),row.0);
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
        let rows=if column[s].is_none() && column[t.vars[s].root()].is_none() {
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
        let mut terminal=None;
        for id in &interval.finish()?.releases {
            let rows=self.ends.get(id)?;
            let row=*rows.first()?;
            if rows.len()!=1 || terminal.is_some_and(|other|other!=row) {return None;}
            terminal=Some(row);
        }
        rustviz_words::Deadline::after(t.printed(first.0)?,t.printed(terminal?.0)?)
    }

    /// Layout can locate an arrow at an endpoint. It cannot change
    /// the set of operations covered by that arrow.
    pub fn position_arrows(&mut self,physical:&BTreeMap<usize,Vec<Visit>>,pins:&[Reason],column:Option<&super::graph_lines::lines::Column>) {
        for (&row,visits) in physical {
            for step in visits {
                for &pin in &step.pins {
                    let r=&pins[pin];
                    if !matches!(&r.data,Fact::Event{what:Event::Transfer(_),..}) ||
                        self.receipts.contains_key(&r.fact) {continue}
                    if column.is_some_and(|c|c.marks[pin].what=="gives")!=self.at_drop.contains(&r.fact) {continue}
                    self.transfers.entry(r.fact).or_default().insert((row,step.jump));
                }
            }
        }
    }

    pub fn column(&mut self,t:&Table,groups:&BTreeMap<usize,Vec<Visit>>,pins:&[Reason],
                  column:Option<&super::graph_lines::lines::Column>)->Result<(),super::Incomplete> {
        if column.is_some() {self.supplier_choices(t,pins);}
        let mut routes=Trails::new(t);
        let mut exits=BTreeMap::<Boundary,Closing>::new();
        for steps in groups.values() {
            self.operation(t,steps,pins,column,&mut routes,&mut exits);
        }
        for end in exits.into_values() {
            let result=std::rc::Rc::new(end.effect.prove(t,&routes).map_err(super::Incomplete::ScopeChoice)?);
            for fact in end.facts {self.exits.insert(fact,result.clone());}
        }
        Ok(())
    }

    /// Individual operands have their own evaluations. Quantify
    /// the receipt over the containing operation as well, before
    /// any visits have been contracted to rows. A receipt true of
    /// both operands stays certain even for distinct MIR loans.
    fn supplier_choices(&mut self,t:&Table,pins:&[Reason]) {
        let same=|a:&Receipt,b:&Receipt|match (a,b) {
            (Receipt::Borrow{by,loan,reborrow},Receipt::Borrow{by:y,loan:l,reborrow:r})=>
                by==y && loan.how()==l.how() && loan.what()==l.what() && loan.others()==l.others() && reborrow==r,
            _=>a==b,
        };
        let mut groups=BTreeMap::new();
        for r in pins {
            let Some(Meaning::Receipt(receipt))=meaning(r) else {continue};
            let point=r.supplier.unwrap_or(r.at);
            let write=match &r.data {
                Fact::Event{what:Event::Transfer(Passage::Result{to,..}),..}=>{
                    let Tip::Column(_,n)=to.at else {continue};
                    n
                }
                _=>r.at,
            };
            let Some(op)=t.source.ops.enclosing[write] else {continue};
            let lane=t.source.lane_arm(&r.arms,r.at);
            groups.entry((op,lane)).or_insert_with(Vec::new).push((r,point,receipt,write));
        }
        for group in groups.values().filter(|g|g.len()>1) {
            for &(r,point,receipt,write) in group {
                let sites=group.iter().filter(|x|same(x.2,receipt)).map(|x|x.1).collect::<Vec<_>>();
                if sites.len()==group.len() {continue;}
                let forks=t.alternatives(&sites,group.iter().map(|x|(x.1,x.3)));
                if forks.is_empty() {continue}
                // The two endpoints can occupy one dot. When they
                // do, the departure shares the receipt's alternatives.
                // Keep the operand's own certainty on its separate arm.
                let target=match r.fact {
                    Key::Access(store)=>Some(t.operand(store).slot),
                    Key::Field(_,s)=>Some(s),
                    _=>None,
                };
                if let Some(s)=target {
                    for &supply in t.routes.suppliers(write,s) {
                        let Supplier::Operand(i)=supply else {continue};
                        if i.at==point &&
                            super::plan::owner(t,t.operand(i).slot)==super::plan::owner(t,s) {
                            self.sources.insert((Key::Access(i),point),forks.clone());
                        }
                    }
                }
                self.sources.insert((r.fact,point),forks);
            }
        }
        // A common assignment may not name each input. Even then
        // a departure on the same column can be just one alternative.
        for r in pins {
            let Key::Access(i)=r.fact else {continue};
            let Fact::Event{what:Event::Transfer(Passage::Give{to,..}),..}=&r.data else {continue};
            let Tip::Column(s,write)=to.at else {continue};
            if self.sources.contains_key(&(r.fact,i.at)) ||
                super::plan::owner(t,t.operand(i).slot)!=super::plan::owner(t,s) {continue}
            let forks=t.input_choice(i,s,write);
            if !forks.is_empty() {self.sources.insert((r.fact,i.at),forks);}
        }
    }

    fn operation(&mut self,t:&Table,steps:&[Visit],pins:&[Reason],column:Option<&super::graph_lines::lines::Column>,
                 routes:&mut Trails<'_>,exits:&mut BTreeMap<Boundary,Closing>) {
        let op=steps.iter().find_map(|s|t.source.sites.get(s.jump.unwrap_or(s.point))?.statement);
        let mut classes:Vec<(Meaning<'_>,Option<usize>)>=vec![];
        let mut occurrences=vec![];
        let mut at:Vec<Visits>=Vec::with_capacity(steps.len());
        let mut exits_by_kind=Outgoing::default();
        let mut writes=BTreeMap::new();
        let mut replaced=BTreeSet::new();
        let mut prior=Vec::new();

        for step in steps {
            let mut here=Visits::default();
            for &(prev,e,live) in &step.inputs {
                let mut ways=prev.map(|i|at[i].clone()).unwrap_or_else(|| Visits {any:Paths {absent:Some(Trail::default()),seen:None}, ..Visits::default()});
                ways.along(routes,e);
                if live {ways.present();}
                here.include(&ways);
            }
            if step.inputs.is_empty() {here.any.absent=Some(Trail::default());}
            if let Some(site)=t.source.sites.get(step.jump.unwrap_or(step.point)) {
                here.lane(t.source.lane_arm(&site.arms,step.jump.unwrap_or(step.point)));
            }
            if !step.pins.is_empty() {here.present();}
            // Several projected drops at this instruction can supply
            // one owner's exit. A bare member has no separate way of
            // skipping the drop explained by another member.
            let mut leaving=BTreeMap::new();
            for &pin in &step.pins {
                // Decide once, on the lender for a use and on the
                // holder for the end of its own scope. Another arm
                // can join the lender without ever having this holder.
                let r=&pins[pin];
                if self.receipts.contains_key(&r.fact) {continue;}
                if column.is_some_and(|c|c.marks[pin].what=="gives") != self.at_drop.contains(&r.fact) {continue;}
                let Some(event)=meaning(r) else {continue};
                let lane=t.source.occurrence(&mut r.arms.clone(),r.at,step.jump);
                let pair=(event,lane);
                let id=classes.iter().position(|p|*p==pair).unwrap_or_else(||{
                    classes.push(pair);
                    classes.len()-1
                });
                // The normal successor of a replacing Drop is the
                // assignment. Match the instruction, never its caption.
                match &classes[id].0 {
                    Meaning::Receipt(Receipt::Into{..}|Receipt::Moved{..}|Receipt::Copied{..})|Meaning::Other(Event::Change{..})=>{
                        writes.insert((step.point,step.jump),id);
                    }
                    Meaning::Other(Event::Destruction(Destruction::Old{frequency,..}))=>{
                        let Key::Cleanup(i)=r.fact else {unreachable!()};
                        let c=&t.cleanup[i];
                        if let [e]=t.graph.nodes[c.at].after[..] {
                            let write=(t.graph.edges[e].to,step.jump);
                            if matches!(frequency,rustviz_words::Frequency::Always) {
                                replaced.insert((write,c.place));
                            }
                            prior.push((r.fact,step.jump,write,c.place));
                        }
                    }
                    _=>{}
                }
                here.lane(lane);
                let paths=here.any.seen.as_mut().unwrap();
                let seen=&mut paths.common;
                if let Fact::Event{what:Event::Leaves {then,..},..}=&r.data {
                    let path=paths.different.get(&id).map_or(paths.path,|p|p.1);
                    let end=Boundary::of(t,r,step.jump,lane);
                    exits.entry(end).or_default().facts.push((r.fact,step.jump));
                    let value=match r.fact {
                        Key::Cleanup(i)=>t.cleanup[i].contents_of(end.owner),
                        Key::FieldEnd(i)=>t.cleanup[t.field_ends[i].cleanup].contents_of(end.owner),
                        _=>None,
                    }.map(|v|v.slot);
                    let moved=match r.fact {
                        Key::Cleanup(i)=>{
                            let c=&t.cleanup[i];
                            let lost=c.contents_of(end.owner).map_or(&c.lost,|v|&v.moved);
                            (!lost.is_empty()).then_some(lost.as_slice())
                        }
                        Key::FieldEnd(i)=>match &t.field_ends[i].fate {
                            FieldFate::Moved(m)=>Some(m.as_slice()),
                            _=>None,
                        },
                        _=>None,
                    };
                    let effect=leaving.entry(end).or_insert((then,seen.contains(&id),path,value,moved));
                    if !matches!(then,ScopeDrop::None) {effect.0=then;effect.3=value;effect.4=moved;}
                }
                // Testing a payload can bypass destruction of that
                // payload. The variable still leaves on this path.
                here.record(id);
                occurrences.push((r,step.jump,id));
            }
            for (key,(then,ended,path,value,moved)) in leaving {
                exits.get_mut(&key).unwrap().effect.include(step.point,then,ended,path,value,moved);
            }
            for &exit in &step.exits {
                let mut end=here.clone();
                if let Some(e)=exit {end.along(routes,e);}
                let fails=match exit {
                    None=>t.steps.get(step.point).is_some_and(|s|s.form==Form::Diverge),
                    Some(e)=>op.zip(t.graph.edges.get(e)).is_some_and(|(id,w)|
                        !w.again && t.source.ops.failed.contains(&(id,w.to))),
                };
                if step.jump.is_none() && fails {
                    exits_by_kind.failed.include(&end);
                } else {
                    exits_by_kind.normal.include(&end);
                }
            }
            at.push(here);
        }
        // Several writes can have one receipt. "If it does" is true
        // only if every write behind it drops that place for certain.
        let choices:Vec<_>=classes.iter().enumerate().map(|(id,(_,lane))|
            exits_by_kind.possible(id,*lane,routes)).collect();
        let mut linked=BTreeSet::new();
        for (old,jump,write,place) in prior {
            let Some(&id)=writes.get(&write) else {continue};
            if choices[id].is_some() &&
                writes.iter().all(|(&site,&k)|k!=id || replaced.contains(&(site,place))) {
                self.replacement.insert((old,jump),(id,true));
                linked.insert(id);
            }
        }
        for (r,jump,id) in occurrences {
            if linked.contains(&id) {self.replacement.insert((r.fact,jump),(id,false));}
            let Some(split)=choices[id] else {continue;};
            self.possible.insert((r.fact,jump),split);
        }
    }
    pub fn on_row(&self,t:&Table,r:Reason,row:usize,jump:Option<Point>)->Reason {
        let mut r=placed(r,t,jump);
        if self.receipts.contains_key(&r.fact) {r.site.row=row;}
        r
    }

    pub fn qualify(&self,t:&Table,column:Option<usize>,mut r:Reason,row:usize,nodes:&BTreeSet<Point>)->Reason {
        let jump=r.site.jump;
        if let Fact::Event {may,what,..}=&mut r.data {
            if let Event::End {cause,..}|Event::Transfer(Passage::Back {from:Located {value:cause,..},..})=what {
                *cause=Some(self.causes[&(column.unwrap(),r.site.fact,row,jump)].clone());
            }
            if let Event::Leaves {then,part,noun,..}=what {
                let exit=&self.exits[&(r.site.fact,jump)];
                *then=exit.on(t,nodes,|m|self.row(t,m));
                if let Some(s)=exit.value(nodes) {
                    *part=Some(t.vars[s].name.clone());
                    *noun=super::explain::noun(&t.vars[s]);
                }
            }
            // A departure on its own arm may be certain while the
            // common receipt has several possible suppliers.
            let source=self.sources.get(&(r.site.fact,r.site.supplier.unwrap_or(r.site.at)))
                // A column that starts on either input can also
                // have two starts at one printed position.
                .filter(|_|!nodes.is_empty())
                .and_then(|ways|ways.iter().find(|(n,_)|nodes.contains(n) || self.settled[*n]==row)
                    .map(|(_,fork)|fork));
            if let Some(&choice)=self.possible.get(&(r.site.fact,jump)).or(source) {
                *may=rustviz_words::Certainty::Possible(choice);
                // All arms can assign the same type even when only
                // this arm copies the operand. Qualify the copy.
                let copied=r.site.copied.filter(|i|!t.routes.retained.contains(i));
                if let (Some(i),Event::Store(Receipt::Into{what:target,..}))=(copied,&*what) {
                    *what=Event::Store(super::events::copied(t,i,target.clone()));
                }
                if let Event::Destruction(Destruction::Part{frequency,..})=what {
                    *frequency=rustviz_words::Frequency::Conditional(choice);
                }
            }
        }
        r
    }
}
